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
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Image, Result};

/// One frame of the mosaic with its plate solution; the rows start from the bottom, as the
/// solution counts them.
#[derive(Debug, Clone)]
pub struct MosaicInput {
    pub image: Image,
    pub wcs: Wcs,
}

/// What brings the channels of a frame to the level of the reference: a gain about the sky of the
/// frame and a background added, flat or tilted.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// `(gain, offset, slope along x, slope along y)` of every channel: the offset is the one of the
    /// sky, the slopes go from the centre of the frame to its edge.
    pub channels: Vec<[f64; 4]>,
    /// The number of overlaps with the other frames it was measured on.
    pub overlaps: usize,
}

/// The mosaic, its solution and how every frame was matched.
#[derive(Debug, Clone)]
pub struct MosaicOutput {
    pub image: Image,
    pub wcs: Wcs,
    pub matches: Vec<Match>,
}

/// The distance, in pixels of the mosaic, between two exact projections; the ones in between are
/// interpolated.
const NODE: usize = 16;

/// Where the pixels of a part of the mosaic fall on a frame.
struct Projection {
    /// The part, `[x0, x1)` and `[y0, y1)`.
    x: [usize; 2],
    y: [usize; 2],
    across: usize,
    nodes: Vec<[f64; 2]>,
}

impl Projection {
    fn new(plane: &Wcs, frame: &Wcs, x: [usize; 2], y: [usize; 2]) -> Self {
        let (across, down) = ((x[1] - x[0]).div_ceil(NODE) + 1, (y[1] - y[0]).div_ceil(NODE) + 1);
        let nodes = crate::parx::collect_range(across * down, |i| {
            let p = [(x[0] + i % across * NODE) as f64 + 1.0, (y[0] + i / across * NODE) as f64 + 1.0];
            plane.pixel_to_world(p).and_then(|sky| frame.world_to_pixel(sky[0], sky[1])).map_or([f64::NAN; 2], |q| [q[0] - 1.0, q[1] - 1.0])
        });
        Projection { x, y, across, nodes }
    }

    /// The position on the frame, counted from 0, of pixel `(x, y)` of the mosaic.
    fn at(&self, x: usize, y: usize) -> [f64; 2] {
        let (dx, dy) = (x - self.x[0], y - self.y[0]);
        let (i, fx) = (dx / NODE, (dx % NODE) as f64 / NODE as f64);
        let (j, fy) = (dy / NODE, (dy % NODE) as f64 / NODE as f64);
        let n = |i: usize, j: usize| self.nodes[j * self.across + i];
        let (a, b, c, d) = (n(i, j), n(i + 1, j), n(i, j + 1), n(i + 1, j + 1));
        [0, 1].map(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
    }
}

/// The frame on the mosaic: what every pass reads of it.
struct Panel<'a> {
    image: &'a Image,
    at: Projection,
    /// The distance of every pixel from the empty border of the frame, when it has one.
    inside: Option<Vec<f32>>,
}

impl Panel<'_> {
    /// The samples of the frame on pixel `(x, y)` of the mosaic, in `out`, and how far from its
    /// border they are; `None` where the frame has no data.
    fn read(&self, x: usize, y: usize, out: &mut [f32]) -> Option<f32> {
        if !(self.at.x[0]..self.at.x[1]).contains(&x) || !(self.at.y[0]..self.at.y[1]).contains(&y) {
            return None;
        }
        let (w, h) = (self.image.width(), self.image.height());
        let [px, py] = self.at.at(x, y);
        // the interpolated position of a pixel on the edge may fall a hair outside
        let (right, top) = ((w - 1) as f64, (h - 1) as f64);
        if !(px > -0.01 && py > -0.01 && px < right + 0.01 && py < top + 0.01) {
            return None;
        }
        let (px, py) = (px.clamp(0.0, right), py.clamp(0.0, top));
        let (x0, y0) = (px as usize, py as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (ax, ay) = ((px - x0 as f64) as f32, (py - y0 as f64) as f32);
        let corners = [y0 * w + x0, y0 * w + x1, y1 * w + x0, y1 * w + x1];
        let mut distance = px.min(right - px).min(py).min(top - py) as f32;
        if let Some(inside) = &self.inside {
            let nearest = corners.iter().map(|&i| inside[i]).fold(f32::INFINITY, f32::min);
            if nearest <= 0.0 {
                return None;
            }
            distance = distance.min(nearest);
        }
        let plane = w * h;
        for (c, v) in out.iter_mut().enumerate() {
            // a frame with fewer channels repeats its last one
            let of = &self.image.data()[c.min(self.image.channels() - 1) * plane..][..plane];
            let [a, b, c, d] = corners.map(|i| of[i]);
            *v = (a * (1.0 - ax) + b * ax) * (1.0 - ay) + (c * (1.0 - ax) + d * ax) * ay;
            if !v.is_finite() {
                return None;
            }
        }
        Some(distance)
    }
}

