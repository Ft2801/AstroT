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
// This file reimplements the behaviour of the elliptical isophote analysis of
// photutils (hosted at https://github.com/astropy/photutils), which is licensed
// under a 3-clause BSD licence.  Original copyright (C) 2011-2026 the photutils
// developers.  No source code of that package is copied here: the algorithm of
// `photutils.isophote` (Busko 1996, ASPC 101, 139, and Jedrzejewski 1987) was
// written again for AstroT from its documented behaviour, and its numbers were
// compared against version 3.1.1.  Reimplemented by Ft2801 in 2026.
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};

/// Convergence criterion of the reference: the largest harmonic amplitude must fall below
/// this fraction of the rms residual of the harmonic fit.
pub const CONVERGENCE: f64 = 0.05;
/// Minimum number of iterations of a fit.
pub const MINIT: i32 = 10;
/// Maximum number of iterations of a fit.
pub const MAXIT: i32 = 50;
/// Accepted fraction of flagged sample points.
pub const FFLAG: f64 = 0.7;
/// Accepted relative error of the local radial gradient.
pub const MAXGERR: f64 = 0.5;
/// Largest ellipticity the correctors allow.
pub const MAX_EPS: f64 = 0.95;
/// Smallest ellipticity the fitter allows (a circle is never fitted).
pub const MIN_EPS: f64 = 0.05;

/// Geometry of one ellipse of the fit, in the coordinates of the image given to the fitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EllipseGeometry {
    /// Centre column.
    pub x0: f64,
    /// Centre row.
    pub y0: f64,
    /// Semimajor axis in pixels.
    pub sma: f64,
    /// Ellipticity, `1 - b / a`.
    pub eps: f64,
    /// Position angle of the semimajor axis, radians, measured from the positive x axis
    /// towards the positive y axis (the stored row order).
    pub pa: f64,
    /// Step of the semimajor axis, relative unless `linear_growth` is set.
    pub astep: f64,
    /// Step in pixels instead of a relative fraction.
    pub linear_growth: bool,
}

impl EllipseGeometry {
    /// A geometry with the default relative step of the reference.
    pub fn new(x0: f64, y0: f64, sma: f64, eps: f64, pa: f64) -> Self {
        Self { x0, y0, sma, eps, pa, astep: 0.1, linear_growth: false }
    }

    /// Polar radius of the ellipse at the given polar angle.
    pub fn radius(&self, angle: f64) -> f64 {
        let q = 1.0 - self.eps;
        self.sma * q / ((q * angle.cos()).powi(2) + angle.sin().powi(2)).sqrt()
    }

    /// Semimajor axes of the two ellipses that bound the annulus sampled at this `sma`.
    pub fn bounding_ellipses(&self) -> (f64, f64) {
        if self.linear_growth {
            (self.sma - self.astep / 2.0, self.sma + self.astep / 2.0)
        } else {
            (self.sma * (1.0 - self.astep / 2.0), self.sma * (1.0 + self.astep / 2.0))
        }
    }

    /// Width of the sector, clamped between 0.05 and 0.2 radians and made so that sectors
    /// keep a roughly constant area along the path.
    pub fn sector_angular_width(&self) -> f64 {
        let (a1, a2) = self.bounding_ellipses();
        let inner = (a2 - a1).min(3.0);
        if self.sma > 0.0 { (inner / self.sma).clamp(0.05, 0.2) } else { 0.05 }
    }

    /// Polar radius where the walk along the path starts.
    pub fn initial_polar_radius(&self) -> f64 {
        self.radius(self.sector_angular_width() / 2.0)
    }

    /// Polar radius and angle of an image coordinate, with the position angle removed and
    /// the angle brought into `0 .. 2 pi`.
    pub fn to_polar(&self, x: f64, y: f64) -> (f64, f64) {
        let x1 = x - self.x0;
        let y1 = y - self.y0;
        let r2 = x1 * x1 + y1 * y1;
        let (radius, mut angle) = if r2 > 0.0 {
            let r = r2.sqrt();
            (r, (y1.abs() / r).asin())
        } else {
            (0.0, 1.0)
        };
        if x1 >= 0.0 && y1 < 0.0 {
            angle = 2.0 * std::f64::consts::PI - angle;
        } else if x1 < 0.0 && y1 >= 0.0 {
            angle = std::f64::consts::PI - angle;
        } else if x1 < 0.0 && y1 < 0.0 {
            angle += std::f64::consts::PI;
        }
        let pa1 = if self.pa < 0.0 { self.pa + 2.0 * std::f64::consts::PI } else { self.pa };
        angle -= pa1;
        if angle < 0.0 {
            angle += 2.0 * std::f64::consts::PI;
        }
        (radius, angle)
    }

    /// Semimajor axis after one growth (or shrink) step.
    pub fn update_sma(&self, step: f64) -> f64 {
        if self.linear_growth { self.sma + step } else { self.sma * (1.0 + step) }
    }

    /// Semimajor axis and step that start the inward half of the run.
    pub fn reset_sma(&self, step: f64) -> (f64, f64) {
        if self.linear_growth { (self.sma - step, -step) } else { (self.sma / (1.0 + step), 1.0 / (1.0 + step) - 1.0) }
    }
}

/// One plane of the frame with an optional mask, in the coordinates of the fitter.
#[derive(Debug)]
pub struct IsoPlane<'a> {
    /// Pixel values, row major.
    pub data: &'a [f32],
    /// Width in pixels.
    pub w: usize,
    /// Height in pixels.
    pub h: usize,
    /// Masked pixels, `true` where the reference would mask the sample.
    pub mask: Option<&'a [bool]>,
}

impl<'a> IsoPlane<'a> {
    /// A plane without a mask.
    pub fn new(data: &'a [f32], w: usize, h: usize) -> Self {
        Self { data, w, h, mask: None }
    }

    fn at(&self, x: usize, y: usize) -> Option<f64> {
        let i = y.checked_mul(self.w)?.checked_add(x)?;
        if let Some(m) = self.mask {
            if *m.get(i)? {
                return None;
            }
        }
        Some(f64::from(*self.data.get(i)?))
    }
}

/// The intensities sampled along one elliptical path.
#[derive(Clone, Debug)]
pub struct EllipseSample {
    /// Geometry the path was sampled with.
    pub geometry: EllipseGeometry,
    /// Polar angles of the sampled points.
    pub angles: Vec<f64>,
    /// Polar radii of the sampled points.
    pub radii: Vec<f64>,
    /// Intensities of the sampled points.
    pub intensities: Vec<f64>,
    /// Mean area of a sector of this path.
    pub sector_area: f64,
    /// Points the walk asked for.
    pub total_points: usize,
    /// Points that fell inside the frame and outside the mask.
    pub actual_points: usize,
    /// Mean intensity of the sample.
    pub mean: f64,
    /// Local radial gradient of the intensity, `None` while no update has run.
    pub gradient: Option<f64>,
    /// Error of the gradient, when it could be measured.
    pub gradient_err: Option<f64>,
    /// Relative error of the gradient.
    pub gradient_rel_err: Option<f64>,
}

