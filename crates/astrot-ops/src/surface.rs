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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The mosaic of the Moon and of the Sun: panels of the same surface joined from their details
//! alone, without stars and without a plate solution.
//!
//! The panels are reduced and their local contrast evened out, so that brightness and gradients
//! do not count. The shift of every pair is the best correlation over all the shifts, tried again
//! on turned panels for those that find no neighbour; points matched across each overlap refine
//! it. One least squares over all the points then places every panel, and what is left (the
//! seeing) is followed by a smooth field. The light of the panels is matched where they overlap
//! and the seams are blended band by band.

use astrot_core::{Error, Image, Result, stop};
use astrot_cv::phasecorr::Correlator;
use astrot_cv::ptsetreg::{P2, estimate_affine_partial_2d};
use serde::{Deserialize, Serialize};

use crate::parx;

/// The long side of the panels for the search over all the shifts.
const COARSE: f64 = 256.0;
/// The long sides on which the matched points are refined, one after the other.
const LEVELS: [f64; 3] = [640.0, 1280.0, 2400.0];
/// Half the side of the patches that are matched.
const HALF: i64 = 16;
/// The least correlation of a matched patch.
const LEAST: f64 = 0.6;
/// The least separate patches two panels that belong together agree on.
const POINTS: usize = 6;
/// How many of the patches with some detail must agree: two panels of the same place agree on
/// nearly all of them, by chance on a quarter at most.
const SHARE: f64 = 0.4;
/// No panel here.
const NONE: u16 = u16::MAX;
/// The turns of a pair looked at again at the whole size of the search.
const KEPT: usize = 5;
/// The largest side of a mosaic.
const LARGEST: f64 = 60000.0;

/// Why nothing could be joined.
const APART: &str = "no two panels share enough details: they must overlap and show the same surface at the same scale";

/// How the panels are joined.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceOptions {
    /// The panel the others are placed on; none: the one with the most neighbours.
    pub reference: Option<usize>,
    /// The border of the panels left out, in pixels.
    pub trim: usize,
    /// The width of the blend across the seams, in pixels; 0 cuts them sharp.
    pub blend: usize,
    /// Gives the panels the brightness of the reference.
    pub light: bool,
    /// Follows the small distortions the seeing leaves.
    pub local: bool,
    /// Keeps the largest rectangle without empty corners.
    pub crop: bool,
}

impl Default for SurfaceOptions {
    fn default() -> Self {
        Self { reference: None, trim: 10, blend: 64, light: true, local: true, crop: false }
    }
}

/// `x' = a x - b y + tx`, `y' = b x + a y + ty`: a shift, a rotation and a scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Similarity {
    pub a: f64,
    pub b: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Similarity {
    const SAME: Self = Self { a: 1.0, b: 0.0, tx: 0.0, ty: 0.0 };

    pub fn at(&self, p: (f64, f64)) -> (f64, f64) {
        (self.a * p.0 - self.b * p.1 + self.tx, self.b * p.0 + self.a * p.1 + self.ty)
    }

    pub fn inverse(&self) -> Self {
        let n = self.a * self.a + self.b * self.b;
        let (a, b) = (self.a / n, -self.b / n);
        Self { a, b, tx: -(a * self.tx - b * self.ty), ty: -(b * self.tx + a * self.ty) }
    }

    /// This one after `first`.
    fn after(&self, first: &Self) -> Self {
        let (tx, ty) = self.at((first.tx, first.ty));
        Self { a: self.a * first.a - self.b * first.b, b: self.b * first.a + self.a * first.b, tx, ty }
    }

    /// The rotation in degrees.
    pub fn angle(&self) -> f64 {
        self.b.atan2(self.a).to_degrees()
    }

    pub fn scale(&self) -> f64 {
        self.a.hypot(self.b)
    }
}

/// A position in pixels, or a shift.
type Point = (f64, f64);

/// The points two panels share, in the pixels of each.
#[derive(Debug, Clone)]
struct Link {
    a: usize,
    b: usize,
    /// From the pixels of `b` to those of `a`.
    model: Similarity,
    points: Vec<(Point, Point)>,
}

/// Small shifts on a grid over a panel, in the frame of the reference.
#[derive(Debug, Clone, Default)]
struct Field {
    origin: (f64, f64),
    step: (f64, f64),
    side: usize,
    shifts: Vec<(f32, f32)>,
}

impl Field {
    fn at(&self, p: (f64, f64)) -> (f64, f64) {
        if self.shifts.is_empty() {
            return (0.0, 0.0);
        }
        let last = (self.side - 1) as f64;
        let u = ((p.0 - self.origin.0) / self.step.0).clamp(0.0, last);
        let v = ((p.1 - self.origin.1) / self.step.1).clamp(0.0, last);
        let (i, j) = ((u as usize).min(self.side - 2), (v as usize).min(self.side - 2));
        let (fu, fv) = (u - i as f64, v - j as f64);
        let n = |di: usize, dj: usize| self.shifts[(j + dj) * self.side + i + di];
        let mix = |f: fn((f32, f32)) -> f32| {
            let top = f64::from(f(n(0, 0))) * (1.0 - fu) + f64::from(f(n(1, 0))) * fu;
            let low = f64::from(f(n(0, 1))) * (1.0 - fu) + f64::from(f(n(1, 1))) * fu;
            top * (1.0 - fv) + low * fv
        };
        (mix(|s| s.0), mix(|s| s.1))
    }
}

/// Where a panel goes, and the light it is given.
#[derive(Debug, Clone)]
pub struct Placement {
    /// From the pixels of the panel to those of the reference.
    pub model: Similarity,
    /// The factor and the term of each channel.
    pub light: Vec<(f64, f64)>,
    field: Field,
}

/// The panels put in their places.
#[derive(Debug, Clone)]
pub struct Layout {
    pub reference: usize,
    /// None for a panel that shares no detail with the others.
    pub panels: Vec<Option<Placement>>,
    /// The points matched in the overlaps, and their root mean square distance in pixels.
    pub points: usize,
    pub error: f64,
}

/// The mosaic, with the corners of every panel in its pixels.
#[derive(Debug, Clone)]
pub struct SurfaceMosaic {
    pub image: Image,
    pub corners: Vec<Option<[(f64, f64); 4]>>,
    /// The factor that brought the brightest pixel back to 1; 1 when none was above it.
    pub dimmed: f64,
}

// ------------------------------------------------------------------- the details

/// A plane at a reduced size.
#[derive(Clone)]
struct Plane {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

fn luminance(img: &Image) -> Vec<f32> {
    let planes: Vec<&[f32]> = img.planes().collect();
    let k = 1.0 / planes.len().max(1) as f32;
    let w = img.width().max(1);
    let mut out = vec![0f32; img.width() * img.height()];
    parx::chunks_mut_enum(&mut out, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let s: f32 = planes.iter().map(|p| p[y * w + x]).sum::<f32>() * k;
            *v = if s.is_finite() { s } else { 0.0 };
        }
    });
    out
}