/// The distance of every pixel from the empty border of a frame, the zeros that registration,
/// rotation or a mosaic leave around the data; `None` for a frame that is full. A dark pixel
/// inside is data.
fn empty_border(image: &Image) -> Option<Vec<f32>> {
    let (w, h) = (image.width(), image.height());
    let plane = w * h;
    let empty = |i: usize| image.data().iter().skip(i).step_by(plane).all(|v| *v == 0.0 || !v.is_finite());
    let edge = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1]));
    let mut heap: Vec<usize> = edge.filter(|&i| empty(i)).collect();
    if heap.is_empty() {
        return None;
    }
    let mut far = vec![f32::INFINITY; plane];
    heap.iter().for_each(|&i| far[i] = 0.0);
    while let Some(i) = heap.pop() {
        let (x, y) = (i % w, i / w);
        let around = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
        for n in around.into_iter().flatten() {
            if far[n] != 0.0 && empty(n) {
                far[n] = 0.0;
                heap.push(n);
            }
        }
    }
    // the distance in two passes, along the rows, the columns and the diagonals
    let diagonal = std::f32::consts::SQRT_2;
    for i in 0..plane {
        let (x, y) = (i % w, i / w);
        let mut v = far[i];
        if x > 0 {
            v = v.min(far[i - 1] + 1.0);
        }
        if y > 0 {
            v = v.min(far[i - w] + 1.0);
            if x > 0 {
                v = v.min(far[i - w - 1] + diagonal);
            }
            if x + 1 < w {
                v = v.min(far[i - w + 1] + diagonal);
            }
        }
        far[i] = v;
    }
    for i in (0..plane).rev() {
        let (x, y) = (i % w, i / w);
        let mut v = far[i];
        if x + 1 < w {
            v = v.min(far[i + 1] + 1.0);
        }
        if y + 1 < h {
            v = v.min(far[i + w] + 1.0);
            if x > 0 {
                v = v.min(far[i + w - 1] + diagonal);
            }
            if x + 1 < w {
                v = v.min(far[i + w + 1] + diagonal);
            }
        }
        far[i] = v;
    }
    Some(far)
}

/// Full weight from `feather` pixels inside the edge, a Hermite smooth step down towards the edge.
/// It never gets to nothing: where no other frame is, the edge of a frame is still data.
fn feather_weight(distance: f32, feather: usize) -> f32 {
    if feather == 0 || distance >= feather as f32 {
        return 1.0;
    }
    let t = (distance / feather as f32).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t)).max(1e-6)
}

/// The level of the sky of a frame, channel by channel: the median of its darkest tiles.
fn sky_level(image: &Image, inside: Option<&[f32]>) -> Vec<f64> {
    let (w, h) = (image.width(), image.height());
    const TILES: usize = 16;
    let step = (w.min(h) / (TILES * 32)).max(1);
    crate::parx::task_range(image.channels(), |c| {
        let plane = &image.data()[c * w * h..][..w * h];
        let mut tiles: Vec<f32> = (0..TILES * TILES)
            .filter_map(|t| {
                let (tx, ty) = (t % TILES, t / TILES);
                let rows = (ty * h / TILES..(ty + 1) * h / TILES).step_by(step);
                let mut v: Vec<f32> = rows
                    .flat_map(|y| (tx * w / TILES..(tx + 1) * w / TILES).step_by(step).map(move |x| y * w + x))
                    .filter(|&i| inside.is_none_or(|d| d[i] > 0.0))
                    .map(|i| plane[i])
                    .filter(|v| v.is_finite())
                    .collect();
                v.sort_by(f32::total_cmp);
                v.get(v.len() / 2).copied()
            })
            .collect();
        tiles.sort_by(f32::total_cmp);
        tiles.get(tiles.len() * 15 / 200).copied().map_or(0.0, f64::from)
    })
}

/// Two frames where they overlap, as the means of square blocks.
struct Overlap {
    frames: [usize; 2],
    /// The means of each frame, one list per channel, about the level of its own sky.
    means: [Vec<Vec<f64>>; 2],
    /// The position of the blocks on each frame, from -1 to 1.
    place: [Vec<[f64; 2]>; 2],
}

const BLOCK: usize = 16;
const MAX_BLOCKS: f64 = 20000.0;

