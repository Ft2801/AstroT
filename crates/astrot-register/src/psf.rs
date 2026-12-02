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
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use std::f64::consts::PI;

use crate::gsl::{self, Problem};

/// `_2_SQRT_2_LOG2` as written in the engine (`PSF.h`).
pub const TWO_SQRT_2_LOG2: f64 = 2.354_820_045_03;
/// `INV_4_LOG2` as written in the engine.
pub const INV_4_LOG2: f64 = 0.360_673_760_222_241;
/// `MOFFAT_BETA_UBOUND`.
pub const MOFFAT_BETA_UBOUND: f64 = 10.0;
/// `DEFAULT_DOUBLE_VALUE`.
pub const DEFAULT_DOUBLE_VALUE: f64 = -999.0;

const MAX_ITER_ANGLE: usize = 20;
const MIN_HALF_RADIUS: i64 = 1;
const MIN_LARGE_SAMPLING: f64 = 3.0;
const XTOL: f64 = 1e-3;
const GTOL: f64 = 1e-3;

/// Star profile (`starprofile`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Gaussian,
    /// `PSF_MOFFAT_BFREE`.
    Moffat,
}

/// Why a fit failed (`psf_error`, the cases the star finder distinguishes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PsfError {
    None,
    /// `PSF_ERR_WINDOW_TOO_SMALL`.
    WindowTooSmall,
    /// `PSF_ERR_DIVERGED`.
    Diverged,
    /// `PSF_ERR_ALLOC`.
    Alloc,
    /// `PSF_ERR_UNSUPPORTED`.
    Unsupported,
    /// `PSF_ERR_OUT_OF_WINDOW`: the centre of the star is not in the box.
    OutOfWindow,
    /// `PSF_ERR_INNER_TOO_SMALL`.
    InnerTooSmall,
    /// `PSF_ERR_APERTURE_TOO_SMALL`.
    ApertureTooSmall,
    /// `PSF_ERR_TOO_FEW_BG_PIX`.
    TooFewBgPix,
    /// `PSF_ERR_MEAN_FAILED`.
    MeanFailed,
    /// `PSF_ERR_INVALID_STD_ERROR`.
    InvalidStdError,
    /// `PSF_ERR_INVALID_PIX_VALUE`.
    InvalidPixValue,
    /// `PSF_ERR_INVALID_IMAGE`.
    InvalidImage,
}

/// `psf_error_to_string(err)` (`src/algos/photometry.c`): the reason a fit or a measurement
/// failed, as the engine logs it.
pub fn psf_error_to_string(err: PsfError) -> &'static str {
    match err {
        PsfError::None => "no error",
        PsfError::WindowTooSmall => "area too small",
        PsfError::Diverged => "PSF fit failed",
        PsfError::Alloc => "memory allocation",
        PsfError::Unsupported => "unsupported image type",
        PsfError::OutOfWindow => "not in area",
        PsfError::InnerTooSmall => "inner radius too small",
        PsfError::ApertureTooSmall => "aperture too small",
        PsfError::TooFewBgPix => "not enough background",
        PsfError::MeanFailed => "statistics failed",
        PsfError::InvalidStdError => "invalid measurement error",
        PsfError::InvalidPixValue => "pixel out of range",
        PsfError::InvalidImage => "image is invalid",
    }
}

/// The fitted star (`psf_star`, fields used by AstroT).
#[derive(Debug, Clone, PartialEq)]
pub struct PsfStar {
    pub profile: Profile,
    pub b: f64,
    pub a: f64,
    pub x0: f64,
    pub y0: f64,
    pub beta: f64,
    pub sx: f64,
    pub sy: f64,
    pub fwhmx: f64,
    pub fwhmy: f64,
    pub angle: f64,
    pub mag: f64,
    pub rmse: f64,
    /// Position in the image (display coordinates, set by the caller).
    pub xpos: f64,
    pub ypos: f64,
    pub layer: usize,
    pub sat: f64,
    pub r: i64,
    pub has_saturated: bool,
    pub fwhmx_arcsec: f64,
    pub fwhmy_arcsec: f64,
    pub ra: f64,
    pub dec: f64,
}