/// Sample the plane along the path of `geometry` with the bilinear integrator.
///
/// The walk starts at the polar radius of the sector half width and advances by `1 / r`
/// radians (at most half a radian) until it passes a full turn plus 0.05 radians. Every
/// point is read with a bilinear interpolation of the four pixels around it; a point whose
/// pixels leave the frame, or that falls on a masked pixel, is dropped.
pub fn extract(plane: &IsoPlane<'_>, geometry: &EllipseGeometry, sclip: f64, n_clip: i32) -> EllipseSample {
    let mut angles = Vec::new();
    let mut radii = Vec::new();
    let mut intensities = Vec::new();
    let mut total = 0usize;
    let mut phi = geometry.sector_angular_width() / 2.0;
    let mut radius = geometry.initial_polar_radius();
    let limit = std::f64::consts::TAU + 0.05;
    let imax = plane.w.saturating_sub(2);
    let jmax = plane.h.saturating_sub(2);
    while phi <= limit {
        // Bilinear integrator of the reference: `int(x)` truncates towards zero.
        let x_ = radius * (phi + geometry.pa).cos() + geometry.x0;
        let y_ = radius * (phi + geometry.pa).sin() + geometry.y0;
        let i = x_ as i64;
        let j = y_ as i64;
        let fx = x_ - i as f64;
        let fy = y_ - j as f64;
        if i >= 0 && j >= 0 && (i as usize) <= imax && (j as usize) <= jmax {
            let (iu, ju) = (i as usize, j as usize);
            if let (Some(a), Some(b), Some(c), Some(d)) =
                (plane.at(iu, ju), plane.at(iu + 1, ju), plane.at(iu, ju + 1), plane.at(iu + 1, ju + 1))
            {
                let qx = 1.0 - fx;
                let qy = 1.0 - fy;
                let sample = a * qx * qy + c * qx * fy + b * fx * qy + d * fy * fx;
                angles.push(phi);
                radii.push(radius);
                intensities.push(sample);
            }
        }
        total += 1;
        let step = (1.0 / radius).min(0.5);
        phi += step;
        radius = geometry.radius(phi);
    }
    // The sector area of the bilinear integrator is the constant 2.0.
    let sector_area = 2.0;
    let (angles, radii, intensities) = sigma_clip(angles, radii, intensities, sclip, n_clip);
    let actual = angles.len();
    let mean = if actual > 0 { intensities.iter().sum::<f64>() / actual as f64 } else { f64::NAN };
    EllipseSample {
        geometry: *geometry,
        angles,
        radii,
        intensities,
        sector_area,
        total_points: total,
        actual_points: actual,
        mean,
        gradient: None,
        gradient_err: None,
        gradient_rel_err: None,
    }
}

/// The gradient of a sample, NaN when it has none.
pub fn gradient_of(sample: &EllipseSample) -> f64 {
    sample.gradient.unwrap_or(f64::NAN)
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 }
}

