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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
//
// The coarse grid interpolation reproduces `scipy.ndimage.zoom`, the smoothing
// `scipy.ndimage.gaussian_filter`, behaviour of SciPy, Copyright (C) 2001-2002
// Enthought, Inc. and contributors, BSD-3-Clause.
// -----------------------------------------------------------------------------

//! The optics of a frame read from the shapes of its stars: the sensor tilt and the field
//! curvature fitted together on the widths, the pattern of the elongations (uniform, radial,
//! one sided), and the maps of width, ellipticity and orientation of the focal plane.
//!
//! Everything works on the frame top down (first row at the top of the picture).

use astrot_cv::fops::pairwise_sum64;
use astrot_cv::linalg::ddot;

/// `2 sqrt(2 ln 2)`: from the sigma of a gaussian to its full width at half maximum.
pub fn fwhm_factor() -> f64 {
    2.0 * (2.0 * 2.0f64.ln()).sqrt()
}

/// Under about two pixels of width the second moments describe the pixel grid, not the star.
const MIN_FWHM_PX: f64 = 2.0;
/// The minor axis must be resolved by itself.
const MIN_SEMIMINOR_PX: f64 = 0.75;
/// `sigma_e ~ 2 / SNR`.
const SHAPE_NOISE_K: f64 = 2.0;
/// The variance of a position within a pixel.
const PIX_VAR: f64 = 1.0 / 12.0;
const MIN_ORIENT_STARS: usize = 12;
const MIN_ABS_ELONG: f64 = 0.08;
const MIN_FIT_SNR: f64 = 10.0;
const FIT_WEIGHT_CAP_PCT: f64 = 90.0;
const SAT_FRAC: f64 = 0.995;
const MIN_ZONE_STARS: usize = 8;
const BIN_MIN_STARS: usize = 6;
const KERNEL_CELL_STARS: f64 = 8.0;
const KERNEL_SIGMA_CELLS: f64 = 1.6;
const KERNEL_MIN_CELLS: f64 = 5.0;
const KERNEL_MAX_CELLS: f64 = 64.0;
const CONF_FLOOR: f64 = 0.25;
const COVER_OUTSIDE: f64 = 0.22;
/// Columns and rows of the lattice of the axis ticks.
pub const TICK_GRID: (usize, usize) = (10, 7);
/// The nine regions of the frame, row by row from the top left.
pub const ZONE_NAMES: [&str; 9] =
    ["top-left", "top-centre", "top-right", "left", "centre", "right", "bottom-left", "bottom-centre", "bottom-right"];

/// One detection, as `sep.extract` measures it.
#[derive(Debug, Clone, Copy)]
pub struct Detection {
    pub x: f64,
    pub y: f64,
    pub a: f32,
    pub b: f32,
    pub theta: f32,
    pub flux: f32,
    pub peak: f32,
    pub npix: i64,
    pub flag: i16,
}

/// How many detections each stage of the quality cut removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attrition {
    pub raw: usize,
    pub flag: usize,
    pub area: usize,
    pub shape: usize,
    pub undersampled: usize,
    pub kept: usize,
}

/// The stars whose shape is a measurement.
#[derive(Debug, Clone, Default)]
pub struct Stars {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub a: Vec<f64>,
    pub b: Vec<f64>,
    pub theta: Vec<f64>,
    pub flux: Vec<f64>,
    pub npix: Vec<f64>,
    pub rms: f64,
    /// The threshold of the detection, in sigma of the background.
    pub sigma: f64,
    pub sat_level: Option<f64>,
    pub attrition: Attrition,
}

impl Stars {
    pub fn len(&self) -> usize {
        self.x.len()
    }
    pub fn is_empty(&self) -> bool {
        self.x.is_empty()
    }
    /// The width of each star in microns, from the geometric mean of its axes.
    pub fn fwhm_um(&self, pixel_um: f64) -> Vec<f64> {
        let k = fwhm_factor();
        self.a.iter().zip(&self.b).map(|(a, b)| k * (a * b).sqrt() * pixel_um).collect()
    }
}

/// `_to_gray32`: Rec. 709 luma, in single precision.
pub fn to_gray(planes: &[&[f32]]) -> Vec<f32> {
    if planes.len() >= 3 {
        let (r, g, b) = (planes[0], planes[1], planes[2]);
        crate::par::collect(r.len(), |i| (0.2126f32 * r[i] + 0.7152f32 * g[i]) + 0.0722f32 * b[i])
    } else {
        planes[0].to_vec()
    }
}

/// `_estimate_sat_level`: the level of the pile-up at the top of the frame, if there is one.
pub fn saturation_level(data: &[f32]) -> Option<f64> {
    let finite = data.iter().filter(|v| v.is_finite());
    if finite.clone().count() < 1000 {
        return None;
    }
    let mx = f64::from(finite.clone().fold(f32::NEG_INFINITY, |m, &v| m.max(v)));
    if mx <= 0.0 {
        return None;
    }
    let at = (mx * SAT_FRAC) as f32;
    let top = finite.filter(|&&v| v >= at).count();
    (top >= 50).then_some(mx * SAT_FRAC)
}

/// `_quality_filter` and `_pack_catalogue`: the detections that carry a shape.
pub fn select(found: &[Detection], rms: f64, sigma: f64, sat_level: Option<f64>) -> Stars {
    const MIN_AREA: i64 = 5;
    let k = fwhm_factor();
    let mut s = Stars { rms, sigma, sat_level, ..Stars::default() };
    s.attrition.raw = found.len();
    for d in found {
        let (a, b) = (f64::from(d.a), f64::from(d.b));
        if d.flag != 0 {
            s.attrition.flag += 1;
        } else if d.npix < MIN_AREA {
            s.attrition.area += 1;
        } else if !(d.a > 0.0 && d.b > 0.0 && d.b <= d.a) {
            s.attrition.shape += 1;
        } else if !(k * (a * b).max(0.0).sqrt() >= MIN_FWHM_PX && b >= MIN_SEMIMINOR_PX)
            || sat_level.is_some_and(|l| f64::from(d.peak) >= l)
        {
            s.attrition.undersampled += 1;
        } else {
            s.attrition.kept += 1;
            s.x.push(d.x);
            s.y.push(d.y);
            s.a.push(a);
            s.b.push(b);
            s.theta.push(f64::from(d.theta));
            s.flux.push(f64::from(d.flux));
            s.npix.push(d.npix as f64);
        }
    }
    s
}

/// The shape of each star and how well it is known.
struct Shapes {
    snr: Vec<f64>,
    fwhm_px: Vec<f64>,
    e_mag: Vec<f64>,
    e1: Vec<f64>,
    e2: Vec<f64>,
    sigma_e: Vec<f64>,
    sigma_theta: Vec<f64>,
}

/// `_shape_stats`.
fn shapes(s: &Stars) -> Shapes {
    let n = s.len();
    let k = fwhm_factor();
    let mut o = Shapes {
        snr: Vec::with_capacity(n),
        fwhm_px: Vec::with_capacity(n),
        e_mag: Vec::with_capacity(n),
        e1: Vec::with_capacity(n),
        e2: Vec::with_capacity(n),
        sigma_e: Vec::with_capacity(n),
        sigma_theta: Vec::with_capacity(n),
    };
    for i in 0..n {
        let (a, b, th) = (s.a[i], s.b[i], s.theta[i]);
        let (a2, b2) = (a * a, b * b);
        let noise = s.rms * s.npix[i].max(1.0).sqrt();
        let snr = if noise > 0.0 { s.flux[i] / noise.max(1e-30) } else { 0.0 };
        let snr = if snr.is_finite() { snr.max(0.0) } else { 0.0 };
        let sheppard = |v: f64| if v > 2.0 * PIX_VAR { v - PIX_VAR } else { v };
        let (a2c, b2c) = (sheppard(a2), sheppard(b2));
        let denom = a2c + b2c;
        let e = if denom > 0.0 { (a2c - b2c) / denom.max(1e-30) } else { 0.0 };
        let e = if e.is_nan() { 0.0 } else { e.clamp(0.0, 1.0) };
        let sig_snr = if snr > 0.0 { SHAPE_NOISE_K / snr.max(1e-30) } else { f64::INFINITY };
        let sig_pix = PIX_VAR / (a2 + b2).max(1e-30);
        let sigma_e = (sig_snr * sig_snr + sig_pix * sig_pix).sqrt();
        let st = if e > 0.0 { sigma_e / (2.0 * e.max(1e-30)) } else { f64::INFINITY };
        let pi = std::f64::consts::PI;
        o.snr.push(snr);
        o.fwhm_px.push(k * (a * b).max(0.0).sqrt());
        o.e_mag.push(e);
        o.e1.push(e * (2.0 * th).cos());
        o.e2.push(e * (2.0 * th).sin());
        o.sigma_e.push(sigma_e);
        o.sigma_theta.push(if st.is_finite() { st.clamp(0.0, pi) } else { pi });
    }
    o
}