fn overlap(panels: &[Panel], i: usize, j: usize, sky: &[Vec<f64>], full: &[Vec<f32>]) -> Option<Overlap> {
    let (a, b) = (&panels[i], &panels[j]);
    let cut = |p: [usize; 2], q: [usize; 2]| [p[0].max(q[0]), p[1].min(q[1])];
    let (x, y) = (cut(a.at.x, b.at.x), cut(a.at.y, b.at.y));
    if x[1] < x[0] + 2 * BLOCK || y[1] < y[0] + 2 * BLOCK {
        return None;
    }
    let channels = sky[i].len();
    // how much they share, on one pixel out of a few
    let step = ((x[1] - x[0]).min(y[1] - y[0]) / 200).max(1);
    let shared: usize = crate::parx::task_range((y[1] - y[0]).div_ceil(step), |r| {
        let (mut p, mut q) = (vec![0.0; channels], vec![0.0; channels]);
        let y = y[0] + r * step;
        (x[0]..x[1]).step_by(step).filter(|&x| a.read(x, y, &mut p).is_some() && b.read(x, y, &mut q).is_some()).count()
    })
    .into_iter()
    .sum();
    let pixels = (shared * step * step) as f64;
    if pixels < (8 * BLOCK * BLOCK) as f64 {
        return None;
    }
    let side = BLOCK.max((pixels / MAX_BLOCKS).sqrt().ceil() as usize);
    let (across, down) = ((x[1] - x[0]) / side, (y[1] - y[0]) / side);
    struct Block {
        means: [Vec<f64>; 2],
        centre: [f64; 2],
    }
    let blocks: Vec<Block> = crate::parx::task_range(down, |by| {
        let (mut p, mut q) = (vec![0.0f32; channels], vec![0.0f32; channels]);
        let mut row = Vec::new();
        for bx in 0..across {
            let (x0, y0) = (x[0] + bx * side, y[0] + by * side);
            let mut sums = [vec![0.0f64; channels], vec![0.0f64; channels]];
            let (mut count, mut missing, mut burnt) = (0usize, 0usize, false);
            'block: for y in y0..y0 + side {
                for x in x0..x0 + side {
                    if a.read(x, y, &mut p).is_none() || b.read(x, y, &mut q).is_none() {
                        missing += 1;
                        if missing * 10 > side * side {
                            break 'block;
                        }
                        continue;
                    }
                    count += 1;
                    for c in 0..channels {
                        // a star cut at the top in a frame is no measure of its gain
                        burnt |= p[c] >= full[i][c] || q[c] >= full[j][c];
                        sums[0][c] += f64::from(p[c]);
                        sums[1][c] += f64::from(q[c]);
                    }
                    if burnt {
                        break 'block;
                    }
                }
            }
            if !burnt && missing * 10 <= side * side {
                let half = side as f64 / 2.0;
                row.push(Block {
                    means: sums.map(|s| s.iter().map(|v| v / count as f64).collect()),
                    centre: [x0 as f64 + half, y0 as f64 + half],
                });
            }
        }
        row
    })
    .into_iter()
    .flatten()
    .collect();
    if blocks.len() < 32 {
        return None;
    }
    let means = [(0, i), (1, j)].map(|(k, f)| (0..channels).map(|c| blocks.iter().map(|b| b.means[k][c] - sky[f][c]).collect()).collect());
    let place = [a, b].map(|p| {
        let half = |r: [usize; 2]| ((r[0] + r[1]) as f64 / 2.0, ((r[1] - r[0]) as f64 / 2.0).max(1.0));
        let ((cx, hx), (cy, hy)) = (half(p.at.x), half(p.at.y));
        blocks.iter().map(|b| [(b.centre[0] - cx) / hx, (b.centre[1] - cy) / hy]).collect()
    });
    Some(Overlap { frames: [i, j], means, place })
}

fn median(mut v: Vec<f64>) -> f64 {
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

fn spread(v: &[f64]) -> f64 {
    let mid = median(v.to_vec());
    1.4826 * median(v.iter().map(|x| (x - mid).abs()).collect())
}

/// The solution of `a x = b` by elimination with the largest pivot; `None` for a singular matrix.
fn linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for k in 0..n {
        let pivot = (k..n).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        if a[pivot][k].abs() < 1e-300 || !a[pivot][k].is_finite() {
            return None;
        }
        a.swap(k, pivot);
        b.swap(k, pivot);
        let (top, below) = a.split_at_mut(k + 1);
        let lead = &top[k];
        for (row, i) in below.iter_mut().zip(k + 1..) {
            let f = row[k] / lead[k];
            if f != 0.0 {
                row[k..].iter_mut().zip(&lead[k..]).for_each(|(v, l)| *v -= f * l);
                b[i] -= f * b[k];
            }
        }
    }
    for k in (0..n).rev() {
        let sum: f64 = (k + 1..n).map(|j| a[k][j] * b[j]).sum();
        b[k] = (b[k] - sum) / a[k][k];
    }
    b.iter().all(|v| v.is_finite()).then_some(b)
}