fn reduced(px: &[f32], w: usize, h: usize, k: f64) -> Plane {
    if k >= 1.0 {
        return Plane { w, h, px: px.to_vec() };
    }
    let (dw, dh) = (((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1));
    Plane { w: dw, h: dh, px: astrot_cv::fops::resize_area(px, w, h, dw, dh) }
}

fn blur(px: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let mut out = vec![0f32; px.len()];
    astrot_cv::smooth::gaussian_blur_32f(px, &mut out, w, h, sigma);
    out
}

/// A panel at `k` times its size, for a preview.
pub fn reduced_panel(img: &Image, k: f64) -> Result<Image> {
    if k >= 1.0 {
        return Ok(img.clone());
    }
    let planes: Vec<Plane> = img.planes().map(|p| reduced(p, img.width(), img.height(), k)).collect();
    let (w, h) = planes.first().map_or((0, 0), |p| (p.w, p.h));
    Image::from_planar(w, h, planes.len(), planes.into_iter().flat_map(|p| p.px).collect())
}

/// The details of a plane with their local contrast evened out: neither the exposure nor a
/// gradient changes them.
fn details(p: &Plane, fine: f64, wide: f64) -> Plane {
    let (w, h) = (p.w, p.h);
    let smooth = blur(&p.px, w, h, fine);
    let base = blur(&smooth, w, h, wide);
    let mut d: Vec<f32> = smooth.iter().zip(&base).map(|(a, b)| a - b).collect();
    let square: Vec<f32> = d.iter().map(|v| v * v).collect();
    let power = blur(&square, w, h, 2.0 * wide);
    let mut some: Vec<f32> = power.iter().step_by((power.len() / 20000).max(1)).copied().collect();
    parx::sort_total(&mut some);
    let floor = 0.25 * some[some.len() / 2] + 1e-10;
    for (v, s) in d.iter_mut().zip(&power) {
        *v /= (s + floor).sqrt();
    }
    Plane { w, h, px: d }
}

/// The value between the pixels; the caller keeps the position inside.
fn between(px: &[f32], w: usize, x: f64, y: f64) -> f32 {
    let (i, j) = (x as usize, y as usize);
    let (fx, fy) = ((x - i as f64) as f32, (y - j as f64) as f32);
    let k = j * w + i;
    let (i1, j1) = (usize::from(fx > 0.0), if fy > 0.0 { w } else { 0 });
    let top = px[k] * (1.0 - fx) + px[k + i1] * fx;
    let low = px[k + j1] * (1.0 - fx) + px[k + j1 + i1] * fx;
    top * (1.0 - fy) + low * fy
}

// ------------------------------------------------------------------- the search over the shifts

/// The transforms of a plane, of its squares and of its mask.
struct Spectra {
    value: Vec<f32>,
    square: Vec<f32>,
    mask: Vec<f32>,
}

fn spectra(c: &Correlator, p: &Plane, mask: Option<&[f32]>) -> Spectra {
    let square: Vec<f32> = crate::parx::map_collect(&p.px[..], |v| v * v);
    let full;
    let mask = match mask {
        Some(m) => m,
        None => {
            full = vec![1f32; p.px.len()];
            &full
        }
    };
    Spectra { value: c.forward(&p.px, p.w, p.h), square: c.forward(&square, p.w, p.h), mask: c.forward(mask, p.w, p.h) }
}

/// The best shifts of `b` on `a`, each with its score: the correlation times the root of the
/// pixels it rests on, so that a sliver of overlap does not win by chance.
fn best_shifts(c: &Correlator, a: &Spectra, b: &Spectra, least: f32, count: usize) -> Vec<(f64, (f64, f64))> {
    let (n, m) = (c.width, c.height);
    let sum = c.correlate(&a.value, &b.value);
    let pa = c.correlate(&a.square, &b.mask);
    let pb = c.correlate(&a.mask, &b.square);
    let area = c.correlate(&a.mask, &b.mask);
    let mut score: Vec<f32> = (0..n * m)
        .map(|i| if area[i] < least || pa[i] <= 1e-3 || pb[i] <= 1e-3 { 0.0 } else { sum[i] / (pa[i] * pb[i]).sqrt() * area[i].sqrt() })
        .collect();
    let mut out = Vec::new();
    for _ in 0..count {
        let Some((i, best)) = score.iter().copied().enumerate().max_by(|p, q| p.1.total_cmp(&q.1)) else { break };
        if best <= 0.0 {
            break;
        }
        let (x, y) = (i % n, i / n);
        let signed = |v: usize, size: usize| if v > size / 2 { v as f64 - size as f64 } else { v as f64 };
        out.push((f64::from(best), (signed(x, n), signed(y, m))));
        for dy in 0..13 {
            for dx in 0..13 {
                score[(y + m + dy - 6) % m * n + (x + n + dx - 6) % n] = 0.0;
            }
        }
    }
    out
}

/// A pair of panels and the turn, in degrees, of the second one.
type Turn = ((usize, usize), f64);

/// The panels at one size, ready to be compared turned.
struct Turns {
    planes: Vec<Plane>,
    c: Correlator,
    ready: Vec<Spectra>,
}

impl Turns {
    fn new(planes: Vec<Plane>) -> Self {
        let reach = |f: fn(&Plane) -> usize| planes.iter().map(f).max().unwrap_or(1);
        let (w, h) = (reach(|p| p.w), reach(|p| p.h));
        // a turned panel is as wide as its diagonal
        let diagonal = (w as f64).hypot(h as f64).ceil() as usize + 2;
        let c = Correlator::new(w + diagonal, h + diagonal);
        let ready = parx::tasks(&planes, |p| spectra(&c, p, None));
        Self { planes, c, ready }
    }

    /// The best shift of every turn asked, with its score.
    fn search(&self, turns: &[Turn]) -> Vec<(Turn, f64, Similarity)> {
        // each turned panel is made once for all the panels it is compared with
        let mut jobs: Vec<(usize, f64)> = turns.iter().map(|t| (t.0.1, t.1)).collect();
        jobs.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
        jobs.dedup();
        let tried: Vec<Vec<_>> = parx::tasks(&jobs, |&(b, angle)| {
            let (p, mask, t) = turned(&self.planes[b], angle);
            let s = spectra(&self.c, &p, Some(&mask));
            let mut out = Vec::new();
            for turn in turns.iter().filter(|t| t.0.1 == b && t.1 == angle) {
                let a = turn.0.0;
                for (score, d) in best_shifts(&self.c, &self.ready[a], &s, least(&self.planes[a], &self.planes[b]), 1) {
                    out.push((*turn, score, Similarity { tx: t.tx + d.0, ty: t.ty + d.1, ..t }));
                }
            }
            out
        });
        tried.into_iter().flatten().collect()
    }
}

/// The pixels two panels must share, at least, in the search.
fn least(a: &Plane, b: &Plane) -> f32 {
    0.03 * a.px.len().min(b.px.len()) as f32
}

/// A plane turned by `angle` degrees about its first pixel and moved into view: the plane, its
/// mask and the movement.
fn turned(p: &Plane, angle: f64) -> (Plane, Vec<f32>, Similarity) {
    let (b, a) = angle.to_radians().sin_cos();
    let mut t = Similarity { a, b, tx: 0.0, ty: 0.0 };
    let (w1, h1) = ((p.w - 1) as f64, (p.h - 1) as f64);
    let corners = [(0.0, 0.0), (w1, 0.0), (0.0, h1), (w1, h1)].map(|c| t.at(c));
    let low = corners.iter().fold((f64::MAX, f64::MAX), |l, c| (l.0.min(c.0), l.1.min(c.1)));
    let top = corners.iter().fold((f64::MIN, f64::MIN), |l, c| (l.0.max(c.0), l.1.max(c.1)));
    (t.tx, t.ty) = (-low.0, -low.1);
    let (w, h) = ((top.0 - low.0).ceil() as usize + 1, (top.1 - low.1).ceil() as usize + 1);
    let back = t.inverse();
    let (mut px, mut mask) = (vec![0f32; w * h], vec![0f32; w * h]);
    crate::parx::chunks_mut_enum2(&mut px[..], &mut mask[..], w, |y, px, mask| {
        for (x, (px, mask)) in px.iter_mut().zip(mask).enumerate() {
            let q = back.at((x as f64, y as f64));
            if q.0 >= 0.0 && q.1 >= 0.0 && q.0 <= w1 && q.1 <= h1 {
                *px = between(&p.px, p.w, q.0, q.1);
                *mask = 1.0;
            }
        }
    });
    (Plane { w, h, px }, mask, t)
}

// ------------------------------------------------------------------- the matched points

/// From the pixels of a panel reduced by `k` to those of the whole panel.
fn grown(p: (f64, f64), k: f64) -> (f64, f64) {
    ((p.0 + 0.5) / k - 0.5, (p.1 + 0.5) / k - 0.5)
}

/// A model between whole panels, for panels reduced by `k`.
fn shrunk(m: &Similarity, k: f64) -> Similarity {
    let o = m.at(grown((0.0, 0.0), k));
    Similarity { a: m.a, b: m.b, tx: (o.0 + 0.5) * k - 0.5, ty: (o.1 + 0.5) * k - 0.5 }
}

/// A model between panels reduced by `k`, for the whole panels.
fn enlarged(m: &Similarity, k: f64) -> Similarity {
    let o = m.at(((0.5 * k) - 0.5, (0.5 * k) - 0.5));
    let (tx, ty) = grown(o, k);
    Similarity { a: m.a, b: m.b, tx, ty }
}

/// Whether a patch has detail along both its axes: along a smooth edge, such as the limb, every
/// position looks like the next one.
fn cornered(t: &[f32], side: usize) -> bool {
    let (mut xx, mut yy, mut xy) = (0f64, 0f64, 0f64);
    for y in 1..side - 1 {
        for x in 1..side - 1 {
            let i = y * side + x;
            let (gx, gy) = (f64::from(t[i + 1] - t[i - 1]), f64::from(t[i + side] - t[i - side]));
            xx += gx * gx;
            yy += gy * gy;
            xy += gx * gy;
        }
    }
    let half = 0.5 * (xx + yy);
    let least = half - (0.25 * (xx - yy).powi(2) + xy * xy).sqrt();
    least > 0.15 * half
}

/// The patch of `b` seen from `a` around `c`, matched on `a` within `reach` pixels: where it
/// falls, or `Some(None)` when it is not found with certainty; `None` when it has no detail.
fn matched(a: &Plane, b: &Plane, back: &Similarity, c: (i64, i64), reach: i64) -> Option<Option<(f64, f64)>> {
    let side = (2 * HALF + 1) as usize;
    let mut t = vec![0f32; side * side];
    let mut mean = 0f64;
    for (k, v) in t.iter_mut().enumerate() {
        let (dx, dy) = ((k % side) as i64 - HALF, (k / side) as i64 - HALF);
        let q = back.at(((c.0 + dx) as f64, (c.1 + dy) as f64));
        *v = between(&b.px, b.w, q.0, q.1);
        mean += f64::from(*v);
    }
    let count = (side * side) as f64;
    mean /= count;
    let mut power = 0f64;
    for v in &mut t {
        *v -= mean as f32;
        power += f64::from(*v * *v);
    }
    if power / count < 0.02 || !cornered(&t, side) {
        return None;
    }
    let miss = Some(None);
    let wide = (2 * reach + 1) as usize;
    let mut map = vec![0f64; wide * wide];
    for (k, out) in map.iter_mut().enumerate() {
        let (sx, sy) = ((k % wide) as i64 - reach, (k / wide) as i64 - reach);
        let (mut sum, mut square, mut cross) = (0f32, 0f32, 0f32);
        for j in 0..side {
            let y = (c.1 + sy - HALF) as usize + j;
            let x = (c.0 + sx - HALF) as usize;
            let row = &a.px[y * a.w + x..y * a.w + x + side];
            for (v, u) in row.iter().zip(&t[j * side..(j + 1) * side]) {
                sum += v;
                square += v * v;
                cross += v * u;
            }
        }
        let var = f64::from(square) - f64::from(sum) * f64::from(sum) / count;
        if var / count > 0.02 {
            *out = f64::from(cross) / (var * power).sqrt();
        }
    }
    let (best, value) = map.iter().copied().enumerate().max_by(|p, q| p.1.total_cmp(&q.1))?;
    let (x, y) = (best % wide, best / wide);
    if value < LEAST || x == 0 || y == 0 || x + 1 == wide || y + 1 == wide {
        return miss;
    }
    let top = |l: f64, m: f64, r: f64| {
        let d = l - 2.0 * m + r;
        if d < 0.0 { (0.5 * (l - r) / d).clamp(-0.5, 0.5) } else { 0.0 }
    };
    let fx = top(map[best - 1], value, map[best + 1]);
    let fy = top(map[best - wide], value, map[best + wide]);
    Some(Some(((c.0 + x as i64 - reach) as f64 + fx, (c.1 + y as i64 - reach) as f64 + fy)))
}

/// The panels at one size: the details, the reduction and the border left out.
struct Level {
    planes: Vec<Plane>,
    k: f64,
    trim: f64,
}

/// Matches up to `count` points over the overlap that `model` gives and fits the model again.
fn refine(l: &Level, a: usize, b: usize, model: &Similarity, reach: i64, count: usize, off: f64) -> Option<Link> {
    let (pa, pb) = (&l.planes[a], &l.planes[b]);
    let back = shrunk(model, l.k).inverse();
    let edge = (HALF + reach + 1) as f64 + l.trim;
    let turn = 1.0 + HALF as f64 * (back.a.abs() + back.b.abs()) + l.trim;
    let (w, h) = (pa.w as f64, pa.h as f64);
    let inside = |p: (f64, f64)| {
        let q = back.at(p);
        q.0 >= turn && q.1 >= turn && q.0 < pb.w as f64 - 1.0 - turn && q.1 < pb.h as f64 - 1.0 - turn
    };
    if w <= 2.0 * edge || h <= 2.0 * edge {
        return None;
    }
    // how much of the panel the other one covers gives the step of the points
    const PROBES: usize = 64;
    let probe = |i: usize, size: f64| edge + (size - 2.0 * edge) * (i as f64 + 0.5) / PROBES as f64;
    let shared = (0..PROBES * PROBES).filter(|i| inside((probe(i % PROBES, w), probe(i / PROBES, h)))).count();
    if shared == 0 {
        return None;
    }
    let area = (w - 2.0 * edge) * (h - 2.0 * edge) * shared as f64 / (PROBES * PROBES) as f64;
    let step = (area / count as f64).sqrt().max(12.0);
    let (nx, ny) = (((w - 2.0 * edge) / step).ceil() as usize, ((h - 2.0 * edge) / step).ceil() as usize);
    let spots: Vec<(i64, i64)> = (0..nx * ny)
        .map(|i| (edge + (i % nx) as f64 * step, edge + (i / nx) as f64 * step))
        .filter(|p| inside(*p))
        .map(|p| (p.0 as i64, p.1 as i64))
        .collect();
    let tried: Vec<Option<(Point, Point)>> =
        parx::tasks(&spots, |c| matched(pa, pb, &back, *c, reach).map(|m| m.map(|p| (p, back.at((c.0 as f64, c.1 as f64))))))
            .into_iter()
            .flatten()
            .collect();
    let detailed = tried.len();
    let found: Vec<(Point, Point)> = tried.into_iter().flatten().collect();
    if found.len() < POINTS {
        return None;
    }
    let single = |p: (f64, f64)| -> P2 { [p.0 as f32, p.1 as f32] };
    let from: Vec<P2> = found.iter().map(|m| single(m.1)).collect();
    let to: Vec<P2> = found.iter().map(|m| single(m.0)).collect();
    let fit = estimate_affine_partial_2d(&from, &to, off, 2000, 0.995, 10)?;
    let kept: Vec<_> = found.iter().zip(&fit.mask).filter(|(_, m)| **m != 0).map(|(p, _)| *p).collect();
    let m = Similarity { a: fit.model[0], b: fit.model[3], tx: fit.model[2], ty: fit.model[5] };
    // patches that lie on one another count as one
    let cell = (2 * HALF + 1) as f64;
    let mut cells: Vec<(i64, i64)> = kept.iter().map(|(p, _)| ((p.0 / cell) as i64, (p.1 / cell) as i64)).collect();
    cells.sort_unstable();
    cells.dedup();
    if cells.len() < POINTS || (kept.len() as f64) < SHARE * detailed as f64 || !(0.9..1.11).contains(&m.scale()) {
        return None;
    }
    let points = kept.into_iter().map(|(p, q)| (grown(p, l.k), grown(q, l.k))).collect();
    Some(Link { a, b, model: enlarged(&m, l.k), points })
}

/// The group of each panel, from the links.
fn groups(n: usize, links: &[Link]) -> Vec<usize> {
    let mut g: Vec<usize> = (0..n).collect();
    for l in links {
        let (from, to) = (g[l.b], g[l.a]);
        for v in &mut g {
            if *v == from {
                *v = to;
            }
        }
    }
    g
}

/// Solves the symmetric system `m x = v` by elimination with pivots.
fn solve(mut m: Vec<Vec<f64>>, mut v: Vec<f64>) -> Option<Vec<f64>> {
    let n = v.len();
    for i in 0..n {
        let p = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        if m[p][i].abs() < 1e-12 {
            return None;
        }
        m.swap(i, p);
        v.swap(i, p);
        let pivot = m[i].clone();
        for r in i + 1..n {
            let f = m[r][i] / pivot[i];
            if f != 0.0 {
                for (x, p) in m[r][i..].iter_mut().zip(&pivot[i..]) {
                    *x -= f * p;
                }
                v[r] -= f * v[i];
            }
        }
    }
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| m[i][k] * v[k]).sum();
        v[i] = (v[i] - s) / m[i][i];
    }
    Some(v)
}