fn median(v: &[f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    let n = s.len();
    let (lo, hi) = crate::parx::mid_pair_total64(&mut s[..]).unwrap_or((f64::NAN, f64::NAN));
    if n % 2 == 1 { hi } else { (lo + hi) / 2.0 }
}

/// `np.percentile` of a double sample.
fn percentile(v: &[f64], q: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let vi = (s.len() as f64 - 1.0) * (q / 100.0);
    let lo = (vi.floor() as usize).min(s.len() - 1);
    let (a, b, t) = (s[lo], s[(lo + 1).min(s.len() - 1)], vi - vi.floor());
    let d = b - a;
    if t >= 0.5 { b - d * (1.0 - t) } else { a + d * t }
}

/// `np.percentile` of a single precision sample: the rank is in single precision too.
pub fn percentile_f32(v: &mut [f32], q: f64) -> f32 {
    let n = v.len();
    let vi = (n - 1) as f32 * (q as f32 / 100.0);
    let lo = (vi.floor() as usize).min(n - 1);
    let t = (f64::from(vi) - lo as f64) as f32;
    let (_, a, rest) = v.select_nth_unstable_by(lo, f32::total_cmp);
    let a = *a;
    let b = rest.iter().copied().min_by(f32::total_cmp).unwrap_or(a);
    let d = b - a;
    if t >= 0.5 { b - d * (1.0 - t) } else { a + d * t }
}

fn mean(v: &[f64]) -> f64 {
    pairwise_sum64(v) / v.len() as f64
}

fn std(v: &[f64]) -> f64 {
    let m = mean(v);
    let d: Vec<f64> = v.iter().map(|x| (x - m) * (x - m)).collect();
    (pairwise_sum64(&d) / v.len() as f64).sqrt()
}

/// `np.sum(a * b)`.
fn sum2(a: &[f64], b: &[f64]) -> f64 {
    let p: Vec<f64> = a.iter().zip(b).map(|(x, y)| x * y).collect();
    pairwise_sum64(&p)
}

/// The angle of an axis in degrees, within half a turn.
fn axis_degrees(t: f64) -> f64 {
    t.to_degrees().rem_euclid(180.0)
}

// ---------------------------------------------------------------------------------------------
// Least squares
// ---------------------------------------------------------------------------------------------

/// `np.linalg.lstsq(a, b, rcond=None)` for a tall matrix given by its columns: the solution of
/// least norm, the singular values under `eps max(M, N)` of the largest taken as zero.
pub fn lstsq(columns: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = columns.len();
    let m = b.len();
    let mut q: Vec<Vec<f64>> = columns.to_vec();
    let mut y = b.to_vec();
    // Householder reflections
    for k in 0..n.min(m) {
        let norm = q[k][k..].iter().fold(0.0f64, |s, v| s.hypot(*v));
        if norm == 0.0 {
            continue;
        }
        let alpha = if q[k][k] > 0.0 { -norm } else { norm };
        let mut v: Vec<f64> = q[k][k..].to_vec();
        v[0] -= alpha;
        let vv = ddot(&v, &v);
        if vv == 0.0 {
            continue;
        }
        let reflect = |c: &mut [f64]| {
            let f = 2.0 * ddot(&v, c) / vv;
            for (ci, vi) in c.iter_mut().zip(&v) {
                *ci -= f * vi;
            }
        };
        for col in q.iter_mut().skip(k) {
            reflect(&mut col[k..]);
        }
        reflect(&mut y[k..]);
    }
    let mut r: Vec<Vec<f64>> = (0..n).map(|j| (0..n).map(|i| if i <= j && i < m { q[j][i] } else { 0.0 }).collect()).collect();
    let qtb: Vec<f64> = (0..n).map(|i| if i < m { y[i] } else { 0.0 }).collect();
    // one sided Jacobi on the triangle: R V = U S
    let mut v: Vec<Vec<f64>> = (0..n).map(|j| (0..n).map(|i| if i == j { 1.0 } else { 0.0 }).collect()).collect();
    for _ in 0..60 {
        let mut rotated = false;
        for i in 0..n {
            for j in i + 1..n {
                let (aii, ajj, aij) = (ddot(&r[i], &r[i]), ddot(&r[j], &r[j]), ddot(&r[i], &r[j]));
                if aij == 0.0 || aij.abs() <= 1e-16 * (aii * ajj).sqrt() {
                    continue;
                }
                rotated = true;
                let z = (ajj - aii) / (2.0 * aij);
                let t = z.signum() / (z.abs() + (1.0 + z * z).sqrt());
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = c * t;
                for set in [&mut r, &mut v] {
                    for k in 0..n {
                        let (x, w) = (set[i][k], set[j][k]);
                        set[i][k] = c * x - s * w;
                        set[j][k] = s * x + c * w;
                    }
                }
            }
        }
        if !rotated {
            break;
        }
    }
    let sv: Vec<f64> = r.iter().map(|c| ddot(c, c).sqrt()).collect();
    let cut = f64::EPSILON * m.max(n) as f64 * sv.iter().copied().fold(0.0, f64::max);
    let mut x = vec![0.0; n];
    for k in 0..n {
        if sv[k] > cut && sv[k] > 0.0 {
            let f = ddot(&r[k], &qtb) / sv[k] / sv[k];
            for (xi, vi) in x.iter_mut().zip(&v[k]) {
                *xi += f * vi;
            }
        }
    }
    x
}

/// `np.linalg.inv` of a small symmetric matrix, by Gauss-Jordan with partial pivoting.
fn inverse(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut m: Vec<Vec<f64>> = a
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut row = r.clone();
            row.extend((0..n).map(|j| if i == j { 1.0 } else { 0.0 }));
            row
        })
        .collect();
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| m[i][c].abs().total_cmp(&m[j][c].abs()))?;
        if m[p][c] == 0.0 || !m[p][c].is_finite() {
            return None;
        }
        m.swap(c, p);
        let d = m[c][c];
        for v in &mut m[c] {
            *v /= d;
        }
        let pivot = m[c].clone();
        for (i, row) in m.iter_mut().enumerate() {
            let f = row[c];
            if i != c && f != 0.0 {
                for (v, p) in row.iter_mut().zip(&pivot) {
                    *v -= f * p;
                }
            }
        }
    }
    Some(m.into_iter().map(|r| r[n..].to_vec()).collect())
}

/// `fit_2d_poly`: the exponents `(i, j)` of a polynomial of total degree `deg` and its
/// coefficients, fitted with sigma clipping.
fn fit_2d_poly(x: &[f64], y: &[f64], z: &[f64], deg: usize, sigma_clip: f64, max_iter: usize) -> (Vec<f64>, Vec<(usize, usize)>) {
    let exps: Vec<(usize, usize)> = (0..=deg).flat_map(|t| (0..=t).map(move |i| (i, t - i))).collect();
    let pow = |v: f64, k: usize| match k {
        0 => 1.0,
        1 => v,
        2 => v * v,
        _ => v.powf(k as f64),
    };
    let cols: Vec<Vec<f64>> = exps.iter().map(|&(i, j)| x.iter().zip(y).map(|(&a, &b)| pow(a, i) * pow(b, j)).collect()).collect();
    let n = z.len();
    let mut mask = vec![true; n];
    let mut sol = vec![0.0; exps.len()];
    for _ in 0..max_iter {
        let kept = mask.iter().filter(|m| **m).count();
        if kept < exps.len() {
            break;
        }
        let take = |c: &[f64]| -> Vec<f64> { c.iter().zip(&mask).filter(|(_, m)| **m).map(|(v, _)| *v).collect() };
        let a: Vec<Vec<f64>> = cols.iter().map(|c| take(c)).collect();
        sol = lstsq(&a, &take(z));
        let resid: Vec<f64> = (0..n).map(|k| z[k] - cols.iter().zip(&sol).map(|(c, s)| c[k] * s).sum::<f64>()).collect();
        let sd = std(&take(&resid));
        if !sd.is_finite() || sd <= 0.0 {
            break;
        }
        let new: Vec<bool> = resid.iter().map(|r| r.abs() < sigma_clip * sd).collect();
        let now = new.iter().filter(|m| **m).count();
        if now < exps.len() || now == kept {
            break;
        }
        mask = new;
    }
    (sol, exps)
}