const NOTHING: [f64; 4] = [1.0, 0.0, 0.0, 0.0];
/// The gain is held towards one with the weight of this many blocks, the slopes towards zero.
const GAIN_PRIOR: f64 = 20.0;
const SLOPE_PRIOR: f64 = 3.0;
/// A block scatters by this share of its own signal besides the noise of the sky.
const OWN_SCATTER: f64 = 0.02 * 0.02;
/// An overlap says something of a gain only when it fixes it this well.
const GAIN_ERROR: f64 = 0.02;

/// Channel `c` of every frame brought to the one of frame `reference`, all the overlaps solved
/// together: a gain about the sky and an added plane per frame. An overlap with only sky in it
/// gives no gain, a slope is fitted only where the overlaps are on both sides of the frame, and a
/// gain out of a half to two is not believed.
fn solve(overlaps: &[Overlap], c: usize, n: usize, reference: usize) -> Vec<[f64; 4]> {
    struct Row<'a> {
        of: &'a Overlap,
        keep: Vec<bool>,
        /// The mean square signal of each block.
        power: Vec<f64>,
        sigma: f64,
        informative: bool,
    }
    let column = |k: usize| if k < reference { 4 * k } else { 4 * (k - 1) };
    let size = 4 * (n - 1);
    // the noise of the sky, on the fainter half of the blocks
    let noise = |d: &[f64], power: &[f64], keep: &[bool]| {
        let middle = median(power.iter().zip(keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect());
        let faint: Vec<f64> = (0..d.len()).filter(|&i| keep[i] && power[i] <= middle).map(|i| d[i]).collect();
        let all = || (0..d.len()).filter(|&i| keep[i]).map(|i| d[i]).collect::<Vec<_>>();
        spread(&if faint.len() >= 16 { faint } else { all() }).max(1e-12)
    };
    let mut rows: Vec<Row> = overlaps
        .iter()
        .map(|of| {
            let (a, b) = (&of.means[0][c], &of.means[1][c]);
            let power: Vec<f64> = a.iter().zip(b).map(|(a, b)| (a * a + b * b) / 2.0).collect();
            let d: Vec<f64> = a.iter().zip(b).map(|(a, b)| a - b).collect();
            let keep = vec![true; d.len()];
            let sigma = noise(&d, &power, &keep);
            let known: f64 = a.iter().zip(&power).map(|(a, p)| a * a / (sigma * sigma + OWN_SCATTER * p)).sum();
            Row { of, keep, power, sigma, informative: known > 0.0 && 1.0 / known.sqrt() < GAIN_ERROR }
        })
        .collect();
    let both_sides = |k: usize, axis: usize| {
        let at = |side: fn(f64) -> bool| -> usize {
            overlaps
                .iter()
                .flat_map(|o| (0..2).filter(|&s| o.frames[s] == k).map(move |s| &o.place[s]))
                .map(|p| p.iter().filter(|q| side(q[axis])).count())
                .sum()
        };
        at(|v| v < -0.33).min(at(|v| v > 0.33)) >= 32
    };
    let tilts: Vec<[bool; 2]> = (0..n).map(|k| [both_sides(k, 0), both_sides(k, 1)]).collect();
    let mut held = vec![false; n];
    let mut found = vec![NOTHING; n];
    for _ in 0..4 {
        for _ in 0..4 {
            let mut a = vec![vec![0.0f64; size]; size];
            let mut b = vec![0.0f64; size];
            // the weight, the weighted power and the number of the blocks of every frame
            let mut info = vec![[0.0f64; 3]; n];
            for row in &rows {
                let kept = row.keep.iter().filter(|k| **k).count();
                if kept < 16 {
                    continue;
                }
                let share = (2000.0 / kept as f64).min(1.0);
                for i in (0..row.keep.len()).filter(|&i| row.keep[i]) {
                    let w = share / (row.sigma * row.sigma + OWN_SCATTER * row.power[i]);
                    let (mut terms, mut used, mut y) = ([(0usize, 0.0f64); 8], 0, 0.0);
                    for (s, sign) in [(0, 1.0), (1, -1.0)] {
                        let (k, x) = (row.of.frames[s], row.of.means[s][c][i]);
                        if k == reference {
                            y -= sign * x;
                            continue;
                        }
                        let at = column(k);
                        if row.informative && !held[k] {
                            terms[used] = (at, sign * x);
                            used += 1;
                        } else {
                            y -= sign * x;
                        }
                        let [u, v] = row.of.place[s][i];
                        for (t, f) in [1.0, u, v].into_iter().enumerate() {
                            terms[used] = (at + 1 + t, sign * f);
                            used += 1;
                        }
                        info[k][0] += w;
                        info[k][1] += w * x * x;
                        info[k][2] += 1.0;
                    }
                    for &(p, f) in &terms[..used] {
                        b[p] += w * f * y;
                        for &(q, g) in &terms[..used] {
                            a[p][q] += w * f * g;
                        }
                    }
                }
            }
            for k in (0..n).filter(|&k| k != reference) {
                let (at, [weight, power, blocks]) = (column(k), info[k]);
                if blocks == 0.0 {
                    // nothing links this frame to the others
                    (0..4).for_each(|t| a[at + t][at + t] += 1.0);
                    b[at] += 1.0;
                    continue;
                }
                let mean = weight / blocks;
                let mut hold = (GAIN_PRIOR * power / blocks).max(1e-6 * mean);
                if held[k] {
                    hold = 1e9 * (hold + mean);
                }
                a[at][at] += hold;
                b[at] += hold;
                a[at + 1][at + 1] += 1e-3 * mean;
                for axis in 0..2 {
                    a[at + 2 + axis][at + 2 + axis] += if tilts[k][axis] { SLOPE_PRIOR } else { 1e9 } * mean;
                }
            }
            let Some(x) = linear(a, b) else { return vec![NOTHING; n] };
            for k in (0..n).filter(|&k| k != reference) {
                found[k] = [0, 1, 2, 3].map(|t| x[column(k) + t]);
            }
            for row in &mut rows {
                let value = |s: usize, i: usize| {
                    let (k, x) = (row.of.frames[s], row.of.means[s][c][i]);
                    let [g, o, su, sv] = found[k];
                    let g = if row.informative && !held[k] { g } else { 1.0 };
                    let [u, v] = row.of.place[s][i];
                    g * x + o + su * u + sv * v
                };
                let mut d: Vec<f64> = (0..row.keep.len()).map(|i| value(0, i) - value(1, i)).collect();
                if row.keep.iter().filter(|k| **k).count() < 16 {
                    continue;
                }
                let middle = median((0..d.len()).filter(|&i| row.keep[i]).map(|i| d[i]).collect());
                d.iter_mut().for_each(|v| *v -= middle);
                let sigma = noise(&d, &row.power, &row.keep);
                let next: Vec<bool> =
                    d.iter().zip(&row.power).map(|(d, p)| d.abs() < 3.0 * (sigma * sigma + OWN_SCATTER * p).sqrt()).collect();
                row.sigma = sigma;
                if next.iter().filter(|k| **k).count() >= 16 {
                    row.keep = next;
                }
            }
        }
        let wrong: Vec<usize> = (0..n).filter(|&k| !held[k] && !(0.5..=2.0).contains(&found[k][0])).collect();
        if wrong.is_empty() {
            break;
        }
        wrong.into_iter().for_each(|k| held[k] = true);
    }
    for (f, held) in found.iter_mut().zip(held) {
        if held {
            f[0] = 1.0;
        }
    }
    found
}