/// One solution for all the panels: the points of every overlap fall together as closely as they
/// can, the reference stays where it is.
fn adjust(models: &mut [Option<Similarity>], links: &[Link], reference: usize) {
    const UNIT: f64 = 1000.0;
    let free: Vec<usize> = (0..models.len()).filter(|i| *i != reference && models[*i].is_some()).collect();
    let place = |i: usize| free.iter().position(|f| *f == i);
    for _ in 0..4 {
        let n = 4 * free.len();
        let (mut m, mut v) = (vec![vec![0f64; n]; n], vec![0f64; n]);
        for l in links {
            let (Some(ta), Some(tb)) = (models[l.a], models[l.b]) else { continue };
            for (p, q) in &l.points {
                let (x, y) = (ta.at(*p), tb.at(*q));
                let weight = 1.0 / (1.0 + ((x.0 - y.0).powi(2) + (x.1 - y.1).powi(2)) / 4.0);
                let (p, q) = ((p.0 / UNIT, p.1 / UNIT), (q.0 / UNIT, q.1 / UNIT));
                // the two rows of a panel at a point, over a, b, tx, ty
                let rows = |p: (f64, f64)| [[p.0, -p.1, 1.0, 0.0], [p.1, p.0, 0.0, 1.0]];
                let (ra, rb) = (rows(p), rows(q));
                for axis in 0..2 {
                    let mut terms: Vec<(usize, f64)> = Vec::with_capacity(8);
                    let mut known = 0.0;
                    for (panel, row, sign) in [(l.a, &ra[axis], 1.0), (l.b, &rb[axis], -1.0)] {
                        match place(panel) {
                            Some(at) => terms.extend(row.iter().enumerate().map(|(k, c)| (4 * at + k, sign * c))),
                            None => known -= sign * [p, q][usize::from(panel == l.b)].pick(axis),
                        }
                    }
                    for (i, ci) in &terms {
                        for (k, ck) in &terms {
                            m[*i][*k] += weight * ci * ck;
                        }
                        v[*i] += weight * ci * known;
                    }
                }
            }
        }
        let Some(x) = solve(m, v) else { return };
        for (k, i) in free.iter().enumerate() {
            models[*i] = Some(Similarity { a: x[4 * k], b: x[4 * k + 1], tx: UNIT * x[4 * k + 2], ty: UNIT * x[4 * k + 3] });
        }
    }
}