// ---------------------------------------------------------------------------------------------
// Grids
// ---------------------------------------------------------------------------------------------

/// The samples of a line of `n` that give each of the `out` samples, with their weights
/// (`scipy.ndimage.zoom`, `mode='nearest'`, order 0 or 1).
fn zoom_axis(n: usize, out: usize, linear: bool) -> Vec<(usize, usize, f64, f64)> {
    let zoom = if out > 1 { (n as f64 - 1.0) / (out as f64 - 1.0) } else { 1.0 };
    let last = n - 1;
    (0..out)
        .map(|k| {
            let c = (k as f64 * zoom).clamp(0.0, last as f64);
            if linear {
                let f = c.floor();
                let w0 = 1.0 - (c - f);
                let i = f as usize;
                (i, (i + 1).min(last), w0, 1.0 - w0)
            } else {
                let i = ((c + 0.5).floor() as usize).min(last);
                (i, i, 1.0, 0.0)
            }
        })
        .collect()
}

/// `zoom(grid, (H / gh, W / gw), order=1, mode='nearest')` in single precision.
fn zoom_linear(grid: &[f64], gw: usize, gh: usize, w: usize, h: usize) -> Vec<f32> {
    let (ax, ay) = (zoom_axis(gw, w, true), zoom_axis(gh, h, true));
    let mut out = vec![0f32; w * h];
    crate::par::rows_mut(&mut out, w, |y, row| {
        let (y0, y1, wy0, wy1) = ay[y];
        for (o, &(x0, x1, wx0, wx1)) in row.iter_mut().zip(&ax) {
            let t = ((grid[y0 * gw + x0] * wy0 * wx0 + grid[y0 * gw + x1] * wy0 * wx1) + grid[y1 * gw + x0] * wy1 * wx0)
                + grid[y1 * gw + x1] * wy1 * wx1;
            *o = t as f32;
        }
    });
    out
}

fn linspace(stop: f64, num: usize) -> Vec<f64> {
    let step = stop / (num as f64 - 1.0);
    (0..num).map(|i| if i + 1 == num { stop } else { i as f64 * step }).collect()
}

/// `_eval_poly_upsampled`.
fn eval_poly(sol: &[f64], exps: &[(usize, usize)], w: usize, h: usize, coarse: usize) -> Vec<f32> {
    let (ch, cw) = (coarse.min(h).max(2), coarse.min(w).max(2));
    let (yv, xv) = (linspace(h as f64 - 1.0, ch), linspace(w as f64 - 1.0, cw));
    let pows = |v: f64, n: usize| {
        let mut p = vec![1.0];
        for i in 1..=n {
            p.push(p[i - 1] * v);
        }
        p
    };
    let deg = exps.iter().map(|e| e.0.max(e.1)).max().unwrap_or(0);
    let mut z = vec![0.0; cw * ch];
    for (r, &y) in yv.iter().enumerate() {
        let yp = pows(y, deg);
        for (c, &x) in xv.iter().enumerate() {
            let xp = pows(x, deg);
            let mut s = 0.0;
            for (k, &(i, j)) in sol.iter().zip(exps) {
                s += k * xp[i] * yp[j];
            }
            z[r * cw + c] = s;
        }
    }
    zoom_linear(&z, cw, ch, w, h)
}

/// `gaussian_filter(a, sigma, mode='nearest')` of a double grid.
fn gaussian_nearest(a: &[f64], w: usize, h: usize, sigma: f64) -> Vec<f64> {
    let radius = (4.0 * sigma + 0.5) as usize;
    let k = astrot_cv::ndimage::gaussian_kernel1d(sigma, radius);
    let line = |get: &dyn Fn(usize) -> f64, n: usize| -> Vec<f64> {
        let at = |i: i64| get(i.clamp(0, n as i64 - 1) as usize);
        (0..n as i64)
            .map(|i| {
                let mut t = at(i) * k[radius];
                for d in (1..=radius as i64).rev() {
                    t += (at(i - d) + at(i + d)) * k[radius - d as usize];
                }
                t
            })
            .collect()
    };
    let mut mid = vec![0.0; w * h];
    for x in 0..w {
        for (y, v) in line(&|y| a[y * w + x], h).into_iter().enumerate() {
            mid[y * w + x] = v;
        }
    }
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        let v = line(&|x| mid[y * w + x], w);
        out[y * w..(y + 1) * w].copy_from_slice(&v);
    }
    out
}

/// `_kernel_axis_field`: the kernel regression of the pair `(e1, e2)` over the frame.
fn kernel_field(x: &[f64], y: &[f64], e1: &[f64], e2: &[f64], wt: &[f64], w: usize, h: usize) -> (Vec<f32>, Vec<f32>) {
    let n = x.len();
    let (fw, fh) = (w as f64, h as f64);
    let target = (n as f64 / KERNEL_CELL_STARS.max(1.0)).max(4.0);
    let nx = (target * fw / fh.max(1.0)).max(1.0).sqrt().round_ties_even();
    let ny = (target / nx.max(1.0)).round_ties_even();
    let nx = nx.clamp(KERNEL_MIN_CELLS, KERNEL_MAX_CELLS) as usize;
    let ny = ny.clamp(KERNEL_MIN_CELLS, KERNEL_MAX_CELLS) as usize;
    let (cw, ch) = (fw / nx as f64, fh / ny as f64);
    let (mut aw, mut a1, mut a2) = (vec![0.0; nx * ny], vec![0.0; nx * ny], vec![0.0; nx * ny]);
    for i in 0..n {
        let ix = ((x[i] / cw) as i64).clamp(0, nx as i64 - 1) as usize;
        let iy = ((y[i] / ch) as i64).clamp(0, ny as i64 - 1) as usize;
        let c = iy * nx + ix;
        aw[c] += wt[i];
        a1[c] += wt[i] * e1[i];
        a2[c] += wt[i] * e2[i];
    }
    let blur = |a: &[f64]| gaussian_nearest(a, nx, ny, KERNEL_SIGMA_CELLS);
    let sw = blur(&aw);
    let ratio = |a: &[f64]| -> Vec<f64> { blur(a).iter().zip(&sw).map(|(v, s)| v / s.max(1e-12)).collect() };
    (zoom_linear(&ratio(&a1), nx, ny, w, h), zoom_linear(&ratio(&a2), nx, ny, w, h))
}

// ---------------------------------------------------------------------------------------------
// The pattern of the elongations
// ---------------------------------------------------------------------------------------------

/// The shape of the stars of one of the nine regions of the frame.
#[derive(Debug, Clone, Copy)]
pub struct Zone {
    pub n: usize,
    pub e_mag: f64,
    pub angle_deg: f64,
    pub sig: f64,
    pub ok: bool,
}

/// The mean elongation of one cell of the lattice of the ticks.
#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub n: usize,
    pub e_mag: f64,
    pub theta: f64,
    pub ok: bool,
}

fn inverse_variance(sig: &[f64]) -> Vec<f64> {
    sig.iter()
        .map(|s| {
            let m = s.max(1e-6);
            let v = 1.0 / (m * m);
            if v.is_finite() { v } else { 0.0 }
        })
        .collect()
}

fn pick(v: &[f64], idx: &[usize]) -> Vec<f64> {
    idx.iter().map(|&i| v[i]).collect()
}

fn zone_of(x: f64, y: f64, w: usize, h: usize) -> usize {
    let cx = ((x / (w as f64 / 3.0)) as i64).clamp(0, 2);
    let cy = ((y / (h as f64 / 3.0)) as i64).clamp(0, 2);
    (cy * 3 + cx) as usize
}