/// The radius a star covers above the background (`psf_get_star_radius`): stars with a strong
/// signal are erased further out, saturated ones further still, and a bright background widens
/// the disc. The radius is in pixels.
pub fn star_radius(psf: &PsfStar, noise_level: f64, bgthreshold: f64) -> f64 {
    if noise_level.is_nan() || noise_level <= 0.0 {
        return psf.fwhmx;
    }
    let a_on_alpha = psf.a / noise_level;
    let mut radius = if psf.profile == Profile::Gaussian {
        let mut radius = if a_on_alpha <= 1.0 { psf.fwhmx } else { psf.fwhmx * 0.75 * (a_on_alpha.log2()).sqrt() };
        if psf.has_saturated && psf.sat > 0.0 {
            radius *= 1.35 + 0.5 * psf.a / psf.sat;
        }
        if psf.b > bgthreshold {
            radius *= 1.0 + 0.5 * psf.b / bgthreshold;
            radius += 1.0;
        }
        radius
    } else {
        if psf.beta == 0.0 {
            return psf.fwhmx * 2.0;
        }
        if a_on_alpha <= 1.0 {
            psf.fwhmx
        } else {
            let invbeta = 1.0 / psf.beta;
            psf.fwhmx * 0.5 * ((a_on_alpha.powf(invbeta) - 1.0) / (astrot_stats::platform::pow(2.0, invbeta) - 1.0)).sqrt()
        }
    };
    if !radius.is_finite() || radius < 0.0 {
        radius = psf.fwhmx;
    }
    radius
}

/// A box of pixel values, row major (`gsl_matrix`, row 0 = top row of the box).
#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    pub rows: usize,
    pub cols: usize,
    pub data: Vec<f64>,
}

impl Matrix {
    /// The sample of row `r`, column `c` (`gsl_matrix_get`).
    pub fn get(&self, r: usize, c: usize) -> f64 {
        self.data[r * self.cols + c]
    }
}

fn s_from_fwhm(fwhm: f64, beta: f64, profile: Profile) -> f64 {
    match profile {
        Profile::Gaussian => (fwhm * fwhm) * INV_4_LOG2,
        Profile::Moffat => (fwhm * fwhm) * 0.25 / (astrot_stats::platform::pow(2.0, 1.0 / beta) - 1.0),
    }
}

fn fwhm_from_s(s: f64, beta: f64, profile: Profile) -> f64 {
    match profile {
        Profile::Gaussian => s * TWO_SQRT_2_LOG2,
        Profile::Moffat => 2.0 * s * (astrot_stats::platform::pow(2.0, 1.0 / beta) - 1.0).sqrt(),
    }
}

/// `get_median_gsl(mat, xx, yy, w, h, radius = 1, is_cfa = FALSE, include_self = FALSE)`: the
/// median of the neighbourhood, clipped at the borders of the box, the centre sample left out.
fn get_median_gsl(z: &Matrix, x: i64, y: i64, radius: i64) -> f64 {
    let (rows, cols) = (z.rows as i64, z.cols as i64);
    let mut values = Vec::with_capacity((2 * radius as usize + 1).pow(2));
    for j in (y - radius)..=(y + radius) {
        for i in (x - radius)..=(x + radius) {
            if (0..rows).contains(&j) && (0..cols).contains(&i) && !(i == x && j == y) {
                values.push(z.get(j as usize, i as usize));
            }
        }
    }
    astrot_stats::robust::quickmedian_f64(&mut values)
}

/// `prepare_init_matrix`: the box with the background taken away. Data that does not come from
/// the star finder is medians of nine samples first, so that a hot pixel is not taken for the
/// star.
fn prepare_init_matrix(z: &Matrix, bg: f64, from_peaker: bool) -> Vec<f64> {
    if from_peaker {
        return crate::parx::map_collect(&z.data[..], |v| v - bg);
    }
    let (rows, cols) = (z.rows as i64, z.cols as i64);
    let mut out = Vec::with_capacity(z.data.len());
    for y in 0..rows {
        for x in 0..cols {
            out.push(get_median_gsl(z, x, y, 1) - bg);
        }
    }
    out
}