trait Pick {
    fn pick(&self, axis: usize) -> f64;
}

impl Pick for (f64, f64) {
    fn pick(&self, axis: usize) -> f64 {
        if axis == 0 { self.0 } else { self.1 }
    }
}

fn corners(w: usize, h: usize, trim: usize) -> [(f64, f64); 4] {
    let (x0, y0, x1, y1) = (trim as f64, trim as f64, (w - 1 - trim) as f64, (h - 1 - trim) as f64);
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn bounds(points: &[(f64, f64)]) -> (Point, Point) {
    points
        .iter()
        .fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(l, t), p| ((l.0.min(p.0), l.1.min(p.1)), (t.0.max(p.0), t.1.max(p.1))))
}

/// The field that brings the points of a panel half way to those of its neighbours.
fn field(shifts: &[(Point, Point)], area: (Point, Point), spacing: f64) -> Field {
    const SIDE: usize = 49;
    if shifts.is_empty() {
        return Field::default();
    }
    let (origin, top) = area;
    let last = (SIDE - 1) as f64;
    let step = (((top.0 - origin.0) / last).max(1e-6), ((top.1 - origin.1) / last).max(1e-6));
    let sigma = 1.5 * spacing;
    let k = 0.5 / (sigma * sigma);
    let nodes = parx::collect_range(SIDE * SIDE, |i| {
        let (x, y) = (origin.0 + (i % SIDE) as f64 * step.0, origin.1 + (i / SIDE) as f64 * step.1);
        let (mut sx, mut sy, mut sum) = (0.0, 0.0, 0.3);
        for (p, s) in shifts {
            let d = ((p.0 - x).powi(2) + (p.1 - y).powi(2)) * k;
            if d < 12.0 {
                let w = (-d).exp();
                sx += w * s.0;
                sy += w * s.1;
                sum += w;
            }
        }
        ((sx / sum) as f32, (sy / sum) as f32)
    });
    Field { origin, step, side: SIDE, shifts: nodes }
}

// ------------------------------------------------------------------- the light

/// The light of `y` that becomes that of `x`: the factor and the two means, from the pixels of an
/// overlap. The factor is the same read either way.
fn light_of(pairs: &[(f32, f32)]) -> Option<(f64, f64, f64)> {
    let mut kept: Vec<(f64, f64)> = pairs.iter().map(|p| (f64::from(p.0), f64::from(p.1))).collect();
    let mut out = None;
    for _ in 0..3 {
        if kept.len() < 30 {
            break;
        }
        let n = kept.len() as f64;
        let (mx, my) = kept.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
        let (vx, vy, c) = kept.iter().fold((0.0, 0.0, 0.0), |s, p| {
            let (x, y) = (p.0 - mx, p.1 - my);
            (s.0 + x * x / n, s.1 + y * y / n, s.2 + x * y / n)
        });
        // an even overlap says nothing of the contrast: its mean gives the factor
        let gain = if vy > 1e-8 && vx > 1e-8 && c / (vx * vy).sqrt() > 0.6 { (vx / vy).sqrt() } else { mx / my.max(1e-6) };
        if !(0.05..20.0).contains(&gain) {
            break;
        }
        out = Some((gain, mx, my));
        let off = |p: &(f64, f64)| (p.0 - mx - gain * (p.1 - my)).abs();
        let mean = kept.iter().map(off).sum::<f64>() / n;
        kept.retain(|p| off(p) <= 3.0 * mean + 1e-6);
    }
    out
}

/// What two panels have in common: the panels, the logarithm of the factor between them, the mean
/// of each and the pixels compared.
type Shared = (usize, usize, f64, f64, f64, f64);

/// The factor and the term of every panel in one channel.
fn lights(planes: &[Plane], models: &[Option<Similarity>], links: &[Link], k: f64, trim: f64, reference: usize) -> Vec<(f64, f64)> {
    let n = planes.len();
    let mut out = vec![(1.0, 0.0); n];
    let mut pairs = Vec::new();
    for l in links {
        let (Some(ta), Some(tb)) = (models[l.a], models[l.b]) else { continue };
        let back = shrunk(&tb.inverse().after(&ta), k);
        let (pa, pb) = (&planes[l.a], &planes[l.b]);
        let edge = trim.ceil() as usize + 2;
        let far = edge as f64;
        let mut seen = Vec::new();
        for y in (edge..pa.h.saturating_sub(edge)).step_by(2) {
            for x in (edge..pa.w.saturating_sub(edge)).step_by(2) {
                let q = back.at((x as f64, y as f64));
                if q.0 < far || q.1 < far || q.0 >= pb.w as f64 - 1.0 - far || q.1 >= pb.h as f64 - 1.0 - far {
                    continue;
                }
                let v = (pa.px[y * pa.w + x], between(&pb.px, pb.w, q.0, q.1));
                if v.0 > 0.002 && v.1 > 0.002 && v.0 < 0.97 && v.1 < 0.97 {
                    seen.push(v);
                }
            }
        }
        if let Some((gain, x, y)) = light_of(&seen) {
            pairs.push((l.a, l.b, gain.ln(), x, y, seen.len() as f64));
        }
    }
    // `u_a - u_b = d` over the pairs, the reference at zero and every panel lightly held there
    let settle = |d: &dyn Fn(&Shared) -> f64| -> Option<Vec<f64>> {
        let (mut m, mut v) = (vec![vec![0f64; n]; n], vec![0f64; n]);
        for p in &pairs {
            let (a, b, w, d) = (p.0, p.1, p.5, d(p));
            m[a][a] += w;
            m[b][b] += w;
            m[a][b] -= w;
            m[b][a] -= w;
            v[a] += w * d;
            v[b] -= w * d;
        }
        for (i, row) in m.iter_mut().enumerate() {
            row[i] += if i == reference { 1e12 } else { 1e-3 };
        }
        solve(m, v)
    };
    let Some(logs) = settle(&|p| -p.2) else { return out };
    let gains: Vec<f64> = logs.iter().map(|g| g.exp()).collect();
    let Some(terms) = settle(&|p| gains[p.1] * p.4 - gains[p.0] * p.3) else { return out };
    for (o, (g, t)) in out.iter_mut().zip(gains.iter().zip(&terms)) {
        *o = (*g, *t);
    }
    out
}