/// `_anchor_zone_stats`.
fn zones(x: &[f64], y: &[f64], e1: &[f64], e2: &[f64], sig: &[f64], w: usize, h: usize) -> Vec<Zone> {
    let at: Vec<usize> = x.iter().zip(y).map(|(&x, &y)| zone_of(x, y, w, h)).collect();
    (0..9)
        .map(|k| {
            let idx: Vec<usize> = (0..x.len()).filter(|&i| at[i] == k).collect();
            let n = idx.len();
            let wt = inverse_variance(&pick(sig, &idx));
            let sw = pairwise_sum64(&wt);
            if n == 0 || sw <= 0.0 {
                return Zone { n, e_mag: f64::NAN, angle_deg: f64::NAN, sig: 0.0, ok: false };
            }
            let (v1, v2) = (pick(e1, &idx), pick(e2, &idx));
            let (m1, m2) = (sum2(&wt, &v1) / sw, sum2(&wt, &v2) / sw);
            let emag = m1.hypot(m2);
            let n_eff = (sw * sw) / sum2(&wt, &wt).max(1e-30);
            let d: Vec<f64> = (0..n).map(|i| wt[i] * ((v1[i] - m1) * (v1[i] - m1) + (v2[i] - m2) * (v2[i] - m2))).collect();
            let var = (pairwise_sum64(&d) / sw) / 2.0;
            let se = if n_eff > 1.0 { (var.max(0.0) / n_eff.max(1.0)).sqrt() } else { f64::INFINITY };
            Zone {
                n,
                e_mag: emag,
                angle_deg: axis_degrees(0.5 * m2.atan2(m1)),
                sig: if se > 0.0 { emag / se } else { 0.0 },
                ok: n >= MIN_ZONE_STARS,
            }
        })
        .collect()
}

/// `_local_axis_bins`, row by row of [`TICK_GRID`].
fn cells(x: &[f64], y: &[f64], e1: &[f64], e2: &[f64], sig: &[f64], w: usize, h: usize) -> Vec<Cell> {
    let (nx, ny) = TICK_GRID;
    let (cw, ch) = (w as f64 / nx as f64, h as f64 / ny as f64);
    let at: Vec<usize> = x
        .iter()
        .zip(y)
        .map(|(&x, &y)| {
            let cx = ((x / cw) as i64).clamp(0, nx as i64 - 1) as usize;
            let cy = ((y / ch) as i64).clamp(0, ny as i64 - 1) as usize;
            cy * nx + cx
        })
        .collect();
    let wt = inverse_variance(sig);
    (0..nx * ny)
        .map(|k| {
            let idx: Vec<usize> = (0..x.len()).filter(|&i| at[i] == k).collect();
            let wk = pick(&wt, &idx);
            let sw = pairwise_sum64(&wk);
            let n = idx.len();
            if n == 0 || sw <= 0.0 {
                return Cell { n, e_mag: 0.0, theta: 0.0, ok: false };
            }
            let (m1, m2) = (sum2(&wk, &pick(e1, &idx)) / sw, sum2(&wk, &pick(e2, &idx)) / sw);
            Cell { n, e_mag: m1.hypot(m2), theta: 0.5 * m2.atan2(m1), ok: n >= BIN_MIN_STARS }
        })
        .collect()
}

/// The orientation of the stars over the frame.
#[derive(Debug)]
pub struct Orientation {
    pub theta: Vec<f32>,
    pub emag: Vec<f32>,
    pub n_used: usize,
    pub theta_range: (f64, f64),
    pub emag_range: (f64, f64),
    pub sigma_deg: f64,
    pub zones: Vec<Zone>,
    pub cells: Vec<Cell>,
}

/// `_fit_orientation_field`: `Err` with the stars that carry an axis and their typical error when
/// they are too few for a map.
fn orientation(s: &Stars, w: usize, h: usize) -> Result<Orientation, (usize, f64)> {
    let st = shapes(s);
    let keep: Vec<usize> = (0..s.len())
        .filter(|&i| st.sigma_e[i].is_finite() && st.sigma_e[i] > 0.0 && st.fwhm_px[i] >= MIN_FWHM_PX && st.snr[i] >= MIN_FIT_SNR)
        .collect();
    if keep.len() < MIN_ORIENT_STARS {
        return Err((keep.len(), median(&st.sigma_theta).to_degrees()));
    }
    let (x, y) = (pick(&s.x, &keep), pick(&s.y, &keep));
    let (e1, e2, sig) = (pick(&st.e1, &keep), pick(&st.e2, &keep), pick(&st.sigma_e, &keep));
    let zones = zones(&x, &y, &e1, &e2, &sig, w, h);
    let mut wt = inverse_variance(&sig);
    let positive: Vec<f64> = wt.iter().copied().filter(|v| *v > 0.0).collect();
    if !positive.is_empty() {
        let cap = percentile(&positive, FIT_WEIGHT_CAP_PCT);
        if cap > 0.0 {
            for v in &mut wt {
                *v = v.min(cap);
            }
        }
    }
    // the nine regions weigh the same: a rich centre does not outvote a sparse corner
    let at: Vec<usize> = x.iter().zip(&y).map(|(&x, &y)| zone_of(x, y, w, h)).collect();
    for k in 0..9 {
        let idx: Vec<usize> = (0..x.len()).filter(|&i| at[i] == k).collect();
        let sum = pairwise_sum64(&pick(&wt, &idx));
        if sum > 0.0 {
            for i in idx {
                wt[i] /= sum;
            }
        }
    }
    let (s1, s2) = kernel_field(&x, &y, &e1, &e2, &wt, w, h);
    let theta: Vec<f32> = crate::par::collect(w * h, |i| 0.5f32 * s2[i].atan2(s1[i]));
    let emag: Vec<f32> = crate::par::collect(w * h, |i| s1[i].hypot(s2[i]));
    let th: Vec<f64> = e1.iter().zip(&e2).map(|(a, b)| 0.5 * b.atan2(*a)).collect();
    let em = pick(&st.e_mag, &keep);
    let range = |v: &[f64]| (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    Ok(Orientation {
        theta,
        emag,
        n_used: keep.len(),
        theta_range: range(&th),
        emag_range: range(&em),
        sigma_deg: median(&pick(&st.sigma_theta, &keep)).to_degrees(),
        zones,
        cells: cells(&x, &y, &e1, &e2, &sig, w, h),
    })
}

/// The amplitudes of the pattern of the elongations, each with its significance.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pattern {
    pub uniform_e: f64,
    pub uniform_angle_deg: f64,
    pub uniform_sig: f64,
    pub radial_corner: f64,
    pub radial_centre: f64,
    pub radial_sig: f64,
    pub cross_corner: f64,
    pub cross_sig: f64,
    pub asymmetry: f64,
    pub asymmetry_angle_deg: f64,
    pub asymmetry_sig: f64,
    pub n_used: usize,
}

/// A weighted straight fit: the coefficients and their covariance.
fn weighted_fit(cols: &[Vec<f64>], val: &[f64], wt: &[f64]) -> (Vec<f64>, Option<Vec<Vec<f64>>>) {
    let root: Vec<f64> = wt.iter().map(|w| w.sqrt()).collect();
    let scaled = |v: &[f64]| -> Vec<f64> { v.iter().zip(&root).map(|(a, r)| a * r).collect() };
    let aw: Vec<Vec<f64>> = cols.iter().map(|c| scaled(c)).collect();
    let sol = lstsq(&aw, &scaled(val));
    let chi: Vec<f64> = (0..val.len())
        .map(|k| {
            let r = val[k] - cols.iter().zip(&sol).map(|(c, s)| c[k] * s).sum::<f64>();
            wt[k] * (r * r)
        })
        .collect();
    let dof = val.len().saturating_sub(cols.len()).max(1);
    let chi2 = pairwise_sum64(&chi) / dof as f64;
    let ata: Vec<Vec<f64>> = aw.iter().map(|a| aw.iter().map(|b| ddot(a, b)).collect()).collect();
    let cov = inverse(&ata).map(|m| m.into_iter().map(|r| r.into_iter().map(|v| v * chi2.max(1.0)).collect()).collect());
    (sol, cov)
}