/// Population standard deviation, the one the reference uses everywhere (`np.std`).
fn std_dev(v: &[f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let m = mean(v);
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

fn sigma_clip(angles: Vec<f64>, radii: Vec<f64>, intensities: Vec<f64>, sclip: f64, n_clip: i32) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut a = angles;
    let mut r = radii;
    let mut i = intensities;
    for _ in 0..n_clip.max(0) {
        if i.is_empty() {
            break;
        }
        let m = mean(&i);
        let s = std_dev(&i);
        let lower = m - sclip * s;
        let upper = m + sclip * s;
        let mut na = Vec::with_capacity(a.len());
        let mut nr = Vec::with_capacity(r.len());
        let mut ni = Vec::with_capacity(i.len());
        for k in 0..i.len() {
            if lower <= i[k] && i[k] < upper {
                na.push(a[k]);
                nr.push(r[k]);
                ni.push(i[k]);
            }
        }
        a = na;
        r = nr;
        i = ni;
    }
    (a, r, i)
}

impl EllipseSample {
    /// Intensity, gradient and the derived errors of the sample.
    ///
    /// The gradient comes from a second sample taken at `(1 + step) * sma`: when the two
    /// means are almost equal (or the gradient is positive, which a galaxy never is), the
    /// sample is taken at twice the step, and when even that fails the previous gradient,
    /// slightly shallower, is kept.
    pub fn update(&mut self, plane: &IsoPlane<'_>, fixed: [bool; 4], sclip: f64, n_clip: i32) {
        let _ = fixed;
        if self.intensities.is_empty() {
            self.mean = f64::NAN;
            self.gradient = None;
            self.gradient_err = None;
            self.gradient_rel_err = None;
            return;
        }
        let step = self.geometry.astep;
        let (mut gradient, mut gradient_err) = self.measure_gradient(plane, step, sclip, n_clip);
        if !(gradient.is_finite() && gradient_err.is_finite()) {
            self.gradient = None;
            self.gradient_err = None;
            self.gradient_rel_err = None;
            return;
        }
        // The reference keeps the gradient of the previous update and starts from it when
        // it is available, so the acceptance test below depends on the history of the sample.
        let previous = match self.gradient {
            Some(g) if g != 0.0 => g,
            _ => gradient + gradient_err,
        };
        if gradient >= previous / 3.0 || gradient >= 0.0 {
            let (g, e) = self.measure_gradient(plane, 2.0 * step, sclip, n_clip);
            if g.is_finite() && e.is_finite() {
                gradient = g;
                gradient_err = e;
            }
        }
        if gradient >= previous / 3.0 || gradient >= 0.0 {
            gradient = previous * 0.8;
            self.gradient = Some(gradient);
            self.gradient_err = None;
            self.gradient_rel_err = None;
            return;
        }
        self.gradient = Some(gradient);
        self.gradient_err = Some(gradient_err);
        self.gradient_rel_err = if gradient < 0.0 { Some(gradient_err / gradient.abs()) } else { None };
    }

    fn measure_gradient(&self, plane: &IsoPlane<'_>, step: f64, sclip: f64, n_clip: i32) -> (f64, f64) {
        let mut g = self.geometry;
        g.sma = (1.0 + step) * self.geometry.sma;
        let other = extract(plane, &g, sclip, n_clip);
        if other.intensities.is_empty() {
            return (f64::NAN, f64::NAN);
        }
        let mean_g = other.mean;
        let gradient = (mean_g - self.mean) / self.geometry.sma / step;
        let sigma = std_dev(&self.intensities);
        let sigma_g = std_dev(&other.intensities);
        let err = ((sigma.powi(2) / self.intensities.len() as f64 + sigma_g.powi(2) / other.intensities.len() as f64).sqrt())
            / self.geometry.sma
            / step;
        (gradient, err)
    }
}

/// The five coefficients of the fit of the first and second harmonics, with the inverse of
/// the normal matrix used for the covariance of the parameters.
fn harmonic_fit(phi: &[f64], intensities: &[f64]) -> Option<([f64; 5], [[f64; 5]; 5])> {
    let mut normal = [[0.0f64; 5]; 5];
    let mut rhs = [0.0f64; 5];
    for (p, &y) in phi.iter().zip(intensities.iter()) {
        let basis = [1.0, p.sin(), p.cos(), (2.0 * p).sin(), (2.0 * p).cos()];
        for i in 0..5 {
            rhs[i] += basis[i] * y;
            for j in 0..5 {
                normal[i][j] += basis[i] * basis[j];
            }
        }
    }
    let inverse = invert(normal)?;
    let mut coeffs = [0.0f64; 5];
    crate::parx::each_mut_enum(&mut coeffs[..5], |i, coeffs_at| {
        (*coeffs_at) = (0..5).map(|j| inverse[i][j] * rhs[j]).sum();
    });
    Some((coeffs, inverse))
}

/// Fit of one upper harmonic `y0 + a sin(n phi) + b cos(n phi)`.
fn upper_harmonic_fit(phi: &[f64], intensities: &[f64], order: f64) -> Option<([f64; 3], [[f64; 3]; 3])> {
    let mut normal = [[0.0f64; 3]; 3];
    let mut rhs = [0.0f64; 3];
    for (p, &y) in phi.iter().zip(intensities.iter()) {
        let basis = [1.0, (order * p).sin(), (order * p).cos()];
        for i in 0..3 {
            rhs[i] += basis[i] * y;
            for j in 0..3 {
                normal[i][j] += basis[i] * basis[j];
            }
        }
    }
    let inverse = invert3(normal)?;
    let mut coeffs = [0.0f64; 3];
    crate::parx::each_mut_enum(&mut coeffs[..3], |i, coeffs_at| {
        (*coeffs_at) = (0..3).map(|j| inverse[i][j] * rhs[j]).sum();
    });
    Some((coeffs, inverse))
}

fn harmonic_value(phi: f64, c: &[f64; 5]) -> f64 {
    c[0] + c[1] * phi.sin() + c[2] * phi.cos() + c[3] * (2.0 * phi).sin() + c[4] * (2.0 * phi).cos()
}

/// Inverse of a 5 by 5 matrix, by Gauss-Jordan elimination with partial pivoting.
fn invert(mut a: [[f64; 5]; 5]) -> Option<[[f64; 5]; 5]> {
    let mut inv = [[0.0f64; 5]; 5];
    crate::parx::each_mut_enum(&mut (inv)[..], |i, row| {
        row[i] = 1.0;
    });
    for col in 0..5 {
        let mut pivot = col;
        for r in col + 1..5 {
            if a[r][col].abs() > a[pivot][col].abs() {
                pivot = r;
            }
        }
        if a[pivot][col].abs() <= 0.0 {
            return None;
        }
        a.swap(col, pivot);
        inv.swap(col, pivot);
        let d = a[col][col];
        for k in 0..5 {
            a[col][k] /= d;
            inv[col][k] /= d;
        }
        for r in 0..5 {
            if r == col {
                continue;
            }
            let f = a[r][col];
            if f != 0.0 {
                for k in 0..5 {
                    a[r][k] -= f * a[col][k];
                    inv[r][k] -= f * inv[col][k];
                }
            }
        }
    }
    Some(inv)
}

/// Inverse of a 3 by 3 matrix.
fn invert3(mut a: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let mut inv = [[0.0f64; 3]; 3];
    crate::parx::each_mut_enum(&mut (inv)[..], |i, row| {
        row[i] = 1.0;
    });
    for col in 0..3 {
        let mut pivot = col;
        for r in col + 1..3 {
            if a[r][col].abs() > a[pivot][col].abs() {
                pivot = r;
            }
        }
        if a[pivot][col].abs() <= 0.0 {
            return None;
        }
        a.swap(col, pivot);
        inv.swap(col, pivot);
        let d = a[col][col];
        for k in 0..3 {
            a[col][k] /= d;
            inv[col][k] /= d;
        }
        for r in 0..3 {
            if r == col {
                continue;
            }
            let f = a[r][col];
            if f != 0.0 {
                for k in 0..3 {
                    a[r][k] -= f * a[col][k];
                    inv[r][k] -= f * inv[col][k];
                }
            }
        }
    }
    Some(inv)
}

/// One fitted isophote, the row of the table the reference returns.
#[derive(Clone, Debug)]
pub struct Isophote {
    /// Geometry of the fitted ellipse.
    pub geometry: EllipseGeometry,
    /// Mean intensity along the path.
    pub intens: f64,
    /// Standard deviation of the intensity along the path.
    pub rms: f64,
    /// Error of the mean intensity.
    pub int_err: f64,
    /// Local radial gradient of the intensity.
    pub grad: f64,
    /// Error of the gradient.
    pub grad_err: Option<f64>,
    /// Relative error of the gradient.
    pub grad_rel_err: Option<f64>,
    /// Mean sector area.
    pub sarea: f64,
    /// Points that were sampled.
    pub n_data: usize,
    /// Points that were flagged out.
    pub n_flag: usize,
    /// Error of the centre column.
    pub x0_err: f64,
    /// Error of the centre row.
    pub y0_err: f64,
    /// Error of the position angle.
    pub pa_err: f64,
    /// Error of the ellipticity.
    pub eps_err: f64,
    /// Third harmonic sine amplitude.
    pub a3: f64,
    /// Third harmonic cosine amplitude.
    pub b3: f64,
    /// Fourth harmonic sine amplitude.
    pub a4: f64,
    /// Fourth harmonic cosine amplitude.
    pub b4: f64,
    /// The sample the row was built from.
    pub sample: EllipseSample,
    /// Iterations the fit ran.
    pub n_iter: i32,
    /// Whether the fit produced a usable row.
    pub valid: bool,
    /// Stop code of the reference: 0 converged, 1 too many flagged points, 2 iteration
    /// budget spent, 3 singular fit, 4 non iterative, 5 diverged, -1 internal.
    pub stop_code: i32,
}

impl Isophote {
    /// Semimajor axis of the row.
    pub fn sma(&self) -> f64 {
        self.geometry.sma
    }
}

/// Options of the fit, the named parameters of the reference.
#[derive(Clone, Copy, Debug)]
pub struct FitOptions {
    /// Convergence criterion.
    pub conver: f64,
    /// Minimum iterations.
    pub minit: i32,
    /// Maximum iterations.
    pub maxit: i32,
    /// Accepted fraction of flagged points.
    pub fflag: f64,
    /// Accepted relative error of the gradient.
    pub maxgerr: f64,
    /// Sigma of the clipping of the samples, 0 disables it.
    pub sclip: f64,
    /// Iterations of the clipping.
    pub n_clip: i32,
    /// Hold the centre fixed.
    pub fix_center: bool,
    /// Hold the position angle fixed.
    pub fix_pa: bool,
    /// Hold the ellipticity fixed.
    pub fix_eps: bool,
}

impl Default for FitOptions {
    fn default() -> Self {
        Self {
            conver: CONVERGENCE,
            minit: MINIT,
            maxit: MAXIT,
            fflag: FFLAG,
            maxgerr: MAXGERR,
            sclip: 3.0,
            n_clip: 0,
            fix_center: false,
            fix_pa: false,
            fix_eps: false,
        }
    }
}

impl FitOptions {
    fn fixed(&self) -> [bool; 4] {
        [self.fix_center, self.fix_center, self.fix_pa, self.fix_eps]
    }
}

fn build_isophote(sample: EllipseSample, n_iter: i32, valid: bool, stop_code: i32) -> Isophote {
    let mut iso = Isophote {
        geometry: sample.geometry,
        intens: sample.mean,
        rms: f64::NAN,
        int_err: f64::NAN,
        grad: gradient_of(&sample),
        grad_err: sample.gradient_err,
        grad_rel_err: sample.gradient_rel_err,
        sarea: sample.sector_area,
        n_data: sample.actual_points,
        n_flag: sample.total_points.saturating_sub(sample.actual_points),
        x0_err: 0.0,
        y0_err: 0.0,
        pa_err: 0.0,
        eps_err: 0.0,
        a3: 0.0,
        b3: 0.0,
        a4: 0.0,
        b4: 0.0,
        sample,
        n_iter,
        valid,
        stop_code,
    };
    if iso.geometry.sma <= 0.0 || iso.n_data == 0 {
        return iso;
    }
    iso.rms = std_dev(&iso.sample.intensities);
    iso.int_err = iso.rms / (iso.n_data as f64).sqrt();
    iso.compute_errors();
    let (a3, b3) = iso.deviations(3.0);
    let (a4, b4) = iso.deviations(4.0);
    iso.a3 = a3;
    iso.b3 = b3;
    iso.a4 = a4;
    iso.b4 = b4;
    iso
}

impl Isophote {
    /// Errors of the geometry, from the covariance of the first and second harmonics.
    fn compute_errors(&mut self) {
        let Some((coeffs, cov)) = harmonic_fit(&self.sample.angles, &self.sample.intensities) else {
            return;
        };
        let residual: Vec<f64> =
            self.sample.angles.iter().zip(self.sample.intensities.iter()).map(|(&p, &y)| y - harmonic_value(p, &coeffs)).collect();
        let n = residual.len() as f64;
        if n <= 5.0 {
            return;
        }
        let m = mean(&residual);
        let var_residual = residual.iter().map(|r| (r - m).powi(2)).sum::<f64>() / n;
        let mut err = [0.0f64; 5];
        crate::parx::each_mut_enum(&mut err[..5], |i, err_at| {
            (*err_at) = (cov[i][i] * var_residual).max(0.0).sqrt();
        });
        let eps = self.geometry.eps;
        let pa = self.geometry.pa;
        let grad = self.grad;
        if grad == 0.0 || !grad.is_finite() {
            return;
        }
        let ea = (err[2] / grad).abs();
        let eb = (err[1] * (1.0 - eps) / grad).abs();
        self.x0_err = ((ea * pa.cos()).powi(2) + (eb * pa.sin()).powi(2)).sqrt();
        self.y0_err = ((ea * pa.sin()).powi(2) + (eb * pa.cos()).powi(2)).sqrt();
        self.eps_err = (2.0 * err[4] * (1.0 - eps) / self.geometry.sma / grad).abs();
        self.pa_err = if eps.abs() > f64::EPSILON {
            (2.0 * err[3] * (1.0 - eps) / self.geometry.sma / grad / (1.0 - (1.0 - eps).powi(2))).abs()
        } else {
            0.0
        };
    }

    /// Amplitudes of the third or fourth harmonic, scaled by the semimajor axis and the
    /// gradient so that boxy and disky isophotes show as negative and positive `b4`.
    fn deviations(&self, order: f64) -> (f64, f64) {
        let Some((coeffs, _)) = upper_harmonic_fit(&self.sample.angles, &self.sample.intensities, order) else {
            return (0.0, 0.0);
        };
        let g = self.grad.abs();
        if g == 0.0 {
            return (0.0, 0.0);
        }
        (coeffs[1] / self.geometry.sma / g, coeffs[2] / self.geometry.sma / g)
    }
}

/// Fit one isophote at the given semimajor axis, used by the differential check.
pub fn fit_one_probe(plane: &IsoPlane<'_>, geometry: EllipseGeometry, opts: &FitOptions, minit: i32) -> Isophote {
    fit_one(plane, geometry, opts, minit, false)
}

/// Fit one isophote, the body of the iteration of the reference.
fn fit_one(plane: &IsoPlane<'_>, geometry: EllipseGeometry, opts: &FitOptions, minit: i32, going_inwards: bool) -> Isophote {
    let frame = (plane.w, plane.h);
    let fixed = opts.fixed();
    let mut geometry = geometry;
    let mut lexceed = false;
    let mut min_amp = f64::INFINITY;
    let mut min_sample: Option<EllipseSample> = None;
    let mut i = 0;
    let mut sample = extract(plane, &geometry, opts.sclip, opts.n_clip);
    while i < opts.maxit {
        sample.update(plane, fixed, opts.sclip, opts.n_clip);
        if sample.intensities.is_empty() {
            return build_isophote(sample, i + 1, false, 3);
        }
        let Some((coeffs, _)) = harmonic_fit(&sample.angles, &sample.intensities) else {
            return build_isophote(sample, i + 1, false, 3);
        };
        // Masked coefficients carry the fixed parameters and cannot drive a correction.
        let mut best: Option<(usize, f64)> = None;
        for k in 0..4 {
            if fixed[k] {
                continue;
            }
            let v = coeffs[k + 1];
            if best.is_none_or(|(_, b)| v.abs() > b) {
                best = Some((k, v.abs()));
            }
        }
        let (index, amplitude) = best.unwrap_or((0, 0.0));
        let largest = if best.is_some() { coeffs[index + 1] } else { coeffs[1] };
        if amplitude < min_amp {
            min_amp = amplitude;
            min_sample = Some(sample.clone());
        }
        let residual: Vec<f64> =
            sample.angles.iter().zip(sample.intensities.iter()).map(|(&p, &y)| y - harmonic_value(p, &coeffs)).collect();
        if opts.conver * sample.sector_area * std_dev(&residual) > largest.abs() && i >= minit - 1 {
            return build_isophote(sample, i + 1, true, 0);
        }
        if (sample.actual_points as f64) < sample.total_points as f64 * opts.fflag {
            let mut best_sample = min_sample.unwrap_or(sample);
            best_sample.update(plane, fixed, opts.sclip, opts.n_clip);
            return build_isophote(best_sample, i + 1, true, 1);
        }
        let g = gradient_of(&sample);
        let mut proceed = g != 0.0 && g.is_finite();
        if proceed {
            geometry = correct(&sample, index, largest);
            let mut next = extract(plane, &geometry, opts.sclip, opts.n_clip);
            next.update(plane, fixed, opts.sclip, opts.n_clip);
            let (go, exceeded) = check_conditions(&next, frame, opts.maxgerr, going_inwards, lexceed);
            proceed = go;
            lexceed = exceeded;
            if !proceed {
                return build_isophote(next, i + 1, true, -1);
            }
            sample = next;
            i += 1;
            continue;
        }
        sample.update(plane, fixed, opts.sclip, opts.n_clip);
        return build_isophote(sample, i + 1, true, -1);
    }
    let mut best_sample = min_sample.unwrap_or_else(|| extract(plane, &geometry, opts.sclip, opts.n_clip));
    best_sample.update(plane, fixed, opts.sclip, opts.n_clip);
    build_isophote(best_sample, opts.maxit, true, 2)
}

/// The four correctors of the reference, chosen by the largest harmonic.
fn correct(sample: &EllipseSample, index: usize, harmonic: f64) -> EllipseGeometry {
    let mut g = sample.geometry;
    let gradient = gradient_of(sample);
    match index {
        0 => {
            let aux = -harmonic * (1.0 - g.eps) / gradient;
            g.x0 += -aux * g.pa.sin();
            g.y0 += aux * g.pa.cos();
        }
        1 => {
            let aux = -harmonic / gradient;
            g.x0 += aux * g.pa.cos();
            g.y0 += aux * g.pa.sin();
        }
        2 => {
            let correction = harmonic * 2.0 * (1.0 - g.eps) / g.sma / gradient / ((1.0 - g.eps).powi(2) - 1.0);
            g.pa = (g.pa + correction) % std::f64::consts::PI;
        }
        _ => {
            let correction = harmonic * 2.0 * (1.0 - g.eps) / g.sma / gradient;
            g.eps = (g.eps - correction).min(MAX_EPS);
        }
    }
    g
}

/// The stopping tests that a divergent geometry triggers.
fn check_conditions(sample: &EllipseSample, frame: (usize, usize), maxgerr: f64, going_inwards: bool, lexceed: bool) -> (bool, bool) {
    let mut proceed = true;
    let mut exceeded = lexceed;
    match (sample.gradient_err, sample.gradient_rel_err) {
        (Some(err), Some(rel)) if err != 0.0 && rel != 0.0 => {
            if !going_inwards && (rel > maxgerr || gradient_of(sample) >= 0.0) {
                if lexceed {
                    proceed = false;
                } else {
                    exceeded = true;
                }
            }
        }
        _ => proceed = false,
    }
    let g = sample.geometry;
    if g.eps > MAX_EPS {
        proceed = false;
    }
    if g.x0 < 1.0 || g.x0 > frame.0 as f64 || g.y0 < 1.0 || g.y0 > frame.1 as f64 {
        proceed = false;
    }
    if g.eps < 0.0 {
        // A round isophote was crossed: keep the fit going with the sign flipped.
        let mut fixed = sample.clone();
        fixed.geometry.eps = (-g.eps).min(MAX_EPS);
        if fixed.geometry.pa < std::f64::consts::FRAC_PI_2 {
            fixed.geometry.pa += std::f64::consts::FRAC_PI_2;
        } else {
            fixed.geometry.pa -= std::f64::consts::FRAC_PI_2;
        }
        return (proceed, exceeded);
    }
    (proceed, exceeded)
}

/// Fit the isophotes of a plane, the `fit_image` of the reference.
///
/// The ellipses grow outwards from the starting semimajor axis until the gradient fails or
/// the maximum is reached, then shrink inwards towards the centre, and the whole list is
/// sorted by semimajor axis. A start at zero samples the central pixel alone.
pub fn fit_image(
    plane: &IsoPlane<'_>,
    start: EllipseGeometry,
    minsma: f64,
    maxsma: Option<f64>,
    step: f64,
    opts: &FitOptions,
) -> Vec<Isophote> {
    // The step of the walk is the plain `astep` of the starting geometry; the step of the
    // semimajor axis growth is the one passed here, and the two never mix.
    let astep = start.astep;
    let _ = (astep, step);
    let mut out: Vec<Isophote> = Vec::new();
    let mut geometry = start;
    let mut first = true;
    let mut noiter = false;
    loop {
        let minit = if first { 2 * opts.minit } else { opts.minit };
        first = false;
        let iso = if noiter {
            let mut sample = extract(plane, &geometry, opts.sclip, opts.n_clip);
            sample.update(plane, opts.fixed(), opts.sclip, opts.n_clip);
            build_isophote(sample, 0, true, 4)
        } else {
            fit_one(plane, geometry, opts, minit, false)
        };
        let stop = iso.stop_code;
        let valid = iso.valid;
        if valid {
            out.push(iso);
        }
        if stop < 0 || stop == 1 {
            if out.len() == 1 {
                return Vec::new();
            }
            let last = out.pop();
            if let Some(mut bad) = last {
                if let Some(reference) = out.last() {
                    fix_geometry(&mut bad.geometry, reference.geometry);
                    bad.sample = extract(plane, &bad.geometry, opts.sclip, opts.n_clip);
                    bad.sample.update(plane, opts.fixed(), opts.sclip, opts.n_clip);
                }
                let code = if bad.stop_code < 0 { 5 } else { bad.stop_code };
                out.push(build_isophote(bad.sample, bad.n_iter, bad.valid, code));
            }
            let last = out.last();
            let last_code = last.map(|r| r.stop_code).unwrap_or(0);
            let prev_code = if out.len() > 1 { out[out.len() - 2].stop_code } else { 0 };
            if out.len() > 2 && ((last_code == 5 && prev_code == 5) || last_code == 1) {
                let last_sma = last.map(|r| r.sma()).unwrap_or(0.0);
                match maxsma {
                    Some(m) if m > last_sma => noiter = true,
                    // No maximum requested: stop growing and go inwards.
                    _ => break,
                }
            }
        }
        let Some(last) = out.last() else { return out };
        geometry = last.geometry;
        let next = geometry.update_sma(step);
        geometry.sma = next;
        if let Some(m) = maxsma {
            if next >= m {
                break;
            }
        }
        if next > (plane.w.max(plane.h) as f64) * 4.0 {
            break;
        }
    }
    let Some(first_geometry) = out.first().map(|r| r.geometry) else { return out };
    let (mut sma, step) = first_geometry.reset_sma(step);
    let mut geo = first_geometry;
    geo.sma = sma;
    loop {
        let iso = fit_one(plane, geo, opts, opts.minit, true);
        let stop = iso.stop_code;
        if iso.valid {
            out.push(iso);
        }
        if stop < 0 {
            if let Some(mut bad) = out.pop() {
                let reference = out.last().map(|r| r.geometry).unwrap_or(first_geometry);
                fix_geometry(&mut bad.geometry, reference);
                bad.sample = extract(plane, &bad.geometry, opts.sclip, opts.n_clip);
                bad.sample.update(plane, opts.fixed(), opts.sclip, opts.n_clip);
                out.push(build_isophote(bad.sample, bad.n_iter, bad.valid, 5));
            }
        }
        if stop == 3 {
            break;
        }
        let Some(last) = out.last() else { break };
        geo = last.geometry;
        let next = geo.update_sma(step);
        geo.sma = next;
        if next >= sma {
            // The reference cannot make progress either: stop instead of spinning.
            break;
        }
        sma = next;
        if sma <= minsma.max(0.5) {
            break;
        }
    }
    if minsma == 0.0 {
        out.push(central_row(plane, geo, opts));
    }
    crate::parx::sort_stable(&mut out[..], |a, b| crate::parx::cmp_nan_last(a.geometry.sma, b.geometry.sma));
    out
}

/// A cubic least squares spline through the rows, the `LSQUnivariateSpline` of the model.
///
/// The knot vector is the one `scipy.interpolate.LSQUnivariateSpline` builds for order three
/// and the interior knots of the caller: the first and the last abscissa repeated four times
/// and the interior knots in between. With as many coefficients as data points the least
/// squares system is square and the spline interpolates the rows.
#[derive(Debug)]
pub struct Spline {
    knots: Vec<f64>,
    coeffs: Vec<f64>,
    order: usize,
}

impl Spline {
    /// Fit the spline of `x` and `y` with the given interior knots.
    pub fn fit(x: &[f64], y: &[f64], interior: &[f64]) -> Option<Self> {
        const ORDER: usize = 3;
        let n = x.len();
        if n < ORDER + 2 || y.len() != n {
            return None;
        }
        let mut knots = Vec::with_capacity(interior.len() + 2 * (ORDER + 1));
        knots.extend(std::iter::repeat_n(x[0], ORDER + 1));
        knots.extend_from_slice(interior);
        knots.extend(std::iter::repeat_n(x[n - 1], ORDER + 1));
        let n_coef = knots.len() - ORDER - 1;
        let mut a = vec![vec![0.0f64; n_coef]; n];
        let last = x[n - 1];
        let span = (last - x[0]).abs() * 1e-12;
        for (row, &xi) in x.iter().enumerate() {
            // The basis is half open, so the last abscissa is read just below the last knot,
            // which is the interval `splev` uses for it as well.
            let xs = if xi >= last { last - span } else { xi };
            let basis = bspline_basis(xs, &knots, ORDER);
            a[row][..basis.len()].copy_from_slice(&basis);
        }
        let mut rhs = y.to_vec();
        if !solve_in_place(&mut a, &mut rhs) {
            return None;
        }
        Some(Self { knots, coeffs: rhs, order: ORDER })
    }

    /// Value of the spline at `x`, extrapolating linearly outside the knots like the
    /// reference does.
    pub fn eval(&self, x: f64) -> f64 {
        let k = self.order;
        let n_coef = self.coeffs.len();
        let last_knot = self.knots[self.knots.len() - 1];
        let first_knot = self.knots[0];
        if x <= first_knot {
            return self.eval_inside(first_knot + 1e-12);
        }
        if x >= last_knot {
            return self.eval_inside(last_knot - 1e-12);
        }
        let mut span = k;
        for j in k..n_coef {
            if x >= self.knots[j] && x < self.knots[j + 1] {
                span = j;
                break;
            }
        }
        de_boor(x, span, &self.knots, &self.coeffs, k)
    }

    fn eval_inside(&self, x: f64) -> f64 {
        let k = self.order;
        let n_coef = self.coeffs.len();
        let mut span = k;
        for j in k..n_coef {
            if x >= self.knots[j] && x < self.knots[j + 1] {
                span = j;
                break;
            }
        }
        de_boor(x, span, &self.knots, &self.coeffs, k)
    }
}

fn de_boor(x: f64, _span: usize, knots: &[f64], coeffs: &[f64], k: usize) -> f64 {
    let basis = bspline_basis(x, knots, k);
    basis.iter().zip(coeffs.iter()).map(|(b, c)| b * c).sum()
}

/// Values of the `n_coef` B-splines of `knots` at `x`, by the Cox-de Boor recursion.
fn bspline_basis(x: f64, knots: &[f64], k: usize) -> Vec<f64> {
    let n_coef = knots.len() - k - 1;
    let largest = knots.len().saturating_sub(1);
    let mut level = vec![0.0f64; largest];
    crate::parx::each_mut_enum(&mut level[..largest], |i, level_at| {
        if x >= knots[i] && x < knots[i + 1] {
            (*level_at) = 1.0;
        }
    });
    for order in 1..=k {
        let mut next = vec![0.0f64; largest.saturating_sub(order)];
        for i in 0..next.len() {
            let mut value = 0.0;
            let left = knots[i + order] - knots[i];
            if left != 0.0 {
                value += (x - knots[i]) / left * level[i];
            }
            let right = knots[i + order + 1] - knots[i + 1];
            if right != 0.0 {
                value += (knots[i + order + 1] - x) / right * level[i + 1];
            }
            next[i] = value;
        }
        level = next;
    }
    level.resize(n_coef, 0.0);
    level
}

fn solve_in_place(a: &mut [Vec<f64>], b: &mut [f64]) -> bool {
    let n = b.len();
    for col in 0..n {
        let mut pivot = col;
        for r in col + 1..n {
            if a[r][col].abs() > a[pivot][col].abs() {
                pivot = r;
            }
        }
        if a[pivot][col].abs() <= 0.0 {
            return false;
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let d = a[col][col];
        crate::parx::each_mut(&mut (a[col][col..])[..], |value| {
            *value /= d;
        });
        b[col] /= d;
        let pivot_row: Vec<f64> = a[col][col..].to_vec();
        for r in 0..n {
            if r == col {
                continue;
            }
            let f = a[r][col];
            if f != 0.0 {
                crate::parx::each_mut_zip(&mut (a[r][col..])[..], &(pivot_row)[..], |target, source| {
                    *target -= f * source;
                });
                b[r] -= f * b[col];
            }
        }
    }
    true
}

/// Copy the geometry of a good isophote onto a diverged one, as the reference does: the
/// ellipticity, the position angle and the centre move, the semimajor axis stays.
fn fix_geometry(bad: &mut EllipseGeometry, good: EllipseGeometry) {
    bad.eps = good.eps;
    bad.pa = good.pa;
    bad.x0 = good.x0;
    bad.y0 = good.y0;
}

/// The special row at the centre: one bilinear read at the centre, no gradient.
fn central_row(plane: &IsoPlane<'_>, geometry: EllipseGeometry, opts: &FitOptions) -> Isophote {
    let mut g = geometry;
    g.sma = 0.0;
    let x = g.x0;
    let y = g.y0;
    let i = x.floor();
    let j = y.floor();
    let (mut value, mut count) = (0.0f64, 1usize);
    let mut intensities = Vec::new();
    if i >= 0.0 && j >= 0.0 {
        let (iu, ju) = (i as usize, j as usize);
        if iu + 1 < plane.w && ju + 1 < plane.h {
            let fx = x - i;
            let fy = y - j;
            let (qx, qy) = (1.0 - fx, 1.0 - fy);
            if let (Some(a), Some(b), Some(c), Some(d)) =
                (plane.at(iu, ju), plane.at(iu + 1, ju), plane.at(iu, ju + 1), plane.at(iu + 1, ju + 1))
            {
                value = a * qx * qy + c * qx * fy + b * fx * qy + d * fy * fx;
                intensities.push(value);
            }
        }
    }
    if intensities.is_empty() {
        value = 0.0;
        count = 0;
    }
    let sample = EllipseSample {
        geometry: g,
        angles: vec![0.0],
        radii: vec![0.0],
        intensities,
        sector_area: 2.0,
        total_points: count,
        actual_points: count,
        mean: value,
        gradient: None,
        gradient_err: None,
        gradient_rel_err: None,
    };
    let mut iso = build_isophote(sample, 0, true, 4);
    let _ = opts;
    iso.geometry.sma = 0.0;
    iso
}

/// Build the galaxy model from the rows, the `build_ellipse_model` of the reference.
///
/// The intensity, ellipticity, position angle and centre of the rows are splined against
/// the semimajor axis on a grid of 0.1 pixel, and every fine ellipse is stamped on the
/// output with the partial coverage of each of the four pixels it touches, the sums being
/// normalised by the accumulated weight at the end.
pub fn build_model(rows: &[Isophote], w: usize, h: usize, high_harmonics: bool) -> Result<Vec<f32>> {
    if rows.is_empty() {
        return Err(Error::param("isophote", "the fit produced no isophote".to_string()));
    }
    let sma: Vec<f64> = crate::parx::map_collect(rows, |r| r.sma());
    if sma.len() < 8 {
        return Err(Error::param("isophote", "at least eight isophotes are needed to build the model".to_string()));
    }
    let nodes: Vec<f64> = sma[2..sma.len() - 2].to_vec();
    let pick = |f: &dyn Fn(&Isophote) -> f64| -> Vec<f64> { rows.iter().map(f).collect() };
    let intens = pick(&|r| r.intens);
    let eps = pick(&|r| r.geometry.eps);
    let pa = pick(&|r| r.geometry.pa);
    let x0 = pick(&|r| r.geometry.x0);
    let y0 = pick(&|r| r.geometry.y0);
    let grad = pick(&|r| r.grad);
    let spline = |v: &[f64]| -> Result<Spline> {
        Spline::fit(&sma, v, &nodes).ok_or_else(|| Error::param("isophote", "the spline of the model is singular".to_string()))
    };
    let s_intens = spline(&intens)?;
    let s_eps = spline(&eps)?;
    let s_pa = spline(&pa)?;
    let s_x0 = spline(&x0)?;
    let s_y0 = spline(&y0)?;
    let s_grad = spline(&grad)?;
    let (s_a3, s_b3, s_a4, s_b4) = if high_harmonics {
        let a3 = pick(&|r| r.a3);
        let b3 = pick(&|r| r.b3);
        let a4 = pick(&|r| r.a4);
        let b4 = pick(&|r| r.b4);
        (Some(spline(&a3)?), Some(spline(&b3)?), Some(spline(&a4)?), Some(spline(&b4)?))
    } else {
        (None, None, None, None)
    };
    let mut fine = Vec::new();
    let mut s = sma[0];
    while s < sma[sma.len() - 1] {
        fine.push(s);
        s += 0.1;
    }
    if fine.len() < 2 {
        return Err(Error::param("isophote", "the grid of the model is too short".to_string()));
    }
    let mut intens_arr = Vec::with_capacity(fine.len());
    let mut eps_arr = Vec::with_capacity(fine.len());
    let mut pa_arr = Vec::with_capacity(fine.len());
    let mut x0_arr = Vec::with_capacity(fine.len());
    let mut y0_arr = Vec::with_capacity(fine.len());
    let mut a3_arr = Vec::with_capacity(fine.len());
    let mut b3_arr = Vec::with_capacity(fine.len());
    let mut a4_arr = Vec::with_capacity(fine.len());
    let mut b4_arr = Vec::with_capacity(fine.len());
    for &v in &fine {
        intens_arr.push(s_intens.eval(v));
        eps_arr.push(s_eps.eval(v).max(0.0));
        pa_arr.push(s_pa.eval(v));
        x0_arr.push(s_x0.eval(v));
        y0_arr.push(s_y0.eval(v));
        let g = s_grad.eval(v);
        let scale = -g * v;
        a3_arr.push(s_a3.as_ref().map(|sp| sp.eval(v) * scale).unwrap_or(0.0));
        b3_arr.push(s_b3.as_ref().map(|sp| sp.eval(v) * scale).unwrap_or(0.0));
        a4_arr.push(s_a4.as_ref().map(|sp| sp.eval(v) * scale).unwrap_or(0.0));
        b4_arr.push(s_b4.as_ref().map(|sp| sp.eval(v) * scale).unwrap_or(0.0));
    }
    let mut result = vec![0.0f64; w * h];
    let mut weight = vec![0.0f64; w * h];
    let imax = w.saturating_sub(1);
    let jmax = h.saturating_sub(1);
    for index in 1..fine.len() {
        let sma_i = fine[index];
        let q = 1.0 - eps_arr[index];
        let pa_i = pa_arr[index];
        let x0_i = x0_arr[index];
        let y0_i = y0_arr[index];
        let intens0 = intens_arr[index];
        let (a3, b3, a4, b4) = (a3_arr[index], b3_arr[index], a4_arr[index], b4_arr[index]);
        let mut phi = 0.0f64;
        let mut r = sma_i;
        while phi <= std::f64::consts::TAU {
            let x = r * (phi + pa_i).cos() + x0_i;
            let y = r * (phi + pa_i).sin() + y0_i;
            let i = x.floor() as i64;
            let j = y.floor() as i64;
            if i >= -1 && i <= imax as i64 && j >= -1 && j <= jmax as i64 {
                let fx = x - i as f64;
                let fy = y - j as f64;
                let mut intens = intens0;
                if high_harmonics {
                    intens += a3 * (3.0 * phi).sin() + b3 * (3.0 * phi).cos() + a4 * (4.0 * phi).sin() + b4 * (4.0 * phi).cos();
                }
                let one_m_fx = 1.0 - fx;
                let one_m_fy = 1.0 - fy;
                let iu = i as isize;
                let ju = j as isize;
                let mut add = |ii: isize, jj: isize, wt: f64| {
                    if ii >= 0 && jj >= 0 && (ii as usize) < w && (jj as usize) < h {
                        let idx = jj as usize * w + ii as usize;
                        result[idx] += intens * wt;
                        weight[idx] += wt;
                    }
                };
                add(iu, ju, one_m_fx * one_m_fy);
                add(iu + 1, ju, one_m_fy * fx);
                add(iu, ju + 1, one_m_fx * fy);
                add(iu + 1, ju + 1, fy * fx);
            }
            phi = (phi + 0.75 / r).max(0.0);
            r = sma_i * q / ((q * phi.cos()).powi(2) + phi.sin().powi(2)).sqrt();
            if r < 0.5 {
                r = 0.5;
            }
        }
    }
    let mut out = vec![0.0f32; w * h];
    crate::parx::each_mut_enum(&mut out[..w * h], |k, out_at| {
        let wt = if weight[k] <= 0.0 { 1.0 } else { weight[k] };
        (*out_at) = (result[k] / wt) as f32;
    });
    Ok(out)
}

/// The parameters of the isophote command, mirroring the dialog of the reference.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IsoParams {
    /// Centre column.
    pub cx: f64,
    /// Centre row.
    pub cy: f64,
    /// Starting semimajor axis.
    pub sma0: f64,
    /// Starting ellipticity.
    pub eps: f64,
    /// Starting position angle, degrees.
    pub pa_deg: f64,
    /// Smallest semimajor axis.
    pub minsma: f64,
    /// Largest semimajor axis, zero for none.
    pub maxsma: f64,
    /// Relative step.
    pub step: f64,
    /// Sigma of the clipping.
    pub sclip: f64,
    /// Iterations of the clipping.
    pub nclip: i32,
    /// Hold the centre.
    pub fix_center: bool,
    /// Hold the position angle.
    pub fix_pa: bool,
    /// Hold the ellipticity.
    pub fix_eps: bool,
    /// Add the third and fourth harmonics to the model.
    pub high_harm: bool,
    /// Mask a wedge of the frame before fitting.
    pub use_wedge: bool,
    /// Position angle of the wedge, degrees.
    pub wedge_pa: f64,
    /// Full width of the wedge, degrees.
    pub wedge_width: f64,
    /// Downsampling factor of the fit.
    pub downsample: usize,
}

impl Default for IsoParams {
    fn default() -> Self {
        Self {
            cx: 0.0,
            cy: 0.0,
            sma0: 10.0,
            eps: 0.2,
            pa_deg: 0.0,
            minsma: 0.0,
            maxsma: 0.0,
            step: 0.1,
            sclip: 3.0,
            nclip: 0,
            fix_center: false,
            fix_pa: false,
            fix_eps: false,
            high_harm: false,
            use_wedge: false,
            wedge_pa: 0.0,
            wedge_width: 30.0,
            downsample: 1,
        }
    }
}

/// The result of the whole analysis: the rows in the coordinates of the original frame and
/// the model and residual images at the original size.
#[derive(Debug)]
pub struct IsoResult {
    /// The fitted rows.
    pub rows: Vec<Isophote>,
    /// The model image.
    pub model: Vec<f32>,
    /// The residual image, frame minus model.
    pub residual: Vec<f32>,
}

/// Run the whole analysis on one plane: downsample, mask the wedge, fit, build the model and
/// bring everything back to the original size.
pub fn analyse(plane: &IsoPlane<'_>, params: &IsoParams) -> Result<IsoResult> {
    let ds = params.downsample.max(1);
    let (fw, fh) = (plane.w, plane.h);
    let (small, sw, sh) = if ds > 1 { downsample_mean(plane.data, fw, fh, ds) } else { (plane.data.to_vec(), fw, fh) };
    let mask = if params.use_wedge {
        Some(wedge_mask(sw, sh, params.cx / ds as f64, params.cy / ds as f64, params.wedge_pa, params.wedge_width))
    } else {
        None
    };
    let fit_plane = IsoPlane { data: &small, w: sw, h: sh, mask: mask.as_deref() };
    let geometry =
        EllipseGeometry::new(params.cx / ds as f64, params.cy / ds as f64, params.sma0 / ds as f64, params.eps, params.pa_deg.to_radians());
    let step = if ds > 1 { (params.step / ds as f64).max(0.5) } else { params.step };
    let minsma = params.minsma / ds as f64;
    let maxsma = if params.maxsma > 0.0 { Some(params.maxsma / ds as f64) } else { None };
    let opts = FitOptions {
        sclip: params.sclip,
        n_clip: params.nclip,
        fix_center: params.fix_center,
        fix_pa: params.fix_pa,
        fix_eps: params.fix_eps,
        ..FitOptions::default()
    };
    let mut rows = fit_image(&fit_plane, geometry, minsma, maxsma, step, &opts);
    if rows.is_empty() {
        return Err(Error::param("isophote", "no meaningful fit was possible".to_string()));
    }
    let model_small = build_model(&rows, sw, sh, params.high_harm)?;
    let (model, residual) = if ds > 1 {
        let model_full = upsample_nearest(&model_small, sw, sh, ds, fw, fh);
        let mut residual = vec![0.0f32; fw * fh];
        for k in 0..residual.len() {
            residual[k] = plane.data[k] - model_full[k];
        }
        (model_full, residual)
    } else {
        let mut residual = vec![0.0f32; fw * fh];
        for k in 0..residual.len() {
            residual[k] = plane.data[k] - model_small[k];
        }
        (model_small, residual)
    };
    for row in &mut rows {
        if ds > 1 {
            row.geometry.x0 *= ds as f64;
            row.geometry.y0 *= ds as f64;
            row.geometry.sma *= ds as f64;
        }
    }
    Ok(IsoResult { rows, model, residual })
}

fn downsample_mean(data: &[f32], w: usize, h: usize, ds: usize) -> (Vec<f32>, usize, usize) {
    let cw = w / ds;
    let ch = h / ds;
    if cw == 0 || ch == 0 {
        return (data.to_vec(), w, h);
    }
    let mut out = vec![0.0f32; cw * ch];
    crate::parx::chunks_mut_enum(&mut (out)[..], cw, |j, row_out| {
        if j >= ch {
            return;
        }
        for i in 0..cw {
            let mut sum = 0.0f64;
            for dj in 0..ds {
                for di in 0..ds {
                    sum += f64::from(data[(j * ds + dj) * w + i * ds + di]);
                }
            }
            row_out[i] = (sum / (ds * ds) as f64) as f32;
        }
    });
    (out, cw, ch)
}

fn upsample_nearest(small: &[f32], sw: usize, sh: usize, ds: usize, w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |j, row_out| {
        if j >= h {
            return;
        }
        let sj = (j / ds).min(sh.saturating_sub(1));
        for i in 0..w {
            let si = (i / ds).min(sw.saturating_sub(1));
            row_out[i] = small[sj * sw + si];
        }
    });
    out
}