/// The frames on the tangent plane of frame `reference`, at its scale, large enough for all of
/// them: every frame is brought to the level of the reference on the overlaps, and where frames
/// meet they fade into each other over `feather` pixels from their edges. The plane is without the
/// distortion of the reference, which means nothing outside of that frame.
pub fn build_mosaic(inputs: &[MosaicInput], reference: usize, feather: usize) -> Result<MosaicOutput> {
    let wrong = |text: String| Error::param("mosaic", text);
    if inputs.len() < 2 {
        return Err(wrong("Insufficient valid images or missing anchor.".into()));
    }
    let anchor = inputs.get(reference).ok_or_else(|| wrong("Insufficient valid images or missing anchor.".into()))?;
    let mut plane = Wcs { sip_a: Vec::new(), sip_b: Vec::new(), sip_ap: Vec::new(), sip_bp: Vec::new(), ..anchor.wcs.clone() };
    // the rectangle of every frame on the plane, from points along its edges
    let boxes: Vec<[f64; 4]> = inputs
        .iter()
        .map(|input| {
            let (w, h) = ((input.image.width() - 1) as f64, (input.image.height() - 1) as f64);
            let mut b = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
            for i in 0..=16 {
                let t = f64::from(i) / 16.0;
                for p in [[t * w, 0.0], [t * w, h], [0.0, t * h], [w, t * h]] {
                    let on_plane = input
                        .wcs
                        .pixel_to_world([p[0] + 1.0, p[1] + 1.0])
                        .and_then(|sky| plane.world_to_pixel(sky[0], sky[1]))
                        .ok_or_else(|| wrong("a frame is too far from the reference to be on the same plane".into()))?;
                    let [x, y] = on_plane.map(|v| v - 1.0);
                    b = [b[0].min(x), b[1].max(x), b[2].min(y), b[3].max(y)];
                }
            }
            Ok(b)
        })
        .collect::<Result<_>>()?;
    let bound = |k: usize, of: fn(f64, f64) -> f64| boxes.iter().map(|b| b[k]).fold(boxes[0][k], of);
    let (left, bottom) = ((bound(0, f64::min) + 1e-3).floor(), (bound(2, f64::min) + 1e-3).floor());
    let (w, h) = ((bound(1, f64::max) - 1e-3).ceil() - left + 1.0, (bound(3, f64::max) - 1e-3).ceil() - bottom + 1.0);
    if !(w > 0.0 && h > 0.0 && w <= 30000.0 && h <= 30000.0) {
        return Err(wrong(format!("Resulting mosaic dimensions ({w}x{h}) are invalid or excessively large. Check WCS data.")));
    }
    let (w, h) = (w as usize, h as usize);
    plane.crpix[0] -= left;
    plane.crpix[1] -= bottom;
    let channels = inputs.iter().map(|i| i.image.channels()).max().unwrap_or(1);
    let need = (4 * w * h * channels) as u64;
    if let Some(free) = astrot_core::host::available_memory_bytes()
        && need > free / 10 * 9
    {
        let gb = |b: u64| b as f64 / 1e9;
        return Err(wrong(format!(
            "a mosaic of {w} x {h} pixels needs {:.1} GB of memory and {:.1} GB are free: close other images or reduce the panels",
            gb(need),
            gb(free)
        )));
    }
    let borders = crate::parx::tasks(inputs, |input| empty_border(&input.image));
    let panels: Vec<Panel> = inputs
        .iter()
        .zip(&boxes)
        .zip(borders)
        .map(|((input, b), inside)| {
            let part = |from: f64, to: f64, start: f64, size: usize| {
                let first = (from - start).floor().max(0.0) as usize;
                [first.min(size - 1), ((to - start).ceil() as usize + 1).min(size)]
            };
            let at = Projection::new(&plane, &input.wcs, part(b[0], b[1], left, w), part(b[2], b[3], bottom, h));
            Panel { image: &input.image, at, inside }
        })
        .collect();

    // the levels of the frames, from what they share
    let sky: Vec<Vec<f64>> = panels
        .iter()
        .map(|p| {
            let level = sky_level(p.image, p.inside.as_deref());
            (0..channels).map(|c| level[c.min(level.len() - 1)]).collect()
        })
        .collect();
    // a sample this high is a star cut at the top, as far as a gain goes
    let full: Vec<Vec<f32>> = inputs
        .iter()
        .zip(&sky)
        .map(|(input, sky)| {
            let (size, last) = (input.image.pixel_count(), input.image.channels() - 1);
            let top = |c: usize| crate::parx::extremes(&input.image.data()[c.min(last) * size..][..size]).1;
            sky.iter().enumerate().map(|(c, sky)| (sky + 0.95 * (f64::from(top(c)) - sky)) as f32).collect()
        })
        .collect();
    let mut overlaps = Vec::new();
    for i in 0..panels.len() {
        for j in i + 1..panels.len() {
            overlaps.extend(overlap(&panels, i, j, &sky, &full));
        }
    }
    let solved = crate::parx::task_range(channels, |c| solve(&overlaps, c, panels.len(), reference));
    let matches: Vec<Match> = (0..panels.len())
        .map(|k| Match {
            overlaps: overlaps.iter().filter(|o| o.frames.contains(&k)).count(),
            channels: solved.iter().map(|s| s[k]).collect(),
        })
        // without an overlap nothing tells the level of a frame from the one of the reference
        .enumerate()
        .map(|(k, mut m)| {
            for (c, v) in m.channels.iter_mut().enumerate() {
                v[1] = if m.overlaps == 0 { 0.0 } else { v[1] + sky[reference][c] - sky[k][c] };
            }
            m
        })
        .collect();

    let size = w * h;
    let mut data = vec![0.0f32; size * channels];
    let mut rows: Vec<Vec<&mut [f32]>> = (0..h).map(|_| Vec::with_capacity(channels)).collect();
    for plane in data.chunks_exact_mut(size) {
        rows.iter_mut().zip(plane.chunks_exact_mut(w)).for_each(|(row, part)| row.push(part));
    }
    crate::parx::chunks_mut_enum(&mut rows, 1, |y, row| {
        let row = &mut row[0];
        let (mut weights, mut v) = (vec![0.0f32; w], vec![0.0f32; channels]);
        for ((panel, matched), sky) in panels.iter().zip(&matches).zip(&sky) {
            let ([x0, x1], [y0, y1]) = (panel.at.x, panel.at.y);
            if !(y0..y1).contains(&y) {
                continue;
            }
            let along = |p: usize, a: usize, b: usize| (p as f64 + 0.5 - (a + b) as f64 / 2.0) / ((b - a) as f64 / 2.0).max(1.0);
            let up = along(y, y0, y1);
            for x in x0..x1 {
                let Some(distance) = panel.read(x, y, &mut v) else { continue };
                let weight = feather_weight(distance, feather);
                let across = along(x, x0, x1);
                for (c, line) in row.iter_mut().enumerate() {
                    let [g, o, su, sv] = matched.channels[c];
                    let level = (f64::from(v[c]) - sky[c]) * g + sky[c] + o + su * across + sv * up;
                    line[x] += level as f32 * weight;
                }
                weights[x] += weight;
            }
        }
        for line in row.iter_mut() {
            line.iter_mut().zip(&weights).filter(|(_, w)| **w > 0.0).for_each(|(v, w)| *v = (*v / w).clamp(0.0, 1.0));
        }
    });
    drop(rows);
    Ok(MosaicOutput { image: Image::from_planar(w, h, channels, data)?, wcs: plane, matches })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use astrot_core::wcs::SipTerm;

    const SCALE: f64 = 1.0 / 3600.0;

    /// The solution of a frame whose centre is `dx` pixels to the right of the tangent point.
    fn wcs(w: usize, h: usize, dx: f64) -> Wcs {
        Wcs {
            crval: [10.0, 20.0],
            crpix: [(w as f64 + 1.0) / 2.0 - dx, (h as f64 + 1.0) / 2.0],
            cd: [-SCALE, 0.0, 0.0, SCALE],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        }
    }

    /// A frame of the sky `of(x, y)`, its first column `dx` to the right.
    fn frame(w: usize, h: usize, dx: usize, channels: usize, of: impl Fn(usize, usize, usize) -> f32) -> MosaicInput {
        let data = (0..w * h * channels).map(|i| of(i / (w * h), i % w + dx, i / w % h)).collect();
        MosaicInput { image: Image::from_planar(w, h, channels, data).unwrap(), wcs: wcs(w, h, dx as f64) }
    }

    /// Uneven light with a few bright spots on a sky at 0.1.
    fn sky(c: usize, x: usize, y: usize) -> f32 {
        let (x, y) = (x as f32, y as f32);
        let spot = |cx: f32, cy: f32, s: f32| (-((x - cx).powi(2) + (y - cy).powi(2)) / (2.0 * s * s)).exp();
        0.1 + 0.01 * c as f32 + 0.2 * spot(600.0, 270.0, 75.0) + 0.15 * spot(510.0, 120.0, 27.0) + 0.1 * spot(990.0, 180.0, 60.0)
    }

    #[test]
    fn the_frames_are_brought_to_the_level_of_the_reference() {
        let (w, h) = (768, 480);
        let a = frame(w, h, 0, 3, sky);
        let b = frame(w, h, 384, 3, |c, x, y| 0.8 * sky(c, x, y) + 0.05);
        for (inputs, reference) in [([a.clone(), b.clone()], 0), ([b, a], 1)] {
            let out = build_mosaic(&inputs, reference, 20).unwrap();
            assert_eq!((out.image.width(), out.image.height(), out.image.channels()), (1152, 480, 3));
            let worst = (0..3 * 1152 * 480)
                .map(|i| (out.image.data()[i] - sky(i / (1152 * 480), i % 1152, i / 1152 % 480)).abs())
                .fold(0.0, f32::max);
            assert!(worst < 4e-3, "{worst} with the reference {reference}: {:?}", out.matches);
            let gain = out.matches[1 - reference].channels[0][0];
            assert!((gain - 1.25).abs() < 0.02, "{gain}");
            assert_eq!(out.matches[reference].channels[0], NOTHING);
        }
    }

    #[test]
    fn a_shared_sky_without_signal_gives_no_gain() {
        let (w, h) = (256, 128);
        // noise alone, different on the two frames
        let noise = |seed: usize, i: usize| ((i * 7919 + seed * 104_729) % 1013) as f32 / 1013.0 * 1e-3;
        let a = frame(w, h, 0, 1, |_, x, y| if (x, y) == (20, 20) { 0.9 } else { 0.1 + noise(1, x * 3 + y * 517) });
        let b = frame(w, h, 128, 1, |_, x, y| if (x, y) == (370, 20) { 0.9 } else { 0.14 + noise(2, x * 11 + y * 733) });
        let out = build_mosaic(&[a, b], 0, 20).unwrap();
        let [gain, offset, ..] = out.matches[1].channels[0];
        assert!(gain == 1.0 || (gain - 1.0).abs() < 0.05, "{gain}");
        assert!((offset + 0.04).abs() < 5e-4, "{offset}");
        assert!((out.image.data()[60 * 384 + 350] - 0.1005).abs() < 1.5e-3);
    }

    #[test]
    fn the_mosaic_is_not_mirrored_and_its_solution_is_the_one_of_the_sky() {
        // the second frame is turned by half a turn, as after a meridian flip
        let (w, h) = (768, 480);
        let a = frame(w, h, 0, 1, sky);
        let mut b = frame(w, h, 384, 1, sky);
        let turned: Vec<f32> = b.image.data().iter().rev().copied().collect();
        b.image = Image::from_planar(w, h, 1, turned).unwrap();
        b.wcs.cd = b.wcs.cd.map(|v| -v);
        b.wcs.crpix = [w as f64 + 1.0 - b.wcs.crpix[0], h as f64 + 1.0 - b.wcs.crpix[1]];
        let out = build_mosaic(&[a.clone(), b], 0, 20).unwrap();
        assert_eq!((out.image.width(), out.image.height()), (1152, 480));
        assert!(out.wcs.cd[0] * out.wcs.cd[3] < 0.0, "{:?}", out.wcs.cd);
        for (x, y) in [(600usize, 270usize), (990, 180), (20, 450)] {
            assert!((out.image.data()[y * 1152 + x] - sky(0, x, y)).abs() < 2e-3, "{x} {y}");
            let p = out.wcs.pixel_to_world([x as f64 + 1.0, y as f64 + 1.0]).unwrap();
            let q = a.wcs.pixel_to_world([x as f64 + 1.0, y as f64 + 1.0]).unwrap();
            assert!((p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9);
        }
    }

    #[test]
    fn the_distortion_of_the_reference_stays_in_its_frame() {
        let (w, h) = (768, 480);
        let mut a = frame(w, h, 0, 1, sky);
        a.wcs.sip_a = vec![SipTerm { i: 2, j: 0, c: 1e-6 }];
        let out = build_mosaic(&[a, frame(w, h, 384, 1, sky)], 0, 20).unwrap();
        assert!(!out.wcs.has_distortion());
        // the frame without distortion is where it was
        assert!((out.image.data()[180 * out.image.width() + 990] - sky(0, 990, 180)).abs() < 4e-3);
    }

    #[test]
    fn the_empty_border_of_a_frame_is_no_data() {
        let (w, h) = (768, 480);
        let a = frame(w, h, 0, 1, |c, x, y| if x >= 600 { 0.0 } else { sky(c, x, y) });
        let b = frame(w, h, 384, 1, |c, x, y| if y < 30 { 0.0 } else { sky(c, x, y) });
        let out = build_mosaic(&[a, b], 0, 30).unwrap();
        let at = |x: usize, y: usize| out.image.data()[y * 1152 + x];
        for (x, y) in [(450, 15), (598, 270), (602, 270), (900, 36), (1151, 479), (0, 0)] {
            assert!((at(x, y) - sky(0, x, y)).abs() < 2e-3, "{x} {y}: {} {}", at(x, y), sky(0, x, y));
        }
        assert_eq!(at(900, 12), 0.0);
    }

    #[test]
    fn a_mono_frame_goes_on_every_channel_and_one_frame_is_refused() {
        let (w, h) = (64, 64);
        let (rgb, mono) = (frame(w, h, 0, 3, |_, _, _| 0.2), frame(w, h, 32, 1, |_, _, _| 0.2));
        let out = build_mosaic(&[rgb.clone(), mono], 0, 8).unwrap();
        assert_eq!((out.image.width(), out.image.channels()), (96, 3));
        assert!(out.image.data().iter().all(|v| (v - 0.2).abs() < 1e-6));
        assert!(build_mosaic(std::slice::from_ref(&rgb), 0, 8).is_err());
        assert!(build_mosaic(&[rgb.clone(), rgb], 2, 8).is_err());
    }
}