/// `psf_init_data`: `[A, x0, y0, FWHMx, FWHMy, angle]`. From the star finder (`frompeaker`) the
/// maximum is the sample at the centre of the box; otherwise the highest sample of the box is
/// searched for, after the medians of [`prepare_init_matrix`].
fn init_data(z: &Matrix, bg: f64, from_peaker: bool) -> [f64; 6] {
    let nrows = z.rows as i64;
    let ncols = z.cols as i64;
    let mt = prepare_init_matrix(z, bg, from_peaker);
    // `gsl_matrix_get` on the prepared copy; an index outside the box returns 0
    // (GSL range check with the engine's error handler off).
    let m = |r: i64, c: i64| if r < 0 || c < 0 || r >= nrows || c >= ncols { 0.0 } else { mt[(r * ncols + c) as usize] };
    // `int < size_t` comparisons convert the int to size_t: a negative index is never smaller.
    let lt_u = |a: i64, bound: i64| a >= 0 && a < bound;
    let (mut i, mut j) = (nrows / 2, ncols / 2);
    let mut max = if from_peaker { m(i, j) } else { f64::NEG_INFINITY };
    if !from_peaker {
        // `gsl_matrix_max` and `gsl_matrix_max_index`: the first of the highest samples.
        crate::parx::simd(|| {
            for r in 0..nrows {
                for c in 0..ncols {
                    let v = m(r, c);
                    if v > max {
                        max = v;
                        i = r;
                        j = c;
                    }
                }
            }
        });
    }
    let half_a = max * 0.5;
    let (yc, xc) = (i, j);
    let mut ii1 = yc + MIN_HALF_RADIUS;
    let mut ii2 = yc - MIN_HALF_RADIUS;
    let mut jj1 = xc + MIN_HALF_RADIUS;
    let mut jj2 = xc - MIN_HALF_RADIUS;
    while lt_u(ii1, nrows - 1) && m(ii1 + 1, xc) > half_a {
        ii1 += 1;
    }
    while ii2 > 0 && m(ii2 - 1, xc) > half_a {
        ii2 -= 1;
    }
    while lt_u(jj1, ncols - 1) && m(yc, jj1 + 1) > half_a {
        jj1 += 1;
    }
    while jj2 > 0 && m(yc, jj2 - 1) > half_a {
        jj2 -= 1;
    }
    let fwhmx = (jj1 - jj2) as f64;
    let fwhmy = (ii1 - ii2) as f64;
    let mn = if fwhmx < fwhmy { fwhmx } else { fwhmy };
    if mn < MIN_LARGE_SAMPLING {
        let mx = if fwhmx > fwhmy { fwhmx } else { fwhmy };
        return [max, (jj1 + jj2 + 1) as f64 / 2.0, (ii1 + ii2 + 1) as f64 / 2.0, mx, mn, 0.0];
    }
    let (mut s, mut ixx, mut iyy, mut ixy, mut sx, mut sy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut accumulate = |y: i64, cl: i64, cr: i64| {
        let y2 = (y as f64) * (y as f64);
        for x in cl..=cr {
            let x2 = (x as f64) * (x as f64);
            s += 1.0;
            sx += x as f64;
            sy += y as f64;
            ixx += y2;
            iyy += x2;
            ixy += (x * y) as f64;
        }
    };
    // one row of the trace: move the right and left cursors, `true` when the row is empty
    let step = |y: i64, cr: &mut i64, cl: &mut i64| -> bool {
        if lt_u(*cr, ncols - 1) && m(y, *cr) > half_a {
            while lt_u(*cr, ncols - 1) && m(y, *cr + 1) > half_a {
                *cr += 1;
            }
        } else {
            *cr -= 1;
            while *cr > 0 && *cr > *cl && m(y, *cr - 1) <= half_a {
                *cr -= 1;
            }
        }
        if *cl >= 0 && m(y, *cl) > half_a {
            while *cl > 1 && m(y, *cl - 1) > half_a {
                *cl -= 1;
            }
        } else if *cl < *cr {
            *cl += 1;
            while *cl < *cr && m(y, *cl + 1) <= half_a {
                *cl += 1;
            }
        }
        *cr == *cl && m(y, *cr) <= half_a
    };
    // scan downwards (increasing row index)
    let (mut y, mut cr, mut cl) = (yc, jj1, jj2);
    loop {
        if step(y, &mut cr, &mut cl) {
            break;
        }
        accumulate(y, cl, cr);
        y += 1;
        if y == nrows {
            break;
        }
    }
    // scan upwards
    let (mut y, mut cr, mut cl) = (yc - 1, jj1, jj2);
    if y >= 0 {
        loop {
            if step(y, &mut cr, &mut cl) {
                break;
            }
            accumulate(y, cl, cr);
            y -= 1;
            if y < 0 {
                break;
            }
        }
    }
    let x0 = sx / s;
    let y0 = sy / s;
    ixx -= s * y0 * y0;
    iyy -= s * x0 * x0;
    ixy -= s * x0 * y0;
    let su00 = ixx * ixx + ixy * ixy;
    let su01 = (ixx + iyy) * ixy;
    let su11 = iyy * iyy + ixy * ixy;
    let ang = 90.0 + 0.5 * (2.0 * su01).atan2(su00 - su11) * 180.0 / PI;
    let susum = su00 + su11;
    let sudif = ((su00 - su11) * (su00 - su11) + 4.0 * (su01 * su01)).sqrt();
    let iyy2 = ((susum + sudif) * 0.5).sqrt();
    let ixx2 = ((susum - sudif) * 0.5).sqrt();
    let r = (ixx2 / iyy2).sqrt();
    let fwhm = 2.0 * (s / PI / r).sqrt();
    [max, x0 + 0.5, y0 + 0.5, fwhm, fwhm * r, ang]
}

struct Model<'a> {
    rows: usize,
    cols: usize,
    y: &'a [f64],
    mask: &'a [bool],
    profile: Profile,
    rmse: f64,
}