/// `_aberration_decomposition` about the centre of the frame; `None` under twenty stars.
fn pattern(s: &Stars, w: usize, h: usize) -> Option<Pattern> {
    let st = shapes(s);
    let good: Vec<usize> = (0..s.len()).filter(|&i| st.sigma_e[i].is_finite() && st.sigma_e[i] > 0.0).collect();
    let n = good.len();
    if n < 20 {
        return None;
    }
    let (x, y) = (pick(&s.x, &good), pick(&s.y, &good));
    let (e1, e2) = (pick(&st.e1, &good), pick(&st.e2, &good));
    let wt = inverse_variance(&pick(&st.sigma_e, &good));
    let (fw, fh) = (w as f64, h as f64);
    let (cx, cy) = (fw / 2.0, fh / 2.0);
    let rmax = cx.max(fw - cx).hypot(cy.max(fh - cy));
    let (dx, dy): (Vec<f64>, Vec<f64>) = x.iter().zip(&y).map(|(x, y)| (x - cx, y - cy)).unzip();
    let u: Vec<f64> = (0..n)
        .map(|i| {
            let r = dx[i].hypot(dy[i]) / rmax.max(1e-9);
            r * r
        })
        .collect();
    let (mut plus, mut cross) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let phi = dy[i].atan2(dx[i]);
        let (c2, s2) = ((2.0 * phi).cos(), (2.0 * phi).sin());
        plus.push(-(e1[i] * c2 + e2[i] * s2));
        cross.push(-(e2[i] * c2 - e1[i] * s2));
    }
    let mut p = Pattern { n_used: n, ..Pattern::default() };
    let sw = pairwise_sum64(&wt);
    let mean_se = |v: &[f64]| if sw <= 0.0 { (0.0, f64::INFINITY) } else { (sum2(&wt, v) / sw, 1.0 / sw.sqrt()) };
    let ((m1, se1), (m2, se2)) = (mean_se(&e1), mean_se(&e2));
    let use_ = se1.hypot(se2) / 2.0f64.sqrt();
    p.uniform_e = m1.hypot(m2);
    p.uniform_angle_deg = axis_degrees(0.5 * m2.atan2(m1));
    p.uniform_sig = if use_ > 0.0 { p.uniform_e / use_ } else { 0.0 };
    let ones = vec![1.0; n];
    let radial = |val: &[f64]| {
        let (sol, cov) = weighted_fit(&[ones.clone(), u.clone()], val, &wt);
        let se = cov.map_or(f64::INFINITY, |c| (c[0][0] + 2.0 * c[0][1] + c[1][1]).max(0.0).sqrt());
        let corner = sol[0] + sol[1];
        (corner, sol[0], if se > 0.0 && se.is_finite() { corner.abs() / se } else { 0.0 })
    };
    (p.radial_corner, p.radial_centre, p.radial_sig) = radial(&plus);
    (p.cross_corner, _, p.cross_sig) = radial(&cross);
    let emag: Vec<f64> = e1.iter().zip(&e2).map(|(a, b)| a.hypot(*b)).collect();
    let nx: Vec<f64> = dx.iter().map(|d| d / (fw / 2.0).max(1e-9)).collect();
    let ny: Vec<f64> = dy.iter().map(|d| d / (fh / 2.0).max(1e-9)).collect();
    if let (sol, Some(c)) = weighted_fit(&[ones, nx, ny], &emag, &wt) {
        p.asymmetry = sol[1].hypot(sol[2]);
        p.asymmetry_angle_deg = sol[2].atan2(sol[1]).to_degrees().rem_euclid(360.0);
        let se = (c[1][1] + c[2][2]).max(0.0).sqrt();
        p.asymmetry_sig = if se > 0.0 { p.asymmetry / se } else { 0.0 };
    }
    Some(p)
}

// ---------------------------------------------------------------------------------------------
// The defocus
// ---------------------------------------------------------------------------------------------

/// The tilt of the sensor and the curvature of the field, fitted together.
#[derive(Debug, Clone, Copy)]
pub struct Defocus {
    /// The width at best focus, microns.
    pub fwhm0_um: f64,
    /// The tilt plane in microns from the centre to the edge of the frame.
    pub p: f64,
    pub q: f64,
    pub pq_cov: Option<[[f64; 2]; 2]>,
    /// Corner to opposite corner.
    pub tilt_um: f64,
    pub tilt_se: f64,
    pub tilt_angle_deg: f64,
    pub tilt_sig: f64,
    /// Centre to corner.
    pub curvature_um: f64,
    pub curvature_se: f64,
    pub curvature_sig: f64,
    pub r_um: f64,
    pub n_used: usize,
    pub rms_um: f64,
    pub f_number: f64,
}

/// `_fit_defocus_model` about the centre of the frame.
pub fn fit_defocus(x: &[f64], y: &[f64], fwhm_um: &[f64], f_number: f64, w: usize, h: usize) -> Option<Defocus> {
    const SIGMA_CLIP: f64 = 3.0;
    let n = x.len();
    if n < 20 {
        return None;
    }
    let (fw, fh) = (w as f64, h as f64);
    let (cx, cy) = (fw / 2.0, fh / 2.0);
    let xn: Vec<f64> = x.iter().map(|x| (x - cx) / (fw / 2.0).max(1e-9)).collect();
    let yn: Vec<f64> = y.iter().map(|y| (y - cy) / (fh / 2.0).max(1e-9)).collect();
    let rmax = cx.max(fw - cx).hypot(cy.max(fh - cy));
    let u: Vec<f64> = (0..n)
        .map(|i| {
            let r = (x[i] - cx).hypot(y[i] - cy) / rmax.max(1e-9);
            r * r
        })
        .collect();
    let f = fwhm_um;
    let model = |c: &[f64], i: usize| {
        let dz = c[1] * xn[i] + c[2] * yn[i] + c[3] + c[4] * u[i];
        let blur = dz / f_number;
        (c[0] * c[0] + blur * blur).max(1e-12).sqrt()
    };
    let f0 = percentile(f, 10.0).max(1e-3);
    let hi = percentile(f, 90.0);
    let k = (f_number * (hi * hi - f0 * f0).max(0.0).sqrt()).max(1.0);
    let d = k / 1.414;
    let seeds = [
        [f0, 0.0, 0.0, 0.0, k],
        [f0, k, 0.0, 0.0, 0.0],
        [f0, 0.0, k, 0.0, 0.0],
        [f0, d, d, 0.0, 0.0],
        [f0, d, -d, 0.0, 0.0],
        [f0, k / 2.0, k / 2.0, 0.0, k / 2.0],
        [f0, 0.0, 0.0, k, 0.0],
    ];
    type Solved = (Vec<f64>, Vec<f64>, Vec<f64>);
    let solve = |seed: &[f64], idx: &[usize]| -> Solved {
        crate::minpack::least_squares_lm(
            |c, out| {
                for (o, &i) in out.iter_mut().zip(idx) {
                    *o = model(c, i) - f[i];
                }
            },
            seed,
            idx.len(),
            4000,
        )
    };
    let all: Vec<usize> = (0..n).collect();
    // tilt and curvature sit in separate minima: every hypothesis is started from
    let tried: Vec<Solved> = crate::par::collect(seeds.len(), |s| solve(&seeds[s], &all));
    let mut best: Option<(f64, Solved)> = None;
    for t in tried {
        let cost = 0.5 * ddot(&t.1, &t.1);
        if best.as_ref().is_none_or(|(c, _)| cost < *c) {
            best = Some((cost, t));
        }
    }
    let (_, mut res) = best?;
    let mut idx = all;
    for _ in 0..3 {
        if idx.len() < 12 {
            break;
        }
        let rr: Vec<f64> = (0..n).map(|i| model(&res.0, i) - f[i]).collect();
        let sd = std(&pick(&rr, &idx));
        if !sd.is_finite() || sd <= 0.0 {
            break;
        }
        let new: Vec<usize> = (0..n).filter(|&i| rr[i].abs() < SIGMA_CLIP * sd).collect();
        if new.len() == idx.len() || new.len() < 12 {
            break;
        }
        idx = new;
        res = solve(&res.0.clone(), &idx);
    }
    let c = &res.0;
    let n_used = idx.len();
    let (mut se, mut pq_cov) = ([f64::NAN; 5], None);
    let jt: Vec<Vec<f64>> = (0..5).map(|j| (0..n_used).map(|i| res.2[i * 5 + j]).collect()).collect();
    let jtj: Vec<Vec<f64>> = jt.iter().map(|a| jt.iter().map(|b| ddot(a, b)).collect()).collect();
    if let Some(inv) = inverse(&jtj) {
        let sq: Vec<f64> = res.1.iter().map(|v| v * v).collect();
        let s2 = pairwise_sum64(&sq) / (n_used.saturating_sub(5)).max(1) as f64;
        for (i, s) in se.iter_mut().enumerate() {
            *s = (inv[i][i] * s2).max(0.0).sqrt();
        }
        let block = [[inv[1][1] * s2, inv[1][2] * s2], [inv[2][1] * s2, inv[2][2] * s2]];
        if block.iter().flatten().all(|v| v.is_finite()) {
            pq_cov = Some(block);
        }
    }
    let (p, q, kappa) = (c[1], c[2], c[4]);
    // a plane over a rectangle reaches its extremes at the corners
    let tilt = 2.0 * (p.abs() + q.abs());
    let tilt_se = if se[1].is_finite() && se[2].is_finite() {
        let cpq = pq_cov.map_or(0.0, |c: [[f64; 2]; 2]| c[0][1]);
        let sign = if (p >= 0.0) == (q >= 0.0) { 1.0 } else { -1.0 };
        2.0 * (se[1] * se[1] + se[2] * se[2] + 2.0 * sign * cpq).max(0.0).sqrt()
    } else {
        f64::NAN
    };
    let sq: Vec<f64> = idx
        .iter()
        .map(|&i| {
            let r = model(c, i) - f[i];
            r * r
        })
        .collect();
    Some(Defocus {
        fwhm0_um: c[0].abs(),
        p,
        q,
        pq_cov,
        tilt_um: tilt,
        tilt_se,
        tilt_angle_deg: q.atan2(p).to_degrees().rem_euclid(360.0),
        tilt_sig: if tilt_se.is_finite() && tilt_se > 0.0 { tilt / tilt_se } else { 0.0 },
        curvature_um: kappa.abs(),
        curvature_se: se[4],
        curvature_sig: if se[4].is_finite() && se[4] > 0.0 { kappa.abs() / se[4] } else { 0.0 },
        r_um: c[3],
        n_used,
        rms_um: mean(&sq).sqrt(),
        f_number,
    })
}

