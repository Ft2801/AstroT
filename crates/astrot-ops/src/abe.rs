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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

fn median_box(data: &[f32], w: usize, h: usize, cx: i32, cy: i32, size: i32) -> f32 {
    let half = size / 2;
    let mut vals = Vec::with_capacity((size * size) as usize);
    for y in cy - half..=cy + half {
        for x in cx - half..=cx + half {
            if x >= 0 && (x as usize) < w && y >= 0 && (y as usize) < h {
                let v = data[(y as usize) * w + x as usize];
                if !v.is_nan() {
                    vals.push(v);
                }
            }
        }
    }
    if vals.is_empty() {
        return 0.0;
    }
    crate::parx::sort_stable(&mut vals[..], |a, b| a.total_cmp(b));
    vals[vals.len() / 2]
}

/// Twenty steps of steepest descent over the eight neighbours two pixels away, towards the
/// dimmest box around the starting point: `AbeMath::findDimmest`.
const DIMS: [(i32, i32); 8] = [(-2, -2), (0, -2), (2, -2), (-2, 0), (2, 0), (-2, 2), (0, 2), (2, 2)];

/// The descent stays inside `bounds` so that every sample keeps the cell it was generated in: a
/// sample that walked away would leave its cell uncovered, and a background that is only sampled
/// in one corner of the frame cannot follow a gradient. It never enters the cells of `bare`, where
/// the frame holds no data; `None` when nothing else is left.
#[allow(clippy::too_many_arguments)]
fn find_dimmest_in(
    data: &[f32],
    w: usize,
    h: usize,
    cx: i32,
    cy: i32,
    patch: i32,
    bounds: (i32, i32, i32, i32),
    bare: &[bool],
) -> Option<(f32, f32)> {
    let (min_x, min_y, max_x, max_y) = bounds;
    // A frame smaller than the patch leaves empty bounds: the start point is kept inside the frame.
    let (mut cur_x, mut cur_y) = (cx.max(min_x).min(max_x.max(min_x)), cy.max(min_y).min(max_y.max(min_y)));
    let is_bare = |x: i32, y: i32| bare.get(y as usize * w + x as usize).is_some_and(|b| *b);
    if is_bare(cur_x, cur_y) {
        let cells = (min_y..=max_y).flat_map(|y| (min_x..=max_x).map(move |x| (x, y)));
        let start = cells.filter(|&(x, y)| !is_bare(x, y)).min_by_key(|&(x, y)| (x - cx).pow(2) + (y - cy).pow(2))?;
        (cur_x, cur_y) = start;
    }
    let mut cur_val = median_box(data, w, h, cur_x, cur_y, patch);
    for _ in 0..20 {
        let (mut best_x, mut best_y, mut best_val, mut found) = (cur_x, cur_y, cur_val, false);
        for (dx, dy) in DIMS {
            let (nx, ny) = (cur_x + dx, cur_y + dy);
            let inside = nx >= min_x && nx <= max_x && ny >= min_y && ny <= max_y;
            if inside && nx >= 0 && (nx as usize) < w && ny >= 0 && (ny as usize) < h && !is_bare(nx, ny) {
                let v = median_box(data, w, h, nx, ny, patch);
                if v < best_val {
                    best_val = v;
                    best_x = nx;
                    best_y = ny;
                    found = true;
                }
            }
        }
        if !found {
            break;
        }
        (cur_x, cur_y, cur_val) = (best_x, best_y, best_val);
    }
    Some((cur_x as f32, cur_y as f32))
}