impl Problem for Model<'_> {
    fn f(&mut self, x: &[f64], f: &mut [f64]) {
        let n = self.y.len();
        let (bb, a, x0, y0) = (x[0], x[1], x[2], x[3]);
        let sxx = x[4].abs();
        let r = 0.5 * (x[5].cos() + 1.0);
        let syy = (r * r) * sxx;
        let alpha = x[6];
        let ca = alpha.cos();
        let sa = alpha.sin();
        let beta = if self.profile == Profile::Moffat { MOFFAT_BETA_UBOUND * 0.5 * (x[7].cos() + 1.0) } else { 0.0 };
        let mut sumres = 0.0f64;
        let mut k = 0usize;
        for i in 0..self.rows {
            for j in 0..self.cols {
                if self.mask[self.cols * i + j] {
                    let dx = j as f64 + 0.5 - x0;
                    let dy = i as f64 + 0.5 - y0;
                    let tmpx = ca * dx - sa * dy;
                    let tmpy = sa * dx + ca * dy;
                    let v = match self.profile {
                        Profile::Gaussian => (-((tmpx * tmpx) / sxx + (tmpy * tmpy) / syy)).exp(),
                        Profile::Moffat => (1.0 + (tmpx * tmpx) / sxx + (tmpy * tmpy) / syy).powf(-beta),
                    };
                    let res = bb + a * v - self.y[k];
                    f[k] = res;
                    sumres += (bb + a * v - self.y[k]) * (bb + a * v - self.y[k]);
                    k += 1;
                }
            }
        }
        self.rmse = (sumres / n as f64).sqrt();
    }

    fn df(&mut self, x: &[f64], jac: &mut [f64]) {
        let p = x.len();
        let (a, x0, y0) = (x[1], x[2], x[3]);
        let sxx = x[4].abs();
        // the model uses |SX|, the derivative follows its sign (Siril 1.5, #2015)
        let sx_sign = if x[4] < 0.0 { -1.0 } else { 1.0 };
        let r = 0.5 * (x[5].cos() + 1.0);
        let syy = (r * r) * sxx;
        let sc = x[5].sin();
        let alpha = x[6];
        let ca = alpha.cos();
        let sa = alpha.sin();
        let (beta, sfbeta) =
            if self.profile == Profile::Moffat { (MOFFAT_BETA_UBOUND * 0.5 * (x[7].cos() + 1.0), x[7].sin()) } else { (0.0, 0.0) };
        let mut k = 0usize;
        for i in 0..self.rows {
            for j in 0..self.cols {
                if !self.mask[self.cols * i + j] {
                    continue;
                }
                let dx = j as f64 + 0.5 - x0;
                let dy = i as f64 + 0.5 - y0;
                let tmpx = ca * dx - sa * dy;
                let tmpy = sa * dx + ca * dy;
                let row = &mut jac[k * p..(k + 1) * p];
                match self.profile {
                    Profile::Gaussian => {
                        let tmpc = (-((tmpx * tmpx) / sxx + (tmpy * tmpy) / syy)).exp();
                        row[0] = 1.0;
                        row[1] = tmpc;
                        row[2] = 2.0 * a * tmpc * (tmpx / sxx * ca + tmpy / syy * sa);
                        row[3] = 2.0 * a * tmpc * (-tmpx / sxx * sa + tmpy / syy * ca);
                        let u = tmpx / sxx;
                        let w = tmpy / sxx / r;
                        row[4] = sx_sign * tmpc * a * (u * u + w * w);
                        row[5] = -a * tmpc * sc * (tmpy * tmpy) / syy / r;
                        row[6] = 2.0 * a * tmpc * tmpx * tmpy * (1.0 / sxx - 1.0 / syy);
                    }
                    Profile::Moffat => {
                        let tmpa = 1.0 + (tmpx * tmpx) / sxx + (tmpy * tmpy) / syy;
                        let tmpb = tmpa.powf(-beta);
                        let tmpc = a * beta * tmpa.powf(-beta - 1.0);
                        row[0] = 1.0;
                        row[1] = tmpb;
                        row[2] = 2.0 * tmpc * (tmpx / sxx * ca + tmpy / syy * sa);
                        row[3] = 2.0 * tmpc * (-tmpx / sxx * sa + tmpy / syy * ca);
                        let u = tmpx / sxx;
                        let w = tmpy / sxx / r;
                        row[4] = sx_sign * tmpc * (u * u + w * w);
                        row[5] = -tmpc * sc * (tmpy * tmpy) / syy / r;
                        row[6] = 2.0 * tmpc * tmpx * tmpy * (1.0 / sxx - 1.0 / syy);
                        row[7] = 0.5 * a * MOFFAT_BETA_UBOUND * sfbeta * tmpa.ln() * tmpb;
                    }
                }
                k += 1;
            }
        }
    }
}

