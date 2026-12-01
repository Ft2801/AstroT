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
/// dimmest box around the starting point: TStar `AbeMath::findDimmest`.
const DIMS: [(i32, i32); 8] = [(-2, -2), (0, -2), (2, -2), (-2, 0), (2, 0), (-2, 2), (0, 2), (2, 2)];

/// The descent stays inside `bounds` so that every sample keeps the cell it was generated in: a
/// sample that walked away would leave its cell uncovered, and a background that is only sampled
/// in one corner of the frame cannot follow a gradient.
fn find_dimmest_in(data: &[f32], w: usize, h: usize, cx: i32, cy: i32, patch: i32, bounds: (i32, i32, i32, i32)) -> (f32, f32) {
    let (min_x, min_y, max_x, max_y) = bounds;
    // A frame smaller than the patch leaves empty bounds: the start point is kept inside the frame.
    let (mut cur_x, mut cur_y) = (cx.max(min_x).min(max_x.max(min_x)), cy.max(min_y).min(max_y.max(min_y)));
    let mut cur_val = median_box(data, w, h, cur_x, cur_y, patch);
    for _ in 0..20 {
        let (mut best_x, mut best_y, mut best_val, mut found) = (cur_x, cur_y, cur_val, false);
        for (dx, dy) in DIMS {
            let (nx, ny) = (cur_x + dx, cur_y + dy);
            let inside = nx >= min_x && nx <= max_x && ny >= min_y && ny <= max_y;
            if inside && nx >= 0 && (nx as usize) < w && ny >= 0 && (ny as usize) < h {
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
    (cur_x as f32, cur_y as f32)
}

/// One sample per cell of a `sqrt(samples)` x `sqrt(samples)` grid, walked to the dimmest patch
/// of its cell: TStar `AbeMath::generateSamples`. A sample that ends inside an exclusion
/// (`allowed` false at its pixel; empty allows everything) is dropped.
fn generate_samples(data: &[f32], w: usize, h: usize, samples: i32, patch: i32, degree: i32, allowed: &[bool]) -> Vec<(f32, f32)> {
    let mut grid = (samples.max(1) as f64).sqrt() as i32;
    if grid < 1 {
        return Vec::new();
    }
    // A g x g tensor grid only determines a total-degree d surface while g > d: below that the
    // monomials are dependent on the sample positions and the least-squares system is singular.
    if grid <= degree {
        grid = degree + 1;
    }
    let (step_x, step_y) = (w as f32 / grid as f32, h as f32 / grid as f32);
    let mut points = Vec::with_capacity((grid * grid) as usize);
    for gy in 0..grid {
        for gx in 0..grid {
            let (cx, cy) = ((step_x * (gx as f32 + 0.5)) as i32, (step_y * (gy as f32 + 0.5)) as i32);
            let cell = (
                (step_x * gx as f32) as i32,
                (step_y * gy as f32) as i32,
                ((step_x * (gx + 1) as f32) as i32 - 1).clamp(0, w as i32 - 1),
                ((step_y * (gy + 1) as f32) as i32 - 1).clamp(0, h as i32 - 1),
            );
            let p = find_dimmest_in(data, w, h, cx, cy, patch, cell);
            let (px, py) = (p.0 as usize, p.1 as usize);
            if !allowed.is_empty() && px < w && py < h && !allowed[py * w + px] {
                continue;
            }
            points.push(p);
        }
    }
    points
}

/// TStar `ABEDialog::generateModel` when no sample survives: a uniform grid of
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

/// TStar `AbeMath::rbfKernel`: the multiquadric `sqrt(r^2 + 1)`.
fn rbf_kernel(r2: f32) -> f32 {
    (r2 + 1.0).sqrt()
}

/// The centres and weights of the radial model: TStar `AbeMath::RbfModel`.
#[derive(Default)]
struct RbfModel {
    centres: Vec<(f32, f32)>,
    weights: Vec<f32>,
}

/// Most centres the radial model solves for: the dense system grows with the cube of their
/// number, so a denser sample grid is thinned evenly to this many.
const MAX_RBF_CENTRES: usize = 1024;

/// TStar `AbeMath::fitRbf`: the weights of the multiquadric through the samples, `smooth` added
/// to the diagonal. A singular system gives no model.
fn fit_rbf(samples: &[(f32, f32, f32)], smooth: f32) -> RbfModel {
    let step = samples.len().div_ceil(MAX_RBF_CENTRES).max(1);
    let used: Vec<(f32, f32, f32)> = samples.iter().step_by(step).copied().collect();
    let n = used.len();
    if n == 0 {
        return RbfModel::default();
    }
    let mut a = vec![0.0_f64; n * n];
    let b: Vec<f64> = crate::parx::map_collect(&used[..], |s| f64::from(s.2));
    crate::parx::chunks_mut_enum(&mut (a)[..], n, |i, row_out| {
        if i >= n {
            return;
        }
        for j in 0..n {
            let (dx, dy) = (used[i].0 - used[j].0, used[i].1 - used[j].1);
            let mut v = f64::from(rbf_kernel(dx * dx + dy * dy));
            if i == j {
                v += f64::from(smooth);
            }
            row_out[j] = v;
        }
    });
    let mut w = Vec::new();
    if !solve_linear(n, &mut a, &mut w, &b) {
        return RbfModel::default();
    }
    RbfModel { centres: crate::parx::map_collect(&used[..], |s| (s.0, s.1)), weights: crate::parx::map_collect(&w[..], |v| *v as f32) }
}

/// TStar `AbeMath::evalRbf`.
fn eval_rbf(x: f32, y: f32, model: &RbfModel) -> f32 {
    model.centres.iter().zip(&model.weights).map(|(c, w)| w * rbf_kernel((x - c.0) * (x - c.0) + (y - c.1) * (y - c.1))).sum()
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

/// The options of the Automatic Background Extraction of TStar `ABEDialog`.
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

/// The monomials `x^i y^j` for `i + j <= degree`: TStar `AbeMath::getPolyTermValues`. The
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

/// Gaussian elimination with partial pivoting over the augmented matrix: TStar
/// `AbeMath::solveLinear`. `A` is destroyed and `x` receives the solution.
fn solve_linear(n: usize, a: &mut [f64], x: &mut Vec<f64>, b: &[f64]) -> bool {
    let mut m = vec![vec![0.0_f64; n + 1]; n];
    for i in 0..n {
        for j in 0..n {
            m[i][j] = a[i * n + j];
        }
        m[i][n] = b[i];
    }
    for i in 0..n {
        let mut pivot = i;
        for j in i + 1..n {
            if m[j][i].abs() > m[pivot][i].abs() {
                pivot = j;
            }
        }
        m.swap(i, pivot);
        if m[i][i].abs() < 1e-9 {
            return false;
        }
        // The pivot row is read while the rows below it change, so it is taken aside first.
        let pivot_row = m[i].clone();
        for row in m.iter_mut().skip(i + 1) {
            let factor = row[i] / pivot_row[i];
            for (k, cell) in row.iter_mut().enumerate().skip(i) {
                *cell -= factor * pivot_row[k];
            }
        }
    }
    x.clear();
    x.resize(n, 0.0);
    for i in (0..n).rev() {
        let mut sum = 0.0_f64;
        for j in i + 1..n {
            sum += m[i][j] * x[j];
        }
        x[i] = (m[i][n] - sum) / m[i][i];
    }
    true
}

/// The coefficients of the surface fitted by least squares over the samples: TStar
/// `AbeMath::fitPolynomial`. The coordinates are normalised over the whole grid, the same frame
/// `eval_polynomial` reads them in, and a singular system reports `None` so that the caller can
/// fit a lower degree instead of collapsing the background to a constant.
fn fit_polynomial(samples: &[(f32, f32, f32)], degree: i32, dw: usize, dh: usize) -> Option<Vec<f32>> {
    let terms = ((degree + 1) * (degree + 2) / 2) as usize;
    let n = samples.len();
    if n < terms {
        return None;
    }
    // The coordinates are normalised over the whole grid, which is the same mapping
    // `eval_polynomial` is later called with: normalising by the extent of the samples alone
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
    let mut coeffs = Vec::new();
    if !solve_linear(terms, &mut ata, &mut coeffs, &atb) {
        return None;
    }
    Some(crate::parx::map_collect(&coeffs[..], |v| *v as f32))
}

/// TStar `AbeMath::evalPolynomial`: the sum of the terms, in single precision.
fn eval_polynomial(x: f32, y: f32, coeffs: &[f32], degree: i32) -> f32 {
    if coeffs.is_empty() {
        return 0.0;
    }
    let vars = poly_terms(x, y, degree);
    let mut sum = 0.0_f32;
    for (v, k) in vars.iter().zip(coeffs) {
        sum += *v * *k;
    }
    sum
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

/// TStar `ABEDialog::generateModel` on interleaved data. The image is boxed down by `down`, the
/// samples are chosen on the grey of the small image once for every channel, outside the
/// `exclude` polygons (full resolution pixels); each channel gets the polynomial, then the radial
/// model of what the polynomial leaves, upscaled bilinearly. The model is subtracted and the
/// result raised to the floor of the dimmest channel (`normalize`) or to its own floor, or it
/// replaces the image (`show_background`). `false` when no sample can be placed.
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
    let mut small = vec![0.0_f32; dw * dh * channels];
    let ds_u = ds as usize;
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
    let mut points = generate_samples(&grey, dw, dh, samples, patch, degree, &allowed);
    if points.is_empty() {
        points = uniform_grid(dw, dh, samples);
    }
    if points.is_empty() {
        return false;
    }
    let nx_den = if dw > 1 { (dw - 1) as f32 } else { 1.0 };
    let ny_den = if dh > 1 { (dh - 1) as f32 } else { 1.0 };
    let mut total_bg = vec![0.0_f32; w * h * channels];
    let mut bg_mins = vec![f32::MAX; channels];
    for c in 0..channels {
        let ch: Vec<f32> = crate::parx::collect_range(dw * dh, |i| small[i * channels + c]);
        let mut samples_z: Vec<(f32, f32, f32)> =
            crate::parx::map_collect(&points[..], |p| (p.0, p.1, median_box(&ch, dw, dh, p.0 as i32, p.1 as i32, patch)));
        // A singular system is degraded one degree at a time rather than replaced by a constant:
        // a constant background subtracts to nothing and would silently leave the gradient in.
        let coeffs = (1..=degree.max(0)).rev().find_map(|d| fit_polynomial(&samples_z, d, dw, dh)).unwrap_or_default();
        // The radial model fits what the polynomial leaves, so the large scale is fitted once.
        if rbf && degree > 0 {
            for s in &mut samples_z {
                s.2 -= eval_polynomial(s.0 / nx_den, s.1 / ny_den, &coeffs, degree);
            }
        }
        let model = if rbf { fit_rbf(&samples_z, smooth) } else { RbfModel::default() };
        let mut small_bg = vec![0.0_f32; dw * dh];
        crate::parx::chunks_mut_enum(&mut (small_bg)[..], dw, |y, row| {
            let iy = y as f32;
            let yn = iy / ny_den;
            for (x, v) in row.iter_mut().enumerate() {
                let ix = x as f32;
                if degree > 0 {
                    *v += eval_polynomial(ix / nx_den, yn, &coeffs, degree);
                }
                if rbf {
                    *v += eval_rbf(ix, iy, &model);
                }
            }
        });
        let mut ch_min = f32::MAX;
        crate::parx::simd(|| {
            for y in 0..h {
                let sy = y as f32 / ds as f32;
                let y0 = (sy as usize).min(dh - 1);
                let y1 = (y0 + 1).min(dh - 1);
                let fy = sy - y0 as f32;
                for x in 0..w {
                    let sx = x as f32 / ds as f32;
                    let x0 = (sx as usize).min(dw - 1);
                    let x1 = (x0 + 1).min(dw - 1);
                    let fx = sx - x0 as f32;
                    let t = small_bg[y0 * dw + x0] * (1.0 - fx) + small_bg[y0 * dw + x1] * fx;
                    let b = small_bg[y1 * dw + x0] * (1.0 - fx) + small_bg[y1 * dw + x1] * fx;
                    let val = t * (1.0 - fy) + b * fy;
                    total_bg[(y * w + x) * channels + c] = val;
                    if val < ch_min {
                        ch_min = val;
                    }
                }
            }
        });
        bg_mins[c] = ch_min;
    }
    if show_background {
        data.copy_from_slice(&total_bg);
        return true;
    }
    let target_floor = bg_mins.iter().copied().fold(f32::MAX, f32::min);
    crate::parx::each_mut_enum(&mut (data)[..], |i, v| {
        let c = i % channels;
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