/// One sample per cell of a `sqrt(samples)` x `sqrt(samples)` grid, walked to the dimmest patch
/// of its cell: `AbeMath::generateSamples`. A sample that ends inside an exclusion
/// (`allowed` false at its pixel; empty allows everything) is dropped. The cells of `bare` hold no
/// data (empty: all do), and the grid is made finer so that as many samples fall on the rest.
#[allow(clippy::too_many_arguments)]
fn generate_samples(
    data: &[f32],
    w: usize,
    h: usize,
    samples: i32,
    patch: i32,
    degree: i32,
    allowed: &[bool],
    bare: &[bool],
) -> Vec<(f32, f32)> {
    let mut grid = (samples.max(1) as f64).sqrt() as i32;
    if !bare.is_empty() {
        let full = bare.iter().filter(|b| !**b).count().max(1) as f64 / bare.len() as f64;
        grid = ((f64::from(grid.max(degree + 1)) / full.sqrt()).ceil() as i32).min(40);
    }
    if grid < 1 {
        return Vec::new();
    }
    // A g x g tensor grid only determines a total-degree d surface while g > d: below that the
    // monomials are dependent on the sample positions and the least-squares system is singular.
    if grid <= degree {
        grid = degree + 1;
    }
    let (step_x, step_y) = (w as f32 / grid as f32, h as f32 / grid as f32);
    let found = crate::parx::task_range((grid * grid) as usize, |cell| {
        let (gx, gy) = (cell as i32 % grid, cell as i32 / grid);
        let (cx, cy) = ((step_x * (gx as f32 + 0.5)) as i32, (step_y * (gy as f32 + 0.5)) as i32);
        let cell = (
            (step_x * gx as f32) as i32,
            (step_y * gy as f32) as i32,
            ((step_x * (gx + 1) as f32) as i32 - 1).clamp(0, w as i32 - 1),
            ((step_y * (gy + 1) as f32) as i32 - 1).clamp(0, h as i32 - 1),
        );
        let p = find_dimmest_in(data, w, h, cx, cy, patch, cell, bare)?;
        let (px, py) = (p.0 as usize, p.1 as usize);
        (allowed.is_empty() || px >= w || py >= h || allowed[py * w + px]).then_some(p)
    });
    found.into_iter().flatten().collect()
}

/// `ABEDialog::generateModel` when no sample survives: a uniform grid of
/// `max(3, sqrt(samples))` cells per side, one point at the centre of each.
fn uniform_grid(w: usize, h: usize, samples: i32) -> Vec<(f32, f32)> {
    let n = ((samples.max(1) as f64).sqrt() as i32).max(3);
    let (step_x, step_y) = (w as f32 / n as f32, h as f32 / n as f32);
    let mut points = Vec::with_capacity((n * n) as usize);
    for gy in 0..n {
        for gx in 0..n {
            let (x, y) = (step_x * (gx as f32 + 0.5), step_y * (gy as f32 + 0.5));
            if x >= 0.0 && x < w as f32 && y >= 0.0 && y < h as f32 {
                points.push((x, y));
            }
        }
    }
    points
}

/// `AbeMath::rbfKernel`: the multiquadric `sqrt(r^2 + 1)`.
fn rbf_kernel(r2: f32) -> f32 {
    (r2 + 1.0).sqrt()
}

/// The centres of the radial model and the weights of each channel: `AbeMath::RbfModel`.
#[derive(Default)]
struct RbfModel {
    centres: Vec<(f32, f32)>,
    weights: Vec<Vec<f32>>,
}

/// Most centres the radial model solves for: the dense system grows with the cube of their
/// number, so a denser sample grid is thinned evenly to this many.
const MAX_RBF_CENTRES: usize = 1024;

/// `AbeMath::fitRbf`: the weights of the multiquadric through the samples, `smooth` added to the
/// diagonal. The channels share the samples, so the system is worked out once for all of them. A
/// singular system gives no model.
fn fit_rbf(points: &[(f32, f32)], values: &[Vec<f32>], smooth: f32) -> RbfModel {
    let step = points.len().div_ceil(MAX_RBF_CENTRES).max(1);
    let centres: Vec<(f32, f32)> = points.iter().step_by(step).copied().collect();
    let n = centres.len();
    if n == 0 {
        return RbfModel::default();
    }
    let mut a = vec![0.0_f64; n * n];
    crate::parx::chunks_mut_enum(&mut a[..], n, |i, row_out| {
        for (j, out) in row_out.iter_mut().enumerate() {
            let (dx, dy) = (centres[i].0 - centres[j].0, centres[i].1 - centres[j].1);
            let mut v = f64::from(rbf_kernel(dx * dx + dy * dy));
            if i == j {
                v += f64::from(smooth);
            }
            *out = v;
        }
    });
    let b: Vec<Vec<f64>> = values.iter().map(|v| crate::parx::collect_range(v.len().div_ceil(step), |i| f64::from(v[i * step]))).collect();
    let Some(weights) = solve_linear(n, &a, &b) else {
        return RbfModel::default();
    };
    RbfModel { centres, weights: weights.iter().map(|w| w.iter().map(|v| *v as f32).collect()).collect() }
}

/// The odd-even rule of `QPolygonF::containsPoint(p, Qt::OddEvenFill)`.
fn inside(poly: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut odd = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            odd = !odd;
        }
    }
    odd
}