/// How much a finding matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Major,
    Minor,
    Ok,
}

/// One line of the diagnosis.
#[derive(Debug, Clone)]
pub struct Finding {
    pub severity: Severity,
    pub headline: String,
    /// The sentences of the explanation.
    pub detail: Vec<String>,
}

/// What the stars say of the optics.
#[derive(Debug, Clone, Default)]
pub struct Diagnosis {
    pub defocus: Option<Defocus>,
    pub pattern: Option<Pattern>,
    pub findings: Vec<Finding>,
}

/// The share of the width a defocus of `dz` microns adds to `f0`.
pub fn blur_penalty(f0: f64, dz: f64, f_number: f64) -> f64 {
    if f0 <= 0.0 {
        return 0.0;
    }
    let b = dz / f_number;
    ((f0 * f0 + b * b).sqrt() - f0) / f0
}

/// `diagnose_optics`.
pub fn diagnose(s: &Stars, w: usize, h: usize, pixel_um: f64, focal_mm: f64, aperture_mm: f64) -> Diagnosis {
    const MIN_SIG: f64 = 3.0;
    let mut out = Diagnosis::default();
    let finding = |severity, headline: String, detail: Vec<String>| Finding { severity, headline, detail };
    if s.len() < 20 {
        out.findings.push(finding(
            Severity::Ok,
            "Not enough stars to diagnose".into(),
            vec!["At least 20 well-measured stars are needed to separate tilt from field curvature.".into()],
        ));
        return out;
    }
    let f_number = focal_mm / aperture_mm.max(1e-9);
    out.defocus = fit_defocus(&s.x, &s.y, &s.fwhm_um(pixel_um), f_number, w, h);
    out.pattern = pattern(s, w, h);
    let Some(d) = out.defocus else {
        out.findings.push(finding(
            Severity::Ok,
            "Defocus model did not converge".into(),
            vec!["Tilt and curvature could not be separated on this frame.".into()],
        ));
        return out;
    };
    let pat = out.pattern;
    let f0 = d.fwhm0_um;
    let severity = |pen: f64, sig: f64| {
        if sig < MIN_SIG {
            Severity::Ok
        } else if pen > 0.15 {
            Severity::Major
        } else if pen > 0.05 {
            Severity::Minor
        } else {
            Severity::Ok
        }
    };
    let (tilt_pen, curv_pen) = (blur_penalty(f0, d.tilt_um / 2.0, f_number), blur_penalty(f0, d.curvature_um, f_number));
    // tilt
    let sev = severity(tilt_pen, d.tilt_sig);
    if sev == Severity::Ok {
        out.findings.push(finding(
            sev,
            "Sensor tilt: not significant".into(),
            vec![
                format!(
                    "Corner to corner tilt defocus {:.1} um ({:.1} sigma), worth about {:.0} per cent on FWHM at the edge.",
                    d.tilt_um,
                    d.tilt_sig,
                    100.0 * tilt_pen
                ),
                "Nothing to chase.".into(),
            ],
        ));
    } else {
        let corroborated = pat.is_some_and(|p| p.asymmetry_sig >= MIN_SIG);
        out.findings.push(finding(
            sev,
            format!("Sensor tilt: {:.1} um corner to corner", d.tilt_um),
            vec![
                format!(
                    "Defocus runs {:.1} +/- {:.1} um across the frame ({:.1} sigma), steepest towards {:.0} degrees.",
                    d.tilt_um, d.tilt_se, d.tilt_sig, d.tilt_angle_deg
                ),
                format!("That costs roughly {:.0} per cent on FWHM at the worst edge.", 100.0 * tilt_pen),
                if corroborated {
                    "The ellipticity field is one-sided in the same sense, which corroborates it.".into()
                } else {
                    "The ellipticity field does not show a matching one-sided pattern, so treat this as provisional.".into()
                },
                format!("A shim of about {:.0} um on the high side is the scale of correction implied.", d.tilt_um / 2.0),
            ],
        ));
    }
    // field curvature and backfocus
    let sev = severity(curv_pen, d.curvature_sig);
    let rsig = pat.map_or(0.0, |p| p.radial_sig);
    if sev == Severity::Ok {
        out.findings.push(finding(
            sev,
            "Field curvature / backfocus: not significant".into(),
            vec![
                format!("Centre-to-corner defocus {:.1} um ({:.1} sigma).", d.curvature_um, d.curvature_sig),
                "Spacing looks right.".into(),
            ],
        ));
    } else {
        let mut detail = vec![format!(
            "Corners sit {:.1} +/- {:.1} um from the focus of the centre ({:.1} sigma), about {:.0} per cent on FWHM in the corners.",
            d.curvature_um,
            d.curvature_se,
            d.curvature_sig,
            100.0 * curv_pen
        )];
        detail.push(match pat {
            Some(p) if rsig >= MIN_SIG && p.radial_corner > 0.0 => format!(
                "Corner stars are coherently elongated tangentially ({rsig:.1} sigma), which points at corrector spacing rather than plain field curvature."
            ),
            Some(_) if rsig >= MIN_SIG => format!(
                "Corner stars are coherently elongated radially ({rsig:.1} sigma), which points at corrector spacing rather than plain field curvature."
            ),
            _ => "Corner stars are not coherently elongated, so this reads as pure field curvature: the corners are simply out of focus."
                .into(),
        });
        detail.push(
            "How much spacer that is depends on your corrector, so change it a millimetre either way and measure again: the number above is what should come down."
                .into(),
        );
        out.findings.push(finding(sev, format!("Backfocus / field curvature: {:.1} um", d.curvature_um), detail));
    }
    if let Some(p) = pat {
        // trailing
        if p.uniform_sig >= MIN_SIG && p.uniform_e > 0.05 {
            out.findings.push(finding(
                if p.uniform_e > 0.15 { Severity::Major } else { Severity::Minor },
                format!("Uniform elongation: {:.3} at {:.0} degrees", p.uniform_e, p.uniform_angle_deg),
                vec![
                    format!(
                        "Every star is elongated the same way ({:.1} sigma), which is not an optical fault: it is tracking, guiding, flexure or wind.",
                        p.uniform_sig
                    ),
                    "No amount of shimming or spacing will change it.".into(),
                ],
            ));
        }
        // is the pattern about the centre of the frame
        if p.cross_sig >= MIN_SIG && p.cross_sig > 1.5 * rsig.max(1e-9) {
            out.findings.push(finding(
                Severity::Minor,
                "Aberration pattern is not centred on the frame".into(),
                vec![
                    format!(
                        "The 45 degree (cross) component is stronger than the radial one ({:.1} sigma against {:.1} sigma).",
                        p.cross_sig, rsig
                    ),
                    "The optical axis is probably not at the frame centre (a decentred corrector, a cropped or offset sensor), so the curvature number above is measured about the wrong point and is an underestimate."
                        .into(),
                ],
            ));
        }
    }
    if out.findings.iter().all(|f| f.severity == Severity::Ok) {
        out.findings.insert(
            0,
            finding(
                Severity::Ok,
                "Optics look clean".into(),
                vec![format!("Baseline FWHM {:.1} um with no significant tilt, curvature or trailing across {} stars.", f0, d.n_used)],
            ),
        );
    }
    out.findings.sort_by_key(|f| f.severity);
    out
}