/// `psf_get_mag`: `-2.5 log10(sum(z - B))`, `-DEFAULT_DOUBLE_VALUE` when not positive.
fn get_mag(z: &Matrix, b: f64) -> f64 {
    let mut intensity = 0.0f64;
    for r in 0..z.rows {
        for c in 0..z.cols {
            intensity += z.get(r, c) - b;
        }
    }
    if intensity <= 0.0 {
        return -DEFAULT_DOUBLE_VALUE;
    }
    -2.5 * intensity.log10()
}

/// `psf_global_minimisation(z, bg, sat, convergence, from_peaker = TRUE, for_photometry =
/// FALSE, ...)`: the fitted star, or `None` with the reason. A fit that did not converge is
/// returned with [`PsfError::Diverged`] (as the engine returns it), a degenerate one is `None`.
pub fn global_minimisation(
    z: &Matrix,
    background: f64,
    sat: f64,
    convergence: usize,
    profile: Profile,
    from_peaker: bool,
) -> (Option<PsfStar>, PsfError) {
    let (nrows, ncols) = (z.rows, z.cols);
    let p = if profile == Profile::Gaussian { 7 } else { 8 };
    let mask: Vec<bool> = crate::parx::map_collect(&z.data[..], |&v| v < sat);
    let n = mask.iter().filter(|&&m| m).count();
    if n <= p {
        return (None, PsfError::WindowTooSmall);
    }
    let max_iter = MAX_ITER_ANGLE * if n < nrows * ncols { 3 } else { 1 } * convergence * if profile == Profile::Gaussian { 1 } else { 2 };
    let maxv = init_data(z, background, from_peaker);
    let beta0 = if profile == Profile::Gaussian { -1.0 } else { 2.0 };
    let fbeta = if profile == Profile::Gaussian { 0.0 } else { (2.0 * beta0 / MOFFAT_BETA_UBOUND - 1.0).acos() };
    let fwhm = maxv[3];
    let mut roundness = maxv[4] / maxv[3];
    let mut a_init = maxv[5] * PI / 180.0;
    if roundness == 1.0 {
        roundness = 0.9;
        a_init = 0.0;
    }
    let fr = (2.0 * roundness - 1.0).acos();
    let x_init = [background, maxv[0], maxv[1], maxv[2], s_from_fwhm(fwhm, beta0, profile), fr, a_init, fbeta];
    let y: Vec<f64> = z.data.iter().zip(&mask).filter(|(_, m)| **m).map(|(v, _)| *v).collect();
    let mut model = Model { rows: nrows, cols: ncols, y: &y, mask: &mask, profile, rmse: 0.0 };
    let Some(fit) = gsl::driver(&mut model, &x_init[..p], n, max_iter, XTOL, GTOL) else {
        return (None, PsfError::Diverged);
    };
    let mut error = if fit.success { PsfError::None } else { PsfError::Diverged };
    let fx = &fit.x;
    let beta = if profile == Profile::Gaussian { -1.0 } else { 0.5 * MOFFAT_BETA_UBOUND * (fx[7].cos() + 1.0) };
    let sx = if profile == Profile::Gaussian { (fx[4].abs() * 0.5).sqrt() } else { fx[4].abs().sqrt() };
    let r = 0.5 * (fx[5].cos() + 1.0);
    let sy = sx * r;
    let mut angle = -fx[6] * 180.0 / PI;
    if angle.abs() > 10000.0 {
        return (None, error);
    }
    while angle.abs() > 90.0 {
        if angle > 0.0 {
            angle -= 180.0;
        } else {
            angle += 180.0;
        }
    }
    let star = PsfStar {
        profile,
        b: fx[0],
        a: fx[1],
        x0: fx[2],
        y0: fx[3],
        beta,
        sx,
        sy,
        fwhmx: fwhm_from_s(sx, beta, profile),
        fwhmy: fwhm_from_s(sy, beta, profile),
        angle,
        mag: get_mag(z, fx[0]),
        rmse: model.rmse,
        xpos: 0.0,
        ypos: 0.0,
        layer: 0,
        sat: 0.0,
        r: 0,
        has_saturated: false,
        fwhmx_arcsec: -1.0,
        fwhmy_arcsec: -1.0,
        ra: 0.0,
        dec: 0.0,
    };
    if !star.fwhmx.is_finite() || !star.fwhmy.is_finite() || star.fwhmx <= 0.0 || star.fwhmy <= 0.0 {
        if error == PsfError::None {
            error = PsfError::Diverged;
        }
        return (None, error);
    }
    (Some(star), error)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn gaussian_box(r: usize, x0: f64, y0: f64, s: f64, a: f64, b: f64) -> Matrix {
        let n = 2 * r + 1;
        let mut data = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                let dx = j as f64 + 0.5 - x0;
                let dy = i as f64 + 0.5 - y0;
                data.push(b + a * (-(dx * dx + dy * dy) / (2.0 * s * s)).exp());
            }
        }
        Matrix { rows: n, cols: n, data }
    }

    /// The star is looked for in the box when the data does not come from the star finder: the
    /// medians of nine samples take the hot pixels away first.
    #[test]
    fn init_data_finds_the_star_anywhere_in_the_box() {
        let mut z = gaussian_box(7, 5.0, 10.0, 1.6, 0.6, 0.2);
        // A hot pixel much brighter than the star: with the medians it is not the maximum.
        z.data[15 + 1] = 5.0;
        let (star, err) = global_minimisation(&z, 0.2, 1.0, 1, Profile::Gaussian, false);
        let star = star.expect("the star");
        assert_eq!(err, PsfError::None);
        assert!((star.x0 - 5.0).abs() < 0.05 && (star.y0 - 10.0).abs() < 0.05, "{star:?}");
        assert!((star.fwhmx - 1.6 * 2.354_820_045_03).abs() < 0.02, "{}", star.fwhmx);
        assert!((star.a - 0.6).abs() < 0.01, "{}", star.a);
        // The same box read as the star finder reads it starts from the sample at its centre,
        // where there is no star, so the amplitude of the guess is the one of that sample.
        let centre = init_data(&z, 0.2, true);
        assert!((centre[0] - (z.get(7, 7) - 0.2)).abs() < 1e-12, "{centre:?}");
        let searched = init_data(&z, 0.2, false);
        assert!(searched[0] > centre[0] * 5.0, "{searched:?} {centre:?}");
    }

    #[test]
    fn fits_a_round_gaussian() {
        let z = gaussian_box(7, 7.8, 7.3, 1.6, 0.5, 0.1);
        let (star, err) = global_minimisation(&z, 0.1, 1.0, 1, Profile::Gaussian, true);
        let star = star.unwrap();
        assert_eq!(err, PsfError::None);
        assert!((star.x0 - 7.8).abs() < 1e-4 && (star.y0 - 7.3).abs() < 1e-4, "{star:?}");
        assert!((star.fwhmx - 1.6 * 2.354_82).abs() < 1e-3, "{}", star.fwhmx);
        assert!((star.a - 0.5).abs() < 1e-4 && (star.b - 0.1).abs() < 1e-5);
    }
}