// ------------------------------------------------------------------- the alignment

/// Finds the place and the light of every panel. `progress` goes from 0 to 1.
pub fn align(panels: &[Image], o: &SurfaceOptions, progress: &(dyn Fn(f64) + Sync)) -> Result<Layout> {
    let n = panels.len();
    let bad = |text: String| Err(Error::param("surface_mosaic", text));
    if n < 2 {
        return bad("at least two panels are required".into());
    }
    if n >= usize::from(NONE) {
        return bad("too many panels".into());
    }
    if o.reference.is_some_and(|r| r >= n) {
        return bad("the reference is not one of the panels".into());
    }
    if panels.iter().any(|p| p.channels() != panels[0].channels()) {
        return bad("some panels are in color and others are not".into());
    }
    if panels.iter().any(|p| p.width().min(p.height()) < 64 + 2 * o.trim) {
        return bad("a panel is too small".into());
    }
    let longest = panels.iter().map(|p| p.width().max(p.height())).max().unwrap_or(1) as f64;
    let whole: Vec<Vec<f32>> = panels.iter().map(luminance).collect();
    let level = |side: f64, fine: f64, wide: f64| {
        let k = (side / longest).min(1.0);
        let planes = parx::task_range(n, |i| details(&reduced(&whole[i], panels[i].width(), panels[i].height(), k), fine, wide));
        Level { planes, k, trim: o.trim as f64 * k }
    };
    stop::point();
    let coarse = level(COARSE, 1.0, 6.0);
    let first = level(LEVELS[0], 0.8, 8.0);
    progress(0.1);
    let reach = |f: fn(&Plane) -> usize| coarse.planes.iter().map(f).max().unwrap_or(1);
    let (w, h) = (reach(|p| p.w), reach(|p| p.h));
    let straight = Correlator::new(2 * w, 2 * h);
    let ready = parx::tasks(&coarse.planes, |p| spectra(&straight, p, None));
    let check = |a: usize, b: usize, tries: Vec<(f64, Similarity)>| -> Option<Link> {
        tries.iter().find_map(|(_, m)| {
            let link = refine(&first, a, b, &enlarged(m, coarse.k), 10, 150, 3.0)?;
            // the place found by chance does not stand a second, closer look
            refine(&first, a, b, &link.model, 3, 300, 1.5)
        })
    };
    let every: Vec<(usize, usize)> = (0..n).flat_map(|a| (a + 1..n).map(move |b| (a, b))).collect();
    let mut links: Vec<Link> = parx::tasks(&every, |&(a, b)| {
        let found = best_shifts(&straight, &ready[a], &ready[b], least(&coarse.planes[a], &coarse.planes[b]), 2);
        check(a, b, found.into_iter().map(|(s, d)| (s, Similarity { tx: d.0, ty: d.1, ..Similarity::SAME })).collect())
    })
    .into_iter()
    .flatten()
    .collect();
    progress(0.35);
    // the panels still alone are turned: a little, upside down, then all the way round
    let small = (1..=8).flat_map(|i| [f64::from(2 * i), f64::from(-2 * i)]);
    let near: Vec<f64> = small.clone().chain(std::iter::once(180.0)).chain(small.map(|a| 180.0 + a)).collect();
    let far: Vec<f64> = (0..120).map(|i| f64::from(3 * i)).filter(|a| (*a - 180.0).abs() > 16.0 && *a > 16.0 && *a < 344.0).collect();
    let mut wide: Option<(Turns, Turns)> = None;
    for (step, angles) in [near, far].into_iter().enumerate() {
        let g = groups(n, &links);
        let apart: Vec<(usize, usize)> = every.iter().copied().filter(|(a, b)| g[*a] != g[*b]).collect();
        if apart.is_empty() {
            break;
        }
        stop::point();
        let (half, full) = wide.get_or_insert_with(|| {
            // every turn is tried at half the size, the best of them again at the whole one
            let half = level(0.5 * COARSE, 1.0, 6.0).planes;
            (Turns::new(half), Turns::new(coarse.planes.clone()))
        });
        let all: Vec<Turn> = apart.iter().flat_map(|p| angles.iter().map(|t| (*p, *t))).collect();
        let rough = half.search(&all);
        progress(0.35 + 0.125 * step as f64 + 0.06);
        let mut again: Vec<Turn> = Vec::new();
        for pair in &apart {
            let mut own: Vec<(f64, f64)> = rough.iter().filter(|t| t.0.0 == *pair).map(|t| (t.1, t.0.1)).collect();
            own.sort_by(|p, q| q.0.total_cmp(&p.0));
            for (_, angle) in own.into_iter().take(KEPT) {
                again.extend([-1.0, 0.0, 1.0].map(|d| (*pair, angle + d)));
            }
        }
        again.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
        again.dedup();
        let tried = full.search(&again);
        progress(0.35 + 0.125 * (step + 1) as f64);
        links.extend(
            parx::tasks(&apart, |&(a, b)| {
                let mut own: Vec<(f64, Similarity)> = tried.iter().filter(|t| t.0.0 == (a, b)).map(|t| (t.1, t.2)).collect();
                own.sort_by(|p, q| q.0.total_cmp(&p.0));
                own.truncate(4);
                check(a, b, own)
            })
            .into_iter()
            .flatten(),
        );
    }
    drop(wide);
    progress(0.6);
    if links.is_empty() {
        return bad(APART.into());
    }
    // the finer sizes, on the pairs that belong together
    let mut done = first.k;
    for side in &LEVELS[1..] {
        if done >= 1.0 {
            break;
        }
        stop::point();
        let l = level(*side, 0.8, 8.0);
        done = l.k;
        // a pair that no longer agrees on finer details was one by chance
        let last = *side == LEVELS[LEVELS.len() - 1];
        links =
            links.into_iter().filter_map(|link| refine(&l, link.a, link.b, &link.model, 4, 400, 2.0).or(last.then_some(link))).collect();
    }
    progress(0.85);
    if links.is_empty() {
        return bad(APART.into());
    }
    // the panels joined to the reference, or the largest group
    let g = groups(n, &links);
    let size = |i: usize| g.iter().filter(|v| **v == g[i]).count();
    let ties = |i: usize| links.iter().filter(|l| l.a == i || l.b == i).fold((0, 0), |s, l| (s.0 + 1, s.1 + l.points.len()));
    let reference = o.reference.unwrap_or_else(|| (0..n).rev().max_by_key(|i| (size(*i), ties(*i))).unwrap_or(0));
    if size(reference) < 2 {
        return bad("the reference panel shares no details with the others".into());
    }
    let mut models: Vec<Option<Similarity>> = vec![None; n];
    models[reference] = Some(Similarity::SAME);
    while let Some((i, m)) =
        links.iter().filter(|l| models[l.a].is_some() != models[l.b].is_some()).max_by_key(|l| l.points.len()).and_then(|l| {
            match (models[l.a], models[l.b]) {
                (Some(a), None) => Some((l.b, a.after(&l.model))),
                (None, Some(b)) => Some((l.a, b.after(&l.model.inverse()))),
                _ => None,
            }
        })
    {
        models[i] = Some(m);
    }
    links.retain(|l| models[l.a].is_some() && models[l.b].is_some());
    adjust(&mut models, &links, reference);
    // what the solution leaves at the points
    let (mut left, mut points) = (0.0, 0);
    let mut shifts: Vec<Vec<(Point, Point)>> = vec![Vec::new(); n];
    for l in &links {
        let (Some(ta), Some(tb)) = (models[l.a], models[l.b]) else { continue };
        for (p, q) in &l.points {
            let (x, y) = (ta.at(*p), tb.at(*q));
            let d = (y.0 - x.0, y.1 - x.1);
            left += d.0 * d.0 + d.1 * d.1;
            points += 1;
            shifts[l.a].push((x, (0.5 * d.0, 0.5 * d.1)));
            shifts[l.b].push((y, (-0.5 * d.0, -0.5 * d.1)));
        }
    }
    let channels = panels[0].channels();
    let mut light = vec![vec![(1.0, 0.0); channels]; n];
    if o.light {
        let k = first.k;
        for c in 0..channels {
            stop::point();
            let planes = parx::task_range(n, |i| {
                let px = panels[i].planes().nth(c).unwrap_or(&[]);
                let mut p = reduced(px, panels[i].width(), panels[i].height(), k);
                p.px = blur(&p.px, p.w, p.h, 2.0);
                p
            });
            for (i, v) in lights(&planes, &models, &links, k, first.trim, reference).into_iter().enumerate() {
                light[i][c] = v;
            }
        }
    }
    let placed: Vec<Option<Placement>> = models
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let model = (*m)?;
            let field = if o.local && !shifts[i].is_empty() {
                let area = bounds(&corners(panels[i].width(), panels[i].height(), 0).map(|c| model.at(c)));
                let (low, top) = bounds(&shifts[i].iter().map(|s| s.0).collect::<Vec<_>>());
                let spacing = ((top.0 - low.0) * (top.1 - low.1) / shifts[i].len() as f64).sqrt().max(24.0 / done);
                field(&shifts[i], area, spacing)
            } else {
                Field::default()
            };
            Some(Placement { model, light: std::mem::take(&mut light[i]), field })
        })
        .collect();
    // the distance left once the panels are bent
    if o.local {
        left = 0.0;
        for l in &links {
            let (Some(a), Some(b)) = (&placed[l.a], &placed[l.b]) else { continue };
            for (p, q) in &l.points {
                let (x, y) = (a.model.at(*p), b.model.at(*q));
                let (sx, sy) = (a.field.at(x), b.field.at(y));
                left += (y.0 + sy.0 - x.0 - sx.0).powi(2) + (y.1 + sy.1 - x.1 - sx.1).powi(2);
            }
        }
    }
    progress(1.0);
    Ok(Layout { reference, panels: placed, points, error: (left / points.max(1) as f64).sqrt() })
}