fn wedge_mask(w: usize, h: usize, cx: f64, cy: f64, pa_deg: f64, width_deg: f64) -> Vec<bool> {
    let mut mask = vec![false; w * h];
    let pa = pa_deg.to_radians();
    let half = (width_deg / 2.0).to_radians();
    crate::parx::chunks_mut_enum(&mut (mask)[..], w, |j, row_out| {
        if j >= h {
            return;
        }
        for i in 0..w {
            let ang = (j as f64 - cy).atan2(i as f64 - cx);
            let d = (ang - pa).sin().atan2((ang - pa).cos());
            if d.abs() <= half {
                row_out[i] = true;
            }
        }
    });
    mask
}

/// The rows as CSV, the table the dialog shows and the reference writes.
pub fn table_csv(rows: &[Isophote]) -> String {
    let mut s = String::new();
    s.push_str("sma,intens,eps,pa_deg,x0,y0,grad,stop_code\n");
    for r in rows {
        s.push_str(&format!(
            "{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{}\n",
            r.sma(),
            r.intens,
            r.geometry.eps,
            r.geometry.pa.to_degrees(),
            r.geometry.x0,
            r.geometry.y0,
            r.grad,
            r.stop_code
        ));
    }
    s
}

/// Luminance plane of a frame, the grey the reference analyses.
pub fn grey_plane(image: &Image) -> Vec<f32> {
    let mut out = vec![0.0f32; image.width() * image.height()];
    if image.channels() >= 3 {
        for (k, px) in image.data().chunks_exact(image.channels()).enumerate() {
            out[k] = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
        }
    } else {
        out.copy_from_slice(image.data());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn galaxy_axes(w: usize, h: usize, sx: f64, sy: f64) -> Vec<f32> {
        let mut v = vec![0.0f32; w * h];
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        for j in 0..h {
            for i in 0..w {
                let dx = (i as f64 - cx) / sx;
                let dy = (j as f64 - cy) / sy;
                let r = (dx * dx + dy * dy).sqrt();
                v[j * w + i] = (0.9 * (-r).exp() + 0.01) as f32;
            }
        }
        v
    }

    fn galaxy(w: usize, h: usize) -> Vec<f32> {
        galaxy_axes(w, h, 30.0, 30.0)
    }

    /// The same galaxy with its axes turned by `pa`, so the fitted angle stays away from
    /// the wrap boundary of the corrector.
    fn galaxy_turned(w: usize, h: usize, sx: f64, sy: f64, pa: f64) -> Vec<f32> {
        let mut v = vec![0.0f32; w * h];
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        for j in 0..h {
            for i in 0..w {
                let dx = i as f64 - cx;
                let dy = j as f64 - cy;
                let u = dx * pa.cos() + dy * pa.sin();
                let w_ = -dx * pa.sin() + dy * pa.cos();
                let r = ((u / sx).powi(2) + (w_ / sy).powi(2)).sqrt();
                v[j * w + i] = (0.9 * (-r).exp() + 0.01) as f32;
            }
        }
        v
    }

    #[test]
    fn the_geometry_reads_a_polar_coordinate_the_reference_way() {
        let g = EllipseGeometry::new(10.0, 12.0, 20.0, 0.5, 0.0);
        let (r, a) = g.to_polar(30.0, 12.0);
        assert!((r - 20.0).abs() < 1e-12, "r={r}");
        assert!(a.abs() < 1e-12, "a={a}");
        // The same point on the minor axis is at the semiminor radius of the ellipse.
        assert!((g.radius(std::f64::consts::FRAC_PI_2) - 10.0).abs() < 1e-12);
    }

    #[test]
    fn the_sector_width_is_clamped_like_the_reference() {
        let g = EllipseGeometry::new(0.0, 0.0, 2.0, 0.2, 0.0);
        assert!((g.sector_angular_width() - 0.1).abs() < 1e-12);
        let g = EllipseGeometry::new(0.0, 0.0, 200.0, 0.2, 0.0);
        assert!((g.sector_angular_width() - 0.05).abs() < 1e-12);
    }

    #[test]
    fn a_round_galaxy_is_fitted_with_a_small_ellipticity() {
        let data = galaxy(120, 120);
        let plane = IsoPlane::new(&data, 120, 120);
        let geom = EllipseGeometry::new(60.0, 60.0, 20.0, 0.1, 0.0);
        let rows = fit_image(&plane, geom, 0.0, Some(45.0), 0.1, &FitOptions::default());
        assert!(rows.len() > 5, "rows={}", rows.len());
        for r in &rows {
            assert!(r.geometry.eps.abs() < 0.2, "eps={} at sma {}", r.geometry.eps, r.sma());
            assert!((r.geometry.x0 - 60.0).abs() < 1.0);
            assert!((r.geometry.y0 - 60.0).abs() < 1.0);
        }
    }

    #[test]
    fn an_elliptical_galaxy_keeps_its_ellipticity_and_angle() {
        let data = galaxy_axes(160, 160, 30.0, 18.0);
        let plane = IsoPlane::new(&data, 160, 160);
        let geom = EllipseGeometry::new(80.0, 80.0, 15.0, 0.4, 0.0);
        let rows = fit_image(&plane, geom, 20.0, Some(50.0), 0.1, &FitOptions { fix_center: true, ..FitOptions::default() });
        assert!(rows.len() > 3);
        for r in rows.iter().filter(|r| r.sma() > 17.0 && r.sma() < 48.0) {
            assert!((r.geometry.eps - 0.4).abs() < 0.12, "eps={} at sma {}", r.geometry.eps, r.sma());
        }
    }

    #[test]
    fn the_intensity_falls_outwards() {
        let data = galaxy(120, 120);
        let plane = IsoPlane::new(&data, 120, 120);
        let rows = fit_image(&plane, EllipseGeometry::new(60.0, 60.0, 10.0, 0.1, 0.0), 0.0, Some(30.0), 0.1, &FitOptions::default());
        let mut previous = f64::INFINITY;
        for r in &rows {
            assert!(r.intens <= previous + 1e-6, "intensity rose at sma {}", r.sma());
            previous = r.intens;
        }
    }

    #[test]
    fn the_model_follows_the_light_of_the_galaxy() {
        let (w, h) = (140usize, 140usize);
        let pa = 0.6;
        let data = galaxy_turned(w, h, 34.0, 15.0, pa);
        let plane = IsoPlane::new(&data, w, h);
        let rows = fit_image(&plane, EllipseGeometry::new(70.0, 70.0, 18.0, 0.5, pa), 3.0, Some(50.0), 0.1, &FitOptions::default());
        let model = build_model(&rows, w, h, false).expect("the model");
        // Every fine ellipse carries the mean intensity along its path, so the model is a
        // smoothed copy of the galaxy: it follows the light to a couple of percent and never
        // leaves the range of the frame.
        let mut diffs: Vec<f32> = Vec::new();
        for j in 0..h {
            for i in 0..w {
                let dx = i as f64 - 70.0;
                let dy = j as f64 - 70.0;
                let u = dx * pa.cos() + dy * pa.sin();
                let v = -dx * pa.sin() + dy * pa.cos();
                let r = ((u / 34.0).powi(2) + (v / 15.0).powi(2)).sqrt();
                if (4.0..40.0).contains(&r) {
                    diffs.push((model[j * w + i] - data[j * w + i]).abs());
                }
            }
        }
        assert!(!diffs.is_empty());
        diffs.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
        let median = diffs[diffs.len() / 2];
        let worst = *diffs.last().expect("a value");
        assert!(median < 0.02, "median={median}");
        assert!(worst < 0.05, "worst={worst}");
        assert!(model.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
    }

    #[test]
    fn the_spline_passes_through_its_nodes() {
        let x: Vec<f64> = (0..20).map(|i| i as f64).collect();
        let y: Vec<f64> = x.iter().map(|v| v * v * 0.01 + 1.0).collect();
        let nodes = x[2..x.len() - 2].to_vec();
        let s = Spline::fit(&x, &y, &nodes).expect("the spline");
        for (i, &xi) in x.iter().enumerate() {
            assert!((s.eval(xi) - y[i]).abs() < 1e-6, "at {xi}: {} vs {}", s.eval(xi), y[i]);
        }
    }

    #[test]
    fn the_table_carries_one_row_per_isophote() {
        let data = galaxy(80, 80);
        let plane = IsoPlane::new(&data, 80, 80);
        let rows = fit_image(&plane, EllipseGeometry::new(40.0, 40.0, 10.0, 0.1, 0.0), 0.0, Some(20.0), 0.1, &FitOptions::default());
        let csv = table_csv(&rows);
        assert_eq!(csv.lines().count(), rows.len() + 1);
    }

    #[test]
    fn a_masked_wedge_removes_its_points() {
        let data = galaxy(80, 80);
        let mask = wedge_mask(80, 80, 40.0, 40.0, 0.0, 90.0);
        let plane = IsoPlane { data: &data, w: 80, h: 80, mask: Some(&mask) };
        let full = IsoPlane::new(&data, 80, 80);
        let g = EllipseGeometry::new(40.0, 40.0, 20.0, 0.1, 0.0);
        let masked = extract(&plane, &g, 3.0, 0);
        let plain = extract(&full, &g, 3.0, 0);
        assert!(masked.actual_points < plain.actual_points);
    }
}