// ---------------------------------------------------------------------------------------------
// The maps
// ---------------------------------------------------------------------------------------------

/// `_coverage_mask`: the region inside the convex hull of the stars, on a coarse grid.
fn coverage(x: &[f64], y: &[f64], w: usize, h: usize) -> Vec<bool> {
    let full = vec![true; w * h];
    if x.len() < 4 {
        return full;
    }
    let hull = convex_hull(x, y);
    if hull.len() < 3 {
        return full;
    }
    let (ch, cw) = (128.min(h).max(2), 128.min(w).max(2));
    let (gy, gx) = (linspace(h as f64 - 1.0, ch), linspace(w as f64 - 1.0, cw));
    let mut small = Vec::with_capacity(cw * ch);
    for &y in &gy {
        for &x in &gx {
            small.push(inside(&hull, x, y));
        }
    }
    if !small.iter().any(|v| *v) {
        return full;
    }
    let (ax, ay) = (zoom_axis(cw, w, false), zoom_axis(ch, h, false));
    crate::par::collect(w * h, |i| small[ay[i / w].0 * cw + ax[i % w].0])
}

/// Andrew's monotone chain, counter clockwise.
fn convex_hull(x: &[f64], y: &[f64]) -> Vec<(f64, f64)> {
    let mut p: Vec<(f64, f64)> = x.iter().copied().zip(y.iter().copied()).collect();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let half = |points: &mut dyn Iterator<Item = (f64, f64)>| {
        let mut hull: Vec<(f64, f64)> = Vec::new();
        for q in points {
            while hull.len() >= 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], q) <= 0.0 {
                hull.pop();
            }
            hull.push(q);
        }
        hull.pop();
        hull
    };
    let mut hull = half(&mut p.iter().copied());
    hull.extend(half(&mut p.iter().rev().copied()));
    hull
}

fn inside(hull: &[(f64, f64)], x: f64, y: f64) -> bool {
    (0..hull.len()).all(|i| {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.0
    })
}

/// `_soft_coverage`: one inside the hull and up to `margin` pixels outside, fading to a floor.
fn soft_coverage(cov: &[bool], w: usize, h: usize, margin: f64) -> Vec<f32> {
    if cov.iter().all(|c| *c) || !cov.iter().any(|c| *c) {
        return vec![1.0; w * h];
    }
    let m = margin.max(0.0);
    if m <= 0.0 {
        return cov.iter().map(|c| if *c { 1.0 } else { 0.0 }).collect();
    }
    let out: Vec<bool> = cov.iter().map(|c| !c).collect();
    let d = astrot_cv::distance::distance_transform_l2_precise(&out, w, h);
    let (m32, den, gain) = (m as f32, m.max(1.0) as f32, (1.0 - COVER_OUTSIDE) as f32);
    crate::par::collect(w * h, |i| {
        let t = ((d[i] - m32) / den).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        1.0 - gain * t
    })
}