// ------------------------------------------------------------------- the blend

/// Half the size, each pixel the weighted mean of five by five.
fn halved(p: &Plane) -> Plane {
    const K: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
    let (w, h) = (p.w.div_ceil(2), p.h.div_ceil(2));
    let mut rows = vec![0f32; w * p.h];
    parx::chunks_mut_enum(&mut rows, w, |y, row| {
        let src = &p.px[y * p.w..(y + 1) * p.w];
        for (x, v) in row.iter_mut().enumerate() {
            *v = K.iter().enumerate().map(|(k, c)| c * src[(2 * x + k).saturating_sub(2).min(p.w - 1)]).sum();
        }
    });
    let mut px = vec![0f32; w * h];
    parx::chunks_mut_enum(&mut px, w, |y, row| {
        for (k, c) in K.iter().enumerate() {
            let j = (2 * y + k).saturating_sub(2).min(p.h - 1);
            for (v, s) in row.iter_mut().zip(&rows[j * w..(j + 1) * w]) {
                *v += c * s;
            }
        }
    });
    Plane { w, h, px }
}

/// Back to `w` by `h`: `out(row, values)` for every row.
fn doubled(p: &Plane, w: usize, h: usize) -> Vec<f32> {
    let mut px = vec![0f32; w * h];
    // an even pixel lies on one of the small ones, an odd pixel between two
    let spread = |i: usize, last: usize| -> [(usize, f32); 3] {
        let c = (i / 2).min(last);
        if i % 2 == 0 {
            [(c.saturating_sub(1), 0.125), (c, 0.75), ((c + 1).min(last), 0.125)]
        } else {
            [(c, 0.5), ((c + 1).min(last), 0.5), (c, 0.0)]
        }
    };
    parx::chunks_mut_enum(&mut px, w, |y, row| {
        let mut line = vec![0f32; p.w];
        for (j, c) in spread(y, p.h - 1) {
            for (v, s) in line.iter_mut().zip(&p.px[j * p.w..(j + 1) * p.w]) {
                *v += c * s;
            }
        }
        for (x, v) in row.iter_mut().enumerate() {
            *v = spread(x, p.w - 1).iter().map(|(i, c)| c * line[*i]).sum();
        }
    });
    px
}

/// Gives the pixels outside `mask` values that continue those inside, so that the border of a
/// panel is no edge for the blend.
fn filled(p: Plane, mask: Plane) -> Plane {
    let (w, h) = (p.w, p.h);
    if w.max(h) <= 2 || !crate::parx::any(&mask.px, |m| !matches!(m.partial_cmp(&0.0), Some(std::cmp::Ordering::Greater))) {
        let mut p = p;
        crate::parx::each_mut_zip(&mut p.px[..], &mask.px[..], |v, m| *v = if *m > 0.0 { *v / m } else { 0.0 });
        return p;
    }
    let small = filled(halved(&p), halved(&mask));
    let mut px = doubled(&small, w, h);
    parx::chunks_mut_enum(&mut px, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let m = mask.px[y * w + x];
            if m > 0.0 {
                *v = p.px[y * w + x] / m;
            }
        }
    });
    Plane { w, h, px }
}

/// A panel seen from the mosaic.
struct View<'a> {
    planes: Vec<&'a [f32]>,
    w: usize,
    h: usize,
    back: Similarity,
    place: &'a Placement,
    trim: f64,
    origin: (f64, f64),
    /// The rectangle of the mosaic it covers: x, y, width, height.
    area: (usize, usize, usize, usize),
}

impl View<'_> {
    /// The pixel of the panel under one of the mosaic.
    fn under(&self, x: usize, y: usize) -> (f64, f64) {
        let p = (x as f64 + self.origin.0, y as f64 + self.origin.1);
        let s = self.place.field.at(p);
        self.back.at((p.0 - s.0, p.1 - s.1))
    }

    /// The distance from the border, negative outside: a pixel reaches half a step past its centre,
    /// so that a shift of a fraction of a pixel leaves no empty row at the edge of the mosaic.
    fn depth(&self, q: (f64, f64)) -> f64 {
        q.0.min(q.1).min((self.w - 1) as f64 - q.0).min((self.h - 1) as f64 - q.1) + 0.5 - self.trim
    }

    /// The value between the pixels, by cubics kept between the pixels they rest on.
    fn value(&self, plane: &[f32], q: (f64, f64)) -> f32 {
        let (i, j) = (q.0.floor(), q.1.floor());
        let weights = astrot_cv::warp::catmull_rom_weights;
        let (wx, wy) = (weights((q.0 - i) as f32), weights((q.1 - j) as f32));
        let (i, j) = (i as i64, j as i64);
        let (mut sum, mut low, mut top) = (0f32, f32::MAX, f32::MIN);
        for (r, cy) in wy.iter().enumerate() {
            let y = (j - 1 + r as i64).clamp(0, self.h as i64 - 1) as usize;
            for (c, cx) in wx.iter().enumerate() {
                let x = (i - 1 + c as i64).clamp(0, self.w as i64 - 1) as usize;
                let v = plane[y * self.w + x];
                let v = if v.is_finite() { v } else { 0.0 };
                sum += cy * cx * v;
                (low, top) = (low.min(v), top.max(v));
            }
        }
        sum.clamp(low, top)
    }
}

/// The size of the levels under a `w` by `h` plane.
fn sizes(w: usize, h: usize, levels: usize) -> Vec<(usize, usize)> {
    let mut out = vec![(w, h)];
    for _ in 0..levels {
        let (w, h) = out[out.len() - 1];
        out.push((w.div_ceil(2), h.div_ceil(2)));
    }
    out
}