/// The options of the Automatic Background Extraction of `ABEDialog`.
#[derive(Clone, Debug, PartialEq)]
pub struct AbeOptions {
    /// Degree of the polynomial, 0 for none.
    pub degree: i32,
    /// Samples of the grid (`sqrt` per side).
    pub samples: i32,
    /// Box factor of the image the model is fitted on.
    pub down: i32,
    /// Side of the median box of a sample.
    pub patch: i32,
    /// "Enable RBF": a multiquadric fitted to what the polynomial leaves.
    pub rbf: bool,
    /// "RBF Smooth": the regularisation of the radial model.
    pub smooth: f32,
    /// "Normalize Background": every channel raised to the floor of the dimmest one.
    pub normalize: bool,
    /// "Result = Background Model": the model replaces the image.
    pub show_background: bool,
}

impl Default for AbeOptions {
    /// The values `ABEDialog` opens on.
    fn default() -> Self {
        AbeOptions { degree: 2, samples: 100, down: 4, patch: 15, rbf: true, smooth: 1.0, normalize: true, show_background: false }
    }
}

/// The monomials `x^i y^j` for `i + j <= degree`: `AbeMath::getPolyTermValues`. The
/// exponent is an integer, so `pow` takes the arguments in double precision and the product is
/// rounded once, back to float.
fn poly_terms(x: f32, y: f32, degree: i32) -> Vec<f32> {
    let mut terms = Vec::with_capacity(((degree + 1) * (degree + 2) / 2) as usize);
    for i in 0..=degree {
        for j in 0..=degree - i {
            terms.push((f64::from(x).powf(f64::from(i)) * f64::from(y).powf(f64::from(j))) as f32);
        }
    }
    terms
}

/// Gaussian elimination with partial pivoting over the matrix augmented by every known term of `b`:
/// the reference `AbeMath::solveLinear`, one solution for each of them.
fn solve_linear(n: usize, a: &[f64], b: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let mut m: Vec<Vec<f64>> = (0..n).map(|i| a[i * n..(i + 1) * n].iter().copied().chain(b.iter().map(|b| b[i])).collect()).collect();
    for i in 0..n {
        let mut pivot = i;
        for j in i + 1..n {
            if m[j][i].abs() > m[pivot][i].abs() {
                pivot = j;
            }
        }
        m.swap(i, pivot);
        if m[i][i].abs() < 1e-9 {
            return None;
        }
        // The pivot row is read while the rows below it change, so it is taken aside first.
        let pivot_row = m[i].clone();
        for row in m.iter_mut().skip(i + 1) {
            let factor = row[i] / pivot_row[i];
            for (cell, p) in row[i..].iter_mut().zip(&pivot_row[i..]) {
                *cell -= factor * p;
            }
        }
    }
    let solution = |c: usize| {
        let mut x = vec![0.0_f64; n];
        for i in (0..n).rev() {
            let mut sum = 0.0_f64;
            for j in i + 1..n {
                sum += m[i][j] * x[j];
            }
            x[i] = (m[i][n + c] - sum) / m[i][i];
        }
        x
    };
    Some((0..b.len()).map(solution).collect())
}

/// The coefficients of the surface fitted by least squares over the samples: the reference
/// `AbeMath::fitPolynomial`. The coordinates are normalised over the whole grid, the same frame
/// [`Powers`] reads them in, and a singular system reports `None` so that the caller can
/// fit a lower degree instead of collapsing the background to a constant.
fn fit_polynomial(samples: &[(f32, f32, f32)], degree: i32, dw: usize, dh: usize) -> Option<Vec<f32>> {
    let terms = ((degree + 1) * (degree + 2) / 2) as usize;
    let n = samples.len();
    if n < terms {
        return None;
    }
    // The coordinates are normalised over the whole grid, which is the same mapping
    // the surface is later evaluated with: normalising by the extent of the samples alone
    // would fit the model in one frame of reference and evaluate it in another.
    let range_x = if dw > 1 { (dw - 1) as f32 } else { 1.0 };
    let range_y = if dh > 1 { (dh - 1) as f32 } else { 1.0 };

    let (mut ata, mut atb) = (vec![0.0_f64; terms * terms], vec![0.0_f64; terms]);
    for s in samples {
        let (nx, ny) = (s.0 / range_x, s.1 / range_y);
        let vars = poly_terms(nx, ny, degree);
        for i in 0..terms {
            for j in 0..terms {
                ata[i * terms + j] += f64::from(vars[i]) * f64::from(vars[j]);
            }
            atb[i] += f64::from(vars[i]) * f64::from(s.2);
        }
    }
    Some(solve_linear(terms, &ata, &[atb])?[0].iter().map(|v| *v as f32).collect())
}