/// `_conf_ramp`: a smooth step from `lo` to `hi`.
fn ramp(v: f32, lo: f64, hi: f64) -> f32 {
    let t = ((v - lo as f32) / ((hi - lo) as f32)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `_confidence_surface`.
fn confidence(n: usize, emag: Option<&[f32]>, fwhm_px: Option<&[f32]>, cover: &[f32]) -> Vec<f32> {
    crate::par::collect(n, |i| {
        let mut c = 1.0f32;
        if let Some(e) = emag {
            c *= ramp(e[i].abs(), 0.0, MIN_ABS_ELONG);
        }
        if let Some(f) = fwhm_px {
            c *= ramp(f[i], MIN_FWHM_PX, MIN_FWHM_PX + 0.5);
        }
        c.clamp(CONF_FLOOR as f32, 1.0) * cover[i]
    })
}

/// `_normalize_for_display`: the surface on `[0, 1]` and the range that gave it.
fn normalize(surf: &[f32], mask: &[bool]) -> (Vec<f32>, (f64, f64)) {
    let any = mask.iter().any(|m| *m);
    let mut sel: Vec<f32> = surf.iter().zip(mask).filter(|(v, m)| (**m || !any) && v.is_finite()).map(|(v, _)| *v).collect();
    if sel.is_empty() {
        return (vec![0.0; surf.len()], (0.0, 0.0));
    }
    let mut lo = f64::from(percentile_f32(&mut sel, 0.5));
    let mut hi = f64::from(percentile_f32(&mut sel, 99.5));
    if hi <= lo {
        let (min_v, max_v) = sel.iter().copied().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        lo = f64::from(min_v);
        hi = f64::from(max_v);
    }
    if hi <= lo {
        return (vec![0.0; surf.len()], (lo, hi));
    }
    let (l, span) = (lo as f32, (hi - lo) as f32);
    (crate::par::collect(surf.len(), |i| ((surf[i] - l) / span).clamp(0.0, 1.0)), (lo, hi))
}

/// One map of the focal plane: on `[0, 1]`, the range of its values and how much to believe it.
#[derive(Debug)]
pub struct Map {
    pub norm: Vec<f32>,
    pub range: (f64, f64),
    pub confidence: Vec<f32>,
}

/// The focal plane of a frame.
#[derive(Debug)]
pub struct FocalPlane {
    pub fwhm: Map,
    pub ellipticity: Map,
    /// The orientation with its own map, or the stars that carry an axis and their typical error.
    pub orientation: Result<(Orientation, Map), (usize, f64)>,
    /// The share of the frame inside the hull of the stars.
    pub coverage: f64,
}

/// `analyze_focal_plane`, from the stars of the frame.
pub fn focal_plane(s: &Stars, w: usize, h: usize, pixel_um: f64) -> FocalPlane {
    const DEG: usize = 3;
    const COARSE: usize = 128;
    let n = w * h;
    let cover = coverage(&s.x, &s.y, w, h);
    let mut deg = DEG;
    while deg > 1 && s.len() < (deg + 1) * (deg + 2) / 2 {
        deg -= 1;
    }
    let (sol, exps) = fit_2d_poly(&s.x, &s.y, &s.fwhm_um(pixel_um), deg, 3.0, 3);
    let fwhm = eval_poly(&sol, &exps, w, h, COARSE);
    let ell: Vec<f64> = s.a.iter().zip(&s.b).map(|(a, b)| 1.0 - (b / a)).collect();
    let (ell_surf, _) = kernel_field(&s.x, &s.y, &ell, &vec![0.0; ell.len()], &vec![1.0; ell.len()], w, h);
    let ori = orientation(s, w, h);
    let (fwhm_norm, fwhm_range) = normalize(&fwhm, &cover);
    let (ell_norm, ell_range) = normalize(&ell_surf, &cover);
    let ps = if pixel_um > 0.0 { pixel_um as f32 } else { 1.0 };
    let margin = 0.5 * ((h as f64 * w as f64) / (s.len() as f64).max(1.0)).sqrt();
    let fwhm_px: Vec<f32> = crate::par::collect(n, |i| fwhm[i] / ps);
    let soft = soft_coverage(&cover, w, h, margin);
    let orientation = ori.map(|o| {
        let (half, pi) = ((std::f64::consts::PI / 2.0) as f32, std::f64::consts::PI as f32);
        let norm = crate::par::collect(n, |i| (o.theta[i] + half) / pi);
        let conf = confidence(n, Some(&o.emag), Some(&fwhm_px), &soft);
        let range = o.theta_range;
        (o, Map { norm, range, confidence: conf })
    });
    FocalPlane {
        fwhm: Map { norm: fwhm_norm, range: fwhm_range, confidence: confidence(n, None, None, &soft) },
        ellipticity: Map { norm: ell_norm, range: ell_range, confidence: confidence(n, None, Some(&fwhm_px), &soft) },
        orientation,
        coverage: cover.iter().filter(|c| **c).count() as f64 / n.max(1) as f64,
    }
}

/// The colours of a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    Viridis,
    Magma,
    Hue,
    Gray,
}

impl Palette {
    /// The colour of a value on `[0, 1]`, dimmed by its confidence.
    pub fn colour(self, v: f32, conf: f32) -> [u8; 3] {
        let i = ((v * 256.0) as i64).clamp(0, 255) as usize;
        let c = conf.clamp(0.0, 1.0);
        let rgb = match self {
            Palette::Viridis => crate::focal_plane_lut::VIRIDIS[i],
            Palette::Magma => crate::focal_plane_lut::MAGMA[i],
            Palette::Hue => crate::focal_plane_lut::HSV[i],
            Palette::Gray => [(v.clamp(0.0, 1.0) * 255.0) as u8; 3],
        };
        rgb.map(|b| (f32::from(b) * c) as u8)
    }
}

/// The corners of the tilt plane against the centre, with their errors: top left, top right,
/// bottom left, bottom right.
pub fn corners(d: &Defocus, w: usize, h: usize) -> [(f64, Option<f64>); 4] {
    let (hw, hh) = ((w as f64 / 2.0).max(1e-9), (h as f64 / 2.0).max(1e-9));
    let (p, q) = (d.p / hw, d.q / hh);
    let cov = d.pq_cov.map(|c| [c[0][0] / hw / hw, c[0][1] / hw / hh, c[1][1] / hh / hh]);
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    [(-cx, -cy), (cx, -cy), (-cx, cy), (cx, cy)].map(|(dx, dy)| {
        let se = cov.map(|c| (dx * dx * c[0] + dy * dy * c[2] + 2.0 * dx * dy * c[1]).max(0.0).sqrt());
        (p * dx + q * dy, se)
    })
}

/// The tilt plane over the frame, on `[0, 1]`.
pub fn tilt_plane(d: &Defocus, w: usize, h: usize) -> Vec<f32> {
    let (p, q) = (d.p / (w as f64 / 2.0).max(1e-9), d.q / (h as f64 / 2.0).max(1e-9));
    let mut plane = eval_poly(&[p, q, d.r_um], &[(1, 0), (0, 1), (0, 0)], w, h, 64);
    let (min_v, max_v) = plane.iter().copied().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let (lo, hi) = (f64::from(min_v), f64::from(max_v));
    if hi > lo {
        let (l, s) = (lo as f32, (hi - lo) as f32);
        crate::parx::each_mut(&mut plane[..], |v| *v = (*v - l) / s);
        plane
    } else {
        vec![0.0; w * h]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stars on a lattice, round, with the widths of a defocus `p xn + q yn + kappa u`.
    fn field(w: usize, h: usize, p: f64, q: f64, kappa: f64, f_number: f64) -> Stars {
        let mut found = Vec::new();
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        for j in 0..24 {
            for i in 0..24 {
                let x = (i as f64 + 0.5) * w as f64 / 24.0;
                let y = (j as f64 + 0.5) * h as f64 / 24.0;
                let (xn, yn) = ((x - cx) / cx, (y - cy) / cy);
                let u = ((x - cx).hypot(y - cy) / cx.hypot(cy)).powi(2);
                let dz = p * xn + q * yn + kappa * u;
                // a ripple of two per cent stands for the noise
                let f = (9.0 + (dz / f_number).powi(2)).sqrt() * (1.0 + 0.02 * ((i * 7 + j * 13) as f64).sin());
                let s = (f / fwhm_factor()) as f32;
                found.push(Detection { x, y, a: s, b: s, theta: 0.0, flux: 10.0, peak: 0.1, npix: 20, flag: 0 });
            }
        }
        select(&found, 1e-3, 5.0, None)
    }

    #[test]
    fn tilt_and_curvature_are_told_apart() {
        let s = field(1000, 800, 25.0, -10.0, 0.0, 5.0);
        let d = fit_defocus(&s.x, &s.y, &s.fwhm_um(1.0), 5.0, 1000, 800).expect("the fit");
        assert!((d.tilt_um - 70.0).abs() < 4.0, "{}", d.tilt_um);
        assert!(d.curvature_um < 6.0, "{}", d.curvature_um);
        let s = field(1000, 800, 0.0, 0.0, 30.0, 5.0);
        let d = fit_defocus(&s.x, &s.y, &s.fwhm_um(1.0), 5.0, 1000, 800).expect("the fit");
        assert!((d.curvature_um - 30.0).abs() < 6.0, "{}", d.curvature_um);
        assert!(d.tilt_um < 12.0, "{}", d.tilt_um);
    }

    #[test]
    fn the_diagnosis_names_the_tilt_first() {
        let s = field(1000, 800, 30.0, 0.0, 0.0, 5.0);
        let d = diagnose(&s, 1000, 800, 1.0, 500.0, 100.0);
        assert!(d.findings[0].headline.starts_with("Sensor tilt:"), "{:?}", d.findings);
        assert_eq!(d.findings[0].severity, Severity::Major);
        let few = Stars::default();
        assert_eq!(diagnose(&few, 10, 10, 1.0, 1.0, 1.0).findings[0].headline, "Not enough stars to diagnose");
    }

    #[test]
    fn the_corners_of_the_plane_are_opposite() {
        let s = field(400, 300, 20.0, 5.0, 0.0, 5.0);
        let d = fit_defocus(&s.x, &s.y, &s.fwhm_um(1.0), 5.0, 400, 300).expect("the fit");
        let c = corners(&d, 400, 300);
        assert!((c[0].0 + c[3].0).abs() < 1e-9 && (c[1].0 + c[2].0).abs() < 1e-9);
        let span = c.iter().map(|v| v.0).fold(f64::NEG_INFINITY, f64::max) - c.iter().map(|v| v.0).fold(f64::INFINITY, f64::min);
        assert!((span - d.tilt_um).abs() < 1e-9);
        let plane = tilt_plane(&d, 400, 300);
        assert!(plane.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn the_maps_cover_the_frame() {
        let s = field(200, 160, 5.0, 0.0, 5.0, 5.0);
        let m = focal_plane(&s, 200, 160, 1.0);
        assert_eq!(m.fwhm.norm.len(), 200 * 160);
        assert!(m.fwhm.range.1 > m.fwhm.range.0);
        assert!(m.coverage > 0.8 && m.coverage < 1.0, "{}", m.coverage);
        let (o, map) = m.orientation.expect("the orientation");
        assert!(o.emag.iter().all(|e| e.abs() < 1e-6), "round stars have no axis");
        assert!(map.confidence.iter().all(|c| *c <= CONF_FLOOR as f32));
    }

    #[test]
    fn undersampled_and_flagged_detections_are_counted() {
        let d = Detection { x: 1.0, y: 1.0, a: 2.0, b: 1.5, theta: 0.0, flux: 1.0, peak: 0.5, npix: 20, flag: 0 };
        let found = [d, Detection { flag: 1, ..d }, Detection { npix: 3, ..d }, Detection { b: 0.5, ..d }, Detection { peak: 1.0, ..d }];
        let s = select(&found, 0.1, 5.0, Some(0.99));
        assert_eq!(s.attrition, Attrition { raw: 5, flag: 1, area: 1, shape: 0, undersampled: 2, kept: 1 });
    }

    #[test]
    fn lstsq_solves_a_line() {
        let x: Vec<f64> = (0..20).map(f64::from).collect();
        let y: Vec<f64> = x.iter().map(|v| 3.0 * v - 2.0).collect();
        let s = lstsq(&[vec![1.0; 20], x], &y);
        assert!((s[0] + 2.0).abs() < 1e-12 && (s[1] - 3.0).abs() < 1e-12, "{s:?}");
    }
}