/// Adds `values * weights` of a tile at `(x0, y0)` to a level of the mosaic.
fn add(sum: &mut [f32], w: usize, tile: &Plane, weights: Option<&Plane>, x0: usize, y0: usize) {
    let h = sum.len() / w;
    let rows = tile.h.min(h.saturating_sub(y0));
    let cols = tile.w.min(w.saturating_sub(x0));
    parx::chunks_mut_enum(&mut sum[y0 * w..(y0 + rows) * w], w, |y, row| {
        for (x, v) in row[x0..x0 + cols].iter_mut().enumerate() {
            let i = y * tile.w + x;
            *v += tile.px[i] * weights.map_or(1.0, |m| m.px[i]);
        }
    });
}

/// Joins the panels as `layout` places them. `progress` goes from 0 to 1.
pub fn compose(panels: &[Image], layout: &Layout, o: &SurfaceOptions, progress: &(dyn Fn(f64) + Sync)) -> Result<SurfaceMosaic> {
    let bad = |text: String| Err(Error::param("surface_mosaic", text));
    let placed: Vec<(usize, &Placement)> = layout.panels.iter().enumerate().filter_map(|(i, p)| Some((i, p.as_ref()?))).collect();
    let quad = |i: usize, p: &Placement, trim: usize| corners(panels[i].width(), panels[i].height(), trim).map(|c| p.model.at(c));
    let all: Vec<(f64, f64)> = placed.iter().flat_map(|(i, p)| quad(*i, p, o.trim)).collect();
    let (low, top) = bounds(&all);
    // a panel that sticks out by less than a quarter of a pixel makes no row of its own
    let origin = ((low.0 + 0.25).floor(), (low.1 + 0.25).floor());
    let size = ((top.0 - 0.25).ceil() - origin.0 + 1.0, (top.1 - 0.25).ceil() - origin.1 + 1.0);
    if !(size.0 >= 1.0 && size.1 >= 1.0 && size.0 <= LARGEST && size.1 <= LARGEST) {
        return bad(format!("the mosaic would be {} x {} pixels", size.0, size.1));
    }
    let (w, h) = (size.0 as usize, size.1 as usize);
    let channels = panels[0].channels();
    let mut levels = if o.blend < 2 { 0 } else { (o.blend as f64).log2().ceil() as usize };
    while levels > 0 && w.min(h) >> levels < 2 {
        levels -= 1;
    }
    let block = 1usize << levels;
    let views: Vec<View<'_>> = placed
        .iter()
        .map(|(i, p)| {
            let (l, t) = bounds(&quad(*i, p, 0));
            // on the grid of the coarsest level, with the room the blend takes
            let from = |v: f64, o: f64| ((v - o).max(0.0) as usize / block).saturating_sub(1) * block;
            let to = |v: f64, o: f64, size: usize| ((((v - o).max(0.0) as usize) / block + 2) * block).min(size);
            let (x0, y0) = (from(l.0, origin.0).min(w - 1) / block * block, from(l.1, origin.1).min(h - 1) / block * block);
            let area = (x0, y0, to(t.0, origin.0, w) - x0, to(t.1, origin.1, h) - y0);
            let img = &panels[*i];
            let trim = o.trim as f64;
            View { planes: img.planes().collect(), w: img.width(), h: img.height(), back: p.model.inverse(), place: p, trim, origin, area }
        })
        .collect();
    let tile = views.iter().map(|v| v.area.2 * v.area.3).max().unwrap_or(0);
    let need = 4 * (w * h * (4 * (channels + 1)).div_ceil(3) + w * h * 2 + tile * 8);
    if let Some(free) = astrot_core::host::available_memory_bytes()
        && need as u64 > free / 10 * 9
    {
        let gb = |b: u64| b as f64 / 1e9;
        return bad(format!(
            "a mosaic of {w} x {h} pixels needs {:.1} GB of memory and {:.1} GB are free: close other images or reduce the panels",
            gb(need as u64),
            gb(free)
        ));
    }
    // each pixel belongs to the panel whose border is farthest
    let mut owner = vec![NONE; w * h];
    {
        let mut best = vec![0f32; w * h];
        for (k, v) in views.iter().enumerate() {
            stop::point();
            let (x0, y0, tw, th) = v.area;
            parx::chunks_mut_enum2(&mut owner[y0 * w..(y0 + th) * w], &mut best[y0 * w..(y0 + th) * w], w, |y, own, best| {
                for x in x0..x0 + tw {
                    let d = v.depth(v.under(x, y0 + y)) as f32 + 1.0;
                    if d >= 1.0 && d > best[x] {
                        (own[x], best[x]) = (k as u16, d);
                    }
                }
            });
        }
    }
    let dims = sizes(w, h, levels);
    let mut sums: Vec<Vec<Vec<f32>>> = (0..channels).map(|_| dims.iter().map(|d| vec![0f32; d.0 * d.1]).collect()).collect();
    let mut weights: Vec<Vec<f32>> = dims.iter().map(|d| vec![0f32; d.0 * d.1]).collect();
    for (k, v) in views.iter().enumerate() {
        let (x0, y0, tw, th) = v.area;
        let mut own = Plane { w: tw, h: th, px: vec![0f32; tw * th] };
        parx::chunks_mut_enum(&mut own.px, tw, |y, row| {
            for (x, m) in row.iter_mut().enumerate() {
                *m = f32::from(u8::from(owner[(y0 + y) * w + x0 + x] == k as u16));
            }
        });
        let mut masks = vec![own];
        for _ in 0..levels {
            let next = halved(&masks[masks.len() - 1]);
            masks.push(next);
        }
        for (l, m) in masks.iter().enumerate() {
            add(&mut weights[l], dims[l].0, m, None, x0 >> l, y0 >> l);
        }
        for (c, sum) in sums.iter_mut().enumerate() {
            stop::point();
            let (gain, term) = v.place.light[c];
            let mut px = vec![0f32; tw * th];
            let mut inside = vec![0f32; tw * th];
            parx::chunks_mut_enum2(&mut px, &mut inside, tw, |y, row, seen| {
                for (x, (o, m)) in row.iter_mut().zip(seen.iter_mut()).enumerate() {
                    let q = v.under(x0 + x, y0 + y);
                    if v.depth(q) >= 0.0 {
                        *o = (f64::from(v.value(v.planes[c], q)) * gain + term) as f32;
                        *m = 1.0;
                    }
                }
            });
            let mut g = filled(Plane { w: tw, h: th, px }, Plane { w: tw, h: th, px: inside });
            for (l, m) in masks.iter().enumerate() {
                if l == levels {
                    add(&mut sum[l], dims[l].0, &g, Some(m), x0 >> l, y0 >> l);
                    break;
                }
                let next = halved(&g);
                let wide = doubled(&next, g.w, g.h);
                parx::each_mut_zip(&mut g.px, &wide, |v, s| *v -= s);
                add(&mut sum[l], dims[l].0, &g, Some(m), x0 >> l, y0 >> l);
                g = next;
            }
            progress(0.9 * (k * channels + c + 1) as f64 / (views.len() * channels) as f64);
        }
    }
    let kept = if o.crop { crate::autocrop::largest_rectangle(|i| owner[i] != NONE, w, h) } else { None };
    let (cx, cy, cw, ch) = kept.map_or((0, 0, w, h), |r| (r.x, r.y, r.width, r.height));
    let mut data = Vec::with_capacity(cw * ch * channels);
    for sum in sums {
        stop::point();
        let mut low: Option<Plane> = None;
        for (l, mut px) in sum.into_iter().enumerate().rev() {
            parx::each_mut_zip(&mut px, &weights[l], |v, m| *v = if *m > 1e-6 { *v / m } else { 0.0 });
            let (lw, lh) = dims[l];
            if let Some(s) = low {
                let wide = doubled(&s, lw, lh);
                parx::each_mut_zip(&mut px, &wide, |v, s| *v += s);
            }
            low = Some(Plane { w: lw, h: lh, px });
        }
        if let Some(mut full) = low {
            parx::each_mut_zip(&mut full.px, &owner, |v, k| *v = if *k == NONE { 0.0 } else { v.max(0.0) });
            let at = data.len();
            data.resize(at + cw * ch, 0.0);
            parx::chunks_exact_mut_enum(&mut data[at..], cw, |k, row| row.copy_from_slice(&full.px[(cy + k) * w + cx..][..cw]));
        }
    }
    // a gain can take the lights above white: the whole mosaic is dimmed rather than cut
    let brightest = |v: &[f32]| parx::extremes(v).1.max(0.0);
    let before = panels.iter().flat_map(Image::planes).map(brightest).fold(1f32, f32::max);
    let after = brightest(&data);
    let dimmed = if after > before { before / after } else { 1.0 };
    if dimmed < 1.0 {
        parx::each_mut(&mut data, |v| *v *= dimmed);
    }
    let image = Image::from_planar(cw, ch, channels, data)?;
    let mut outline = vec![None; panels.len()];
    for (i, p) in &placed {
        outline[*i] = Some(quad(*i, p, o.trim).map(|c| (c.0 - origin.0 - cx as f64, c.1 - origin.1 - cy as f64)));
    }
    progress(1.0);
    Ok(SurfaceMosaic { image, corners: outline, dimmed: f64::from(dimmed) })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    /// A piece of a cratered disc with its limb and its terminator.
    fn moon(w: usize, h: usize, seed: u32) -> Vec<f32> {
        let mut seed = seed;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(seed >> 8) / f64::from(1u32 << 24)
        };
        let craters: Vec<(f64, f64, f64, f64)> =
            (0..900).map(|_| (next() * w as f64, next() * h as f64, 2.0 + 22.0 * next().powi(5), 0.06 + 0.12 * next())).collect();
        let mut out = vec![0f32; w * h];
        parx::chunks_mut_enum(&mut out, w, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let (x, y) = (x as f64, y as f64);
                let r = ((x - 0.45 * w as f64).hypot(y - 0.5 * h as f64)) / (0.52 * w as f64);
                let mut v = 0.25 + 0.3 * x / w as f64;
                for (cx, cy, s, d) in &craters {
                    let t = (x - cx).hypot(y - cy) / s;
                    if t < 2.0 {
                        v += d * ((-(t - 1.0).powi(2) * 8.0).exp() * (1.0 + (x - cx) / s) - (-t * t * 2.0).exp());
                    }
                }
                *o = (v * (1.0 / (1.0 + ((r - 1.0) * 160.0).exp()))).clamp(0.0, 1.0) as f32;
            }
        });
        out
    }

    /// The panel that `model` puts on the scene, with its own light and noise.
    fn panel(scene: &[f32], sw: usize, size: (usize, usize), model: &Similarity, light: (f32, f32), seed: u32) -> Image {
        let (w, h) = size;
        let mut r = seed;
        let px = (0..w * h)
            .map(|i| {
                let p = model.at(((i % w) as f64, (i / w) as f64));
                r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = ((r >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.01;
                (between(scene, sw, p.0, p.1) * light.0 + light.1 + noise).clamp(0.0, 1.0)
            })
            .collect();
        Image::from_planar(w, h, 1, px).unwrap()
    }

    fn placed(angle: f64, scale: f64, tx: f64, ty: f64) -> Similarity {
        let (s, c) = angle.to_radians().sin_cos();
        Similarity { a: scale * c, b: scale * s, tx, ty }
    }

    #[test]
    fn a_similarity_and_its_inverse_undo_each_other() {
        let m = placed(31.0, 1.07, 40.0, -12.0);
        let p = m.after(&m.inverse()).at((17.0, 91.0));
        assert!((p.0 - 17.0).abs() < 1e-9 && (p.1 - 91.0).abs() < 1e-9);
        let k = 0.37;
        let back = enlarged(&shrunk(&m, k), k).at((300.0, 200.0));
        let want = m.at((300.0, 200.0));
        assert!((back.0 - want.0).abs() < 1e-9 && (back.1 - want.1).abs() < 1e-9);
    }

    /// Four panels with their own rotation, scale and light, one of them upside down, and one of
    /// another surface: the first four rebuild the scene, the last is left out.
    #[test]
    fn panels_find_their_places_and_rebuild_the_surface() {
        let (sw, sh) = (900usize, 700usize);
        let scene = moon(sw, sh, 7);
        let truth = [
            placed(0.0, 1.0, 20.0, 15.0),
            placed(1.7, 1.0, 420.0, 10.0),
            placed(180.0, 1.0, 470.0, 672.0),
            placed(-2.3, 1.012, 405.0, 285.0),
        ];
        let lights = [(1.0, 0.0), (0.8, 0.02), (1.15, 0.0), (0.7, 0.05)];
        let mut panels: Vec<Image> =
            truth.iter().zip(lights).enumerate().map(|(i, (m, l))| panel(&scene, sw, (450, 400), m, l, i as u32 + 1)).collect();
        let other = moon(1300, 700, 4242);
        panels.push(panel(&other, 1300, (450, 400), &placed(77.0, 1.0, 420.0, 60.0), (1.0, 0.0), 9));
        let o = SurfaceOptions { reference: Some(0), trim: 4, blend: 32, ..SurfaceOptions::default() };
        let l = align(&panels, &o, &|_| ()).unwrap();
        assert!(l.panels[4].is_none(), "another surface stays out: {:?}", l.panels[4]);
        assert!(l.error < 0.4 && l.points > 100, "{} on {}", l.error, l.points);
        for (i, t) in truth.iter().enumerate() {
            let got = l.panels[i].as_ref().unwrap();
            for c in corners(450, 400, 0) {
                let (g, w) = (got.model.at(c), t.at(c));
                let d = (g.0 + 20.0 - w.0).hypot(g.1 + 15.0 - w.1);
                assert!(d < 0.6, "panel {i} is {d} pixels off");
            }
            assert!((got.light[0].0 * f64::from(lights[i].0) - 1.0).abs() < 0.06, "light {i}: {:?}", got.light);
        }
        let m = compose(&panels, &l, &o, &|_| ()).unwrap();
        let c = m.corners[0].unwrap()[0];
        // the first corner of the reference is the pixel (4, 4) of a panel at (20, 15)
        let (ox, oy) = ((24.0 - c.0).round() as i64, (19.0 - c.1).round() as i64);
        let (mw, mh) = (m.image.width(), m.image.height());
        let (mut sum, mut n, mut worst) = (0f64, 0usize, 0f32);
        let got = blur(m.image.data(), mw, mh, 1.0);
        let want = blur(&scene, sw, sh, 1.0);
        for y in 30..620usize {
            for x in 40..820usize {
                let (gx, gy) = (x as i64 - ox, y as i64 - oy);
                let d = (got[gy as usize * mw + gx as usize] / m.dimmed as f32 - want[y * sw + x]).abs();
                (sum, n, worst) = (sum + f64::from(d * d), n + 1, worst.max(d));
            }
        }
        let rms = (sum / n as f64).sqrt();
        assert!(rms < 0.012 && worst < 0.15, "rms {rms}, worst {worst}");
    }

    #[test]
    fn a_panel_turned_a_quarter_is_found_and_empty_corners_are_cropped() {
        let (sw, sh) = (900usize, 700usize);
        let scene = moon(sw, sh, 7);
        let truth = [placed(0.0, 1.0, 30.0, 150.0), placed(90.0, 1.0, 780.0, 140.0)];
        let panels: Vec<Image> =
            truth.iter().enumerate().map(|(i, m)| panel(&scene, sw, (450, 380), m, (1.0, 0.0), i as u32 + 1)).collect();
        let o = SurfaceOptions { reference: Some(0), crop: true, ..SurfaceOptions::default() };
        let l = align(&panels, &o, &|_| ()).unwrap();
        let turn = l.panels[1].as_ref().unwrap().model.angle();
        assert!((turn - 90.0).abs() < 0.1, "{turn}");
        let m = compose(&panels, &l, &o, &|_| ()).unwrap();
        assert!(m.image.width() > 600 && m.image.height() < 380, "{} x {}", m.image.width(), m.image.height());
    }

    #[test]
    fn panels_with_nothing_in_common_are_refused() {
        let flat = Image::from_planar(200, 200, 1, vec![0.3; 40000]).unwrap();
        let err = align(&[flat.clone(), flat], &SurfaceOptions::default(), &|_| ()).unwrap_err();
        assert!(err.to_string().contains("share enough details"), "{err}");
    }
}