/// The powers of a coordinate over an axis of `n` samples, from zero to a degree: every term of
/// [`poly_terms`] is the product of two of them.
struct Powers {
    n: usize,
    range: f32,
    of: Vec<f64>,
}

impl Powers {
    fn new(n: usize, degree: i32) -> Self {
        let range = if n > 1 { (n - 1) as f32 } else { 1.0 };
        let of = (0..=degree.max(0)).flat_map(|p| (0..n).map(move |i| f64::from(i as f32 / range).powf(f64::from(p)))).collect();
        Self { n, range, of }
    }

    fn at(&self, power: i32) -> &[f64] {
        &self.of[power as usize * self.n..][..self.n]
    }
}

/// The degree of a surface from its coefficients, which a singular system may have lowered.
fn degree_of(coeffs: &[f32]) -> i32 {
    (0..).find(|d| (d + 1) * (d + 2) / 2 >= coeffs.len() as i32).unwrap_or(0)
}

/// `AbeMath::evalPolynomial` on a row: the sum of the terms, in single precision.
fn eval_polynomial(xs: &Powers, ys: &Powers, y: usize, coeffs: &[f32], row: &mut [f32]) {
    let degree = degree_of(coeffs);
    row.fill(0.0);
    let terms = (0..=degree).flat_map(|i| (0..=degree - i).map(move |j| (i, j)));
    for ((i, j), k) in terms.zip(coeffs) {
        let y = ys.at(j)[y];
        row.iter_mut().zip(xs.at(i)).for_each(|(v, x)| *v += (x * y) as f32 * k);
    }
}

/// Automatic Background Extraction on interleaved data with the polynomial alone, the image
/// replaced by the corrected one. `false` when no sample can be placed.
#[allow(clippy::too_many_arguments)]
pub fn abe(
    data: &mut [f32],
    w: usize,
    h: usize,
    channels: usize,
    degree: i32,
    samples: i32,
    down: i32,
    patch: i32,
    normalize: bool,
) -> bool {
    let opts = AbeOptions { degree, samples, down, patch, rbf: false, smooth: 1.0, normalize, show_background: false };
    abe_with(data, w, h, channels, &opts, &[])
}

/// `ABEDialog::generateModel` on interleaved data. The image is boxed down by `down`, the
/// samples are chosen on the grey of the small image once for every channel, outside the
/// `exclude` polygons (full resolution pixels); each channel gets the polynomial, then the radial
/// model of what the polynomial leaves, upscaled bilinearly. The model is subtracted and the
/// result raised to the floor of the dimmest channel (`normalize`) or to its own floor, or it
/// replaces the image (`show_background`). `false` when no sample can be placed. The border an
/// alignment leaves without data gives no sample and stays as it is.
pub fn abe_with(data: &mut [f32], w: usize, h: usize, channels: usize, opts: &AbeOptions, exclude: &[Vec<(f32, f32)>]) -> bool {
    let AbeOptions { degree, samples, down, patch, rbf, smooth, normalize, show_background } = opts.clone();
    let ds = down.max(1);
    let (dw, dh) = ((w / ds as usize).max(1), (h / ds as usize).max(1));
    // The exclusion mask on the small grid, read at the full resolution corner of each cell.
    let allowed: Vec<bool> = if exclude.iter().any(|p| p.len() >= 3) {
        (0..dw * dh)
            .map(|i| {
                let (x, y) = (((i % dw) * ds as usize) as f32, ((i / dw) * ds as usize) as f32);
                !exclude.iter().any(|p| p.len() >= 3 && inside(p, x, y))
            })
            .collect()
    } else {
        Vec::new()
    };
    let empty = astrot_core::empty_border(w, h, |i| data[i * channels..(i + 1) * channels].iter().all(|v| *v == 0.0));
    let ds_u = ds as usize;
    // The small cells whose patch touches a pixel without data.
    let bare: Vec<bool> = empty.as_ref().map_or_else(Vec::new, |empty| {
        let reach = (patch.max(1) / 2) as usize + 1;
        let holed: Vec<bool> = crate::parx::collect_range(dw * dh, |i| {
            let (x, y) = (i % dw * ds_u, i / dw * ds_u);
            (y..h.min(y + ds_u)).any(|sy| empty[sy * w + x..sy * w + w.min(x + ds_u)].iter().any(|e| *e))
        });
        crate::parx::collect_range(dw * dh, |i| {
            let (x, y) = (i % dw, i / dw);
            (y.saturating_sub(reach)..dh.min(y + reach + 1))
                .any(|r| holed[r * dw + x.saturating_sub(reach)..r * dw + dw.min(x + reach + 1)].iter().any(|e| *e))
        })
    });
    let mut small = vec![0.0_f32; dw * dh * channels];
    crate::parx::chunks_exact_mut_enum(&mut small, dw * channels, |y, row| {
        for x in 0..dw {
            let (mut sum, mut count) = ([0.0_f32; 3], [0_i64; 3]);
            for sy in (y * ds_u)..h.min((y + 1) * ds_u) {
                for sx in (x * ds_u)..w.min((x + 1) * ds_u) {
                    for c in 0..channels.min(3) {
                        let v = data[(sy * w + sx) * channels + c];
                        if v.is_finite() {
                            sum[c] += v;
                            count[c] += 1;
                        }
                    }
                }
            }
            for c in 0..channels.min(3) {
                row[x * channels + c] = if count[c] > 0 { sum[c] / count[c] as f32 } else { 0.0 };
            }
        }
    });
    let mut grey = vec![0.0_f32; dw * dh];
    crate::parx::each_mut_enum(&mut grey[..dw * dh], |i, grey_at| {
        let mut s = 0.0_f32;
        for c in 0..channels {
            s += small[i * channels + c];
        }
        (*grey_at) = s / channels as f32;
    });
    let mut points = generate_samples(&grey, dw, dh, samples, patch, degree, &allowed, &bare);
    if points.is_empty() {
        points = uniform_grid(dw, dh, samples);
        points.retain(|p| !bare.get(p.1 as usize * dw + p.0 as usize).is_some_and(|b| *b));
    }
    if points.is_empty() {
        return false;
    }
    let values: Vec<Vec<f32>> = (0..channels)
        .map(|c| {
            let ch: Vec<f32> = crate::parx::collect_range(dw * dh, |i| small[i * channels + c]);
            crate::parx::tasks(&points[..], |p| median_box(&ch, dw, dh, p.0 as i32, p.1 as i32, patch))
        })
        .collect();
    drop(small);
    // A singular system is degraded one degree at a time rather than replaced by a constant:
    // a constant background subtracts to nothing and would silently leave the gradient in.
    let surfaces: Vec<Vec<f32>> = values
        .iter()
        .map(|v| {
            let samples: Vec<(f32, f32, f32)> = points.iter().zip(v).map(|(p, v)| (p.0, p.1, *v)).collect();
            (1..=degree.max(0)).rev().find_map(|d| fit_polynomial(&samples, d, dw, dh)).unwrap_or_default()
        })
        .collect();
    let (xs, ys) = (Powers::new(dw, degree), Powers::new(dh, degree));
    let model = if rbf {
        // The radial model fits what the polynomial leaves, so the large scale is fitted once.
        let left = |(v, coeffs): (&Vec<f32>, &Vec<f32>)| -> Vec<f32> {
            let surface = |p: &(f32, f32)| {
                let terms = poly_terms(p.0 / xs.range, p.1 / ys.range, degree_of(coeffs));
                terms.iter().zip(coeffs).fold(0.0_f32, |sum, (t, k)| sum + t * k)
            };
            points.iter().zip(v).map(|(p, v)| v - surface(p)).collect()
        };
        fit_rbf(&points, &values.iter().zip(&surfaces).map(left).collect::<Vec<_>>(), smooth)
    } else {
        RbfModel::default()
    };
    // The model of every channel on the small grid, one row of each after the other.
    let mut small_bg = vec![0.0_f32; dw * dh * channels];
    crate::parx::chunks_mut_enum(&mut small_bg[..], dw * channels, |y, rows| {
        for (row, coeffs) in rows.chunks_exact_mut(dw).zip(&surfaces) {
            eval_polynomial(&xs, &ys, y, coeffs, row);
        }
        if model.centres.is_empty() {
            return;
        }
        // `AbeMath::evalRbf`: the kernel of a centre is the same for all the channels.
        let mut kernel = vec![0.0_f32; dw];
        let mut sums = vec![-0.0_f32; rows.len()];
        for (j, centre) in model.centres.iter().enumerate() {
            let dy = y as f32 - centre.1;
            for (x, k) in kernel.iter_mut().enumerate() {
                let dx = x as f32 - centre.0;
                *k = rbf_kernel(dx * dx + dy * dy);
            }
            for (sum, w) in sums.chunks_exact_mut(dw).zip(&model.weights) {
                sum.iter_mut().zip(&kernel).for_each(|(s, k)| *s += w[j] * k);
            }
        }
        rows.iter_mut().zip(&sums).for_each(|(v, s)| *v += s);
    });
    // Where each column of the image falls on the small grid.
    let columns: Vec<(usize, usize, f32)> = (0..w)
        .map(|x| {
            let sx = x as f32 / ds as f32;
            let x0 = (sx as usize).min(dw - 1);
            (x0, (x0 + 1).min(dw - 1), sx - x0 as f32)
        })
        .collect();
    let mut total_bg = vec![0.0_f32; w * h * channels];
    let mins: Vec<Vec<f32>> = {
        use rayon::prelude::*;
        let row_of = |(y, row): (usize, &mut [f32])| {
            crate::parx::simd(|| {
                let sy = y as f32 / ds as f32;
                let y0 = (sy as usize).min(dh - 1);
                let y1 = (y0 + 1).min(dh - 1);
                let fy = sy - y0 as f32;
                let mut mins = vec![f32::MAX; channels];
                for (c, min) in mins.iter_mut().enumerate() {
                    let of = |y: usize| &small_bg[(y * channels + c) * dw..][..dw];
                    let (above, below) = (of(y0), of(y1));
                    for (x, (out, &(x0, x1, fx))) in row.iter_mut().skip(c).step_by(channels).zip(&columns).enumerate() {
                        let t = above[x0] * (1.0 - fx) + above[x1] * fx;
                        let b = below[x0] * (1.0 - fx) + below[x1] * fx;
                        let val = t * (1.0 - fy) + b * fy;
                        *out = val;
                        if val < *min && !empty.as_ref().is_some_and(|e| e[y * w + x]) {
                            *min = val;
                        }
                    }
                }
                mins
            })
        };
        total_bg.par_chunks_mut((w * channels).max(1)).enumerate().map(row_of).collect()
    };
    let bg_mins: Vec<f32> =
        (0..channels).map(|c| mins.iter().map(|m| m[c]).fold(f32::MAX, |min, v| if v < min { v } else { min })).collect();
    if show_background {
        data.copy_from_slice(&total_bg);
        return true;
    }
    let target_floor = bg_mins.iter().copied().fold(f32::MAX, f32::min);
    crate::parx::each_mut_enum(&mut (data)[..], |i, v| {
        let c = i % channels;
        if empty.as_ref().is_some_and(|e| e[i / channels]) {
            return;
        }
        let shift = if normalize { target_floor } else { bg_mins[c] };
        *v = (*v - total_bg[i] + shift).clamp(0.0, 1.0);
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat field is its own model: the surface takes it all and the floor of the result,
    /// which the shift restores, is the level it had.
    #[test]
    fn a_flat_background_keeps_its_level() {
        let (w, h) = (32_usize, 32_usize);
        let mut data = vec![0.3_f32; w * h];
        assert!(abe(&mut data, w, h, 1, 2, 9, 2, 5, true));
        for v in &data {
            assert!((v - 0.3).abs() < 1e-6, "v = {v}");
        }
    }

    /// A frame half covered by the border of an alignment: the sky keeps its level and loses its
    /// gradient, the border stays empty.
    #[test]
    fn a_border_without_data_is_not_sky() {
        let (w, h) = (160_usize, 120_usize);
        let sky = |x: usize, y: usize| 0.02 + 0.01 * x as f32 / w as f32 + 0.004 * y as f32 / h as f32;
        let inside = |x: usize, y: usize| x + y / 4 > 85;
        for (degree, rbf) in [(2, false), (2, true), (4, true)] {
            let mut data: Vec<f32> = (0..w * h).map(|i| if inside(i % w, i / w) { sky(i % w, i / w) } else { 0.0 }).collect();
            let opts = AbeOptions { degree, samples: 20, down: 2, patch: 5, rbf, smooth: 1.0, normalize: true, show_background: false };
            assert!(abe_with(&mut data, w, h, 1, &opts, &[]));
            let (mut low, mut high) = (f32::MAX, 0.0_f32);
            for (i, v) in data.iter().enumerate() {
                if inside(i % w, i / w) {
                    (low, high) = (low.min(*v), high.max(*v));
                } else {
                    assert_eq!(*v, 0.0);
                }
            }
            assert!(low > 0.022 && high < 0.032 && high - low < 0.001, "degree {degree}: {low} .. {high}");
        }
    }

    /// A graded frame is taken away to within the borders: the samples keep the cell they were
    /// generated in, the surface is fitted in the frame of the evaluation, and the degree the
    /// samples support is the one that runs, so the model follows the gradient instead of
    /// collapsing to a constant.
    #[test]
    fn a_gradient_is_removed() {
        for (degree, samples, down) in [(4, 20, 2), (1, 20, 2), (2, 20, 1)] {
            let (w, h) = (64usize, 64usize);
            let mut data: Vec<f32> = (0..w * h).map(|i| 0.2 + 0.3 * (i % w) as f32 / w as f32 + 0.2 * (i / w) as f32 / h as f32).collect();
            let before = data.clone();
            assert!(abe(&mut data, w, h, 1, degree, samples, down, 5, true), "degree {degree}");
            let std = |v: &[f32]| {
                let m = v.iter().sum::<f32>() / v.len() as f32;
                (v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32).sqrt()
            };
            let (s0, s1) = (std(&before), std(&data));
            assert!(s1 < s0 * 0.1, "degree {degree}: the gradient is still there, {s0:.4} -> {s1:.4}");
        }
    }

    /// The defaults of the dialog (polynomial of degree 2 plus the radial model) take a graded
    /// frame away, and "Result = Background Model" returns the model itself.
    #[test]
    fn the_dialog_defaults_remove_a_gradient_and_show_the_model() {
        let (w, h) = (96usize, 96usize);
        let graded: Vec<f32> = (0..w * h).map(|i| 0.2 + 0.3 * (i % w) as f32 / w as f32 + 0.1 * (i / w) as f32 / h as f32).collect();
        let std = |v: &[f32]| {
            let m = v.iter().sum::<f32>() / v.len() as f32;
            (v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32).sqrt()
        };
        let mut data = graded.clone();
        let opts = AbeOptions { patch: 5, ..AbeOptions::default() };
        assert!(abe_with(&mut data, w, h, 1, &opts, &[]));
        assert!(std(&data) < std(&graded) * 0.1, "{} -> {}", std(&graded), std(&data));
        let mut model = graded.clone();
        assert!(abe_with(&mut model, w, h, 1, &AbeOptions { show_background: true, ..opts }, &[]));
        let mid = (h / 2) * w + w / 2;
        assert!((model[mid] - graded[mid]).abs() < 0.02, "{} vs {}", model[mid], graded[mid]);
    }

    /// An exclusion covering the whole frame leaves no sample, and the uniform grid of the
    /// dialog takes over; a polygon is read with the odd-even rule.
    #[test]
    fn an_excluded_frame_falls_back_to_the_uniform_grid() {
        let (w, h) = (32_usize, 32_usize);
        let mut data = vec![0.3_f32; w * h];
        let all = vec![vec![(-1.0, -1.0), (40.0, -1.0), (40.0, 40.0), (-1.0, 40.0)]];
        let opts = AbeOptions { patch: 5, down: 2, samples: 9, rbf: false, ..AbeOptions::default() };
        assert!(abe_with(&mut data, w, h, 1, &opts, &all));
        assert!((data[0] - 0.3).abs() < 1e-5, "{}", data[0]);
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        assert!(inside(&square, 5.0, 5.0) && !inside(&square, 15.0, 5.0));
    }

    /// The samples walk away from the bright pixel, so the model stays the background and the
    /// star keeps the whole of its height over it.
    #[test]
    fn a_star_survives_on_a_flat_background() {
        let (w, h) = (32_usize, 32_usize);
        let mut data = vec![0.3_f32; w * h];
        data[16 * w + 16] = 0.9;
        assert!(abe(&mut data, w, h, 1, 1, 9, 2, 5, true));
        assert!(data[16 * w + 16] > 0.5, "the star is at {}", data[16 * w + 16]);
        assert!((data[0] - 0.3).abs() < 1e-6, "the background is at {}", data[0]);
    }
}
