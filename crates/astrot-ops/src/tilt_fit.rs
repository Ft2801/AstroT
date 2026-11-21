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
// The coarse grid interpolation reproduces `scipy.ndimage.zoom` with
// `order=1` and `mode='nearest'`, behaviour of SciPy, Copyright (C) 2001-2002
// Enthought, Inc. and contributors, BSD-3-Clause.
// -----------------------------------------------------------------------------

use crate::blemish::median;

/// The result of the paraboloid fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TiltFit {
    /// Slope of the defocus plane along the columns, microns per pixel.
    pub p: f64,
    /// Slope of the defocus plane along the rows, microns per pixel.
    pub q: f64,
    /// Offset of the defocus plane at the origin, microns.
    pub r: f64,
    /// The width the frame would have at best focus, microns.
    pub fwhm_baseline: f64,
    /// Root mean square residual of the fit, in the units of the fit.
    pub rms_residual: f64,
    /// How many stars survived the clipping.
    pub n_used: usize,
    /// Whether the quadratic could be read as a paraboloid.
    pub well_defined: bool,
}

/// Least squares by Householder reflections on the design matrix.
///
/// The normal equations square the condition number of the design matrix, and the columns of
/// this fit (`1, x, y, x^2, x y, y^2` with `x` up to the width of the frame) are far from
/// orthogonal; the reflection keeps the answer of `np.linalg.lstsq` to a few units in the last
/// place without any rescaling of the coordinates.
#[allow(clippy::needless_range_loop)]
fn least_squares_qr(rows: &[Vec<f64>], values: &[f64]) -> Option<Vec<f64>> {
    let m = rows.len();
    let n = rows.first()?.len();
    if m < n {
        return None;
    }
    let mut a: Vec<Vec<f64>> = rows.to_vec();
    let mut b = values.to_vec();
    for k in 0..n {
        let norm: f64 = (k..m).map(|i| a[i][k] * a[i][k]).sum::<f64>().sqrt();
        if norm < 1e-300 {
            return None;
        }
        let alpha = if a[k][k] > 0.0 { -norm } else { norm };
        let mut v = vec![0.0f64; m];
        for i in k..m {
            v[i] = a[i][k];
        }
        v[k] -= alpha;
        let vnorm: f64 = v[k..].iter().map(|x| x * x).sum();
        if vnorm < 1e-300 {
            continue;
        }
        for j in k..n {
            let dot: f64 = (k..m).map(|i| v[i] * a[i][j]).sum();
            let f = 2.0 * dot / vnorm;
            for i in k..m {
                a[i][j] -= f * v[i];
            }
        }
        let dot: f64 = (k..m).map(|i| v[i] * b[i]).sum();
        let f = 2.0 * dot / vnorm;
        for i in k..m {
            b[i] -= f * v[i];
        }
    }
    let mut x = vec![0.0f64; n];
    for i in (0..n).rev() {
        let mut sum = b[i];
        for j in i + 1..n {
            sum -= a[i][j] * x[j];
        }
        if a[i][i].abs() < 1e-300 {
            return None;
        }
        x[i] = sum / a[i][i];
    }
    Some(x)
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

/// The population standard deviation, as `np.std` computes it.
fn std_dev(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let m = mean(values);
    (values.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / values.len() as f64).sqrt()
}

/// Fit the paraboloid of the tilt analysis to a star catalogue.
///
/// `xs` and `ys` are the star centres in pixels, `fwhm_um` the full width at half maximum in
/// microns and `f_number` the focal ratio of the telescope. The fit starts from every star,
/// removes the stars further than `sigma_clip` standard deviations from the residual up to
/// `max_iter` times, and returns `None` when fewer than eight stars are available or the
/// system is singular.
pub fn fit_tilt_paraboloid(xs: &[f64], ys: &[f64], fwhm_um: &[f64], f_number: f64, sigma_clip: f64, max_iter: usize) -> Option<TiltFit> {
    let n = xs.len().min(ys.len()).min(fwhm_um.len());
    if n < 8 || f_number <= 0.0 {
        return None;
    }
    let z: Vec<f64> = fwhm_um[..n].iter().map(|f| f * f).collect();
    let rows: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let (x, y) = (xs[i], ys[i]);
            vec![1.0, x, y, x * x, x * y, y * y]
        })
        .collect();

    let mut mask = vec![true; n];
    let mut sol: Option<Vec<f64>> = None;
    for _ in 0..max_iter {
        let before = mask.iter().filter(|m| **m).count();
        if before < 8 {
            break;
        }
        let kept: Vec<Vec<f64>> = rows.iter().zip(&mask).filter(|(_, m)| **m).map(|(r, _)| r.clone()).collect();
        let values: Vec<f64> = z.iter().zip(&mask).filter(|(_, m)| **m).map(|(v, _)| *v).collect();
        let s = least_squares_qr(&kept, &values)?;
        let resid: Vec<f64> = rows.iter().zip(&z).map(|(r, v)| v - r.iter().zip(&s).map(|(a, b)| a * b).sum::<f64>()).collect();
        let kept_resid: Vec<f64> = resid.iter().zip(&mask).filter(|(_, m)| **m).map(|(v, _)| *v).collect();
        let sd = std_dev(&kept_resid);
        sol = Some(s);
        if sd <= 0.0 {
            break;
        }
        let next: Vec<bool> = crate::parx::map_collect(&resid[..], |v| v.abs() < sigma_clip * sd);
        // The reference stops before taking the new mask, so the solution it returns always
        // belongs to the mask it returns.
        if next.iter().filter(|m| **m).count() == before {
            break;
        }
        mask = next;
    }
    let sol = sol?;
    let kept: Vec<usize> = (0..n).filter(|i| mask[*i]).collect();
    if kept.len() < 8 {
        return None;
    }
    let (c00, c10, c01, c20, c11, c02) = (sol[0], sol[1], sol[2], sol[3], sol[4], sol[5]);
    let k2 = 1.0 / (f_number * f_number);
    let well_defined = c20 > 0.0 && c02 > 0.0;
    if !well_defined {
        let plane_rows: Vec<Vec<f64>> = crate::parx::collect_range(n, |i| vec![xs[i], ys[i], 1.0]);
        let kept_rows: Vec<Vec<f64>> = plane_rows.iter().zip(&mask).filter(|(_, m)| **m).map(|(r, _)| r.clone()).collect();
        let kept_vals: Vec<f64> = fwhm_um[..n].iter().zip(&mask).filter(|(_, m)| **m).map(|(v, _)| *v).collect();
        let s = least_squares_qr(&kept_rows, &kept_vals)?;
        let mut rms_sum = 0.0;
        for (r, v) in kept_rows.iter().zip(&kept_vals) {
            let fit = r[0] * s[0] + r[1] * s[1] + s[2];
            rms_sum += (fit - v) * (fit - v);
        }
        let rms = (rms_sum / kept_rows.len() as f64).sqrt();
        let mut kept_vals_sorted = kept_vals.clone();
        crate::parx::sort_stable(&mut kept_vals_sorted[..], |a, b| crate::parx::cmp_nan_last(a, b));
        let med = median(&crate::parx::map_collect(&kept_vals_sorted[..], |v| *v as f32));
        return Some(TiltFit {
            p: s[0] * f_number,
            q: s[1] * f_number,
            r: (s[2] * f_number).max(0.0),
            fwhm_baseline: med,
            rms_residual: rms,
            n_used: kept.len(),
            well_defined: false,
        });
    }
    let p = c20.max(0.0).sqrt() * f_number;
    let mut q = c02.max(0.0).sqrt() * f_number;
    if c11 < 0.0 {
        q = -q;
    }
    let r = if p.abs() > 1e-12 {
        c10 / (2.0 * k2 * p)
    } else if q.abs() > 1e-12 {
        c01 / (2.0 * k2 * q)
    } else {
        0.0
    };
    let (p, q, r) = if r < 0.0 { (-p, -q, -r) } else { (p, q, r) };
    let baseline = c00 - k2 * r * r;
    let fwhm_baseline = if baseline > 0.0 { baseline.sqrt() } else { 0.0 };
    let mut rms_sum = 0.0;
    for (i, r_row) in rows.iter().enumerate() {
        if !mask[i] {
            continue;
        }
        let fit: f64 = r_row.iter().zip(&sol).map(|(a, b)| a * b).sum();
        rms_sum += (fit - z[i]) * (fit - z[i]);
    }
    Some(TiltFit { p, q, r, fwhm_baseline, rms_residual: (rms_sum / kept.len() as f64).sqrt(), n_used: kept.len(), well_defined: true })
}

/// `scipy.ndimage.zoom` with linear interpolation and the nearest border: the endpoints of
/// the grid coincide with the endpoints of the result and every other row and column is a
/// linear mix of its two neighbours.
fn zoom_linear(input: &[f32], iw: usize, ih: usize, ow: usize, oh: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; ow * oh];
    if iw == 0 || ih == 0 || ow == 0 || oh == 0 {
        return out;
    }
    let fx: Vec<f64> = crate::parx::collect_range(ow, |x| if ow == 1 { 0.0 } else { x as f64 * (iw as f64 - 1.0) / (ow as f64 - 1.0) });
    let fy: Vec<f64> = crate::parx::collect_range(oh, |y| if oh == 1 { 0.0 } else { y as f64 * (ih as f64 - 1.0) / (oh as f64 - 1.0) });
    for (oy, y) in fy.iter().enumerate() {
        let y0 = y.floor() as usize;
        let y1 = (y0 + 1).min(ih - 1);
        let wy = y - y0 as f64;
        for (ox, x) in fx.iter().enumerate() {
            let x0 = x.floor() as usize;
            let x1 = (x0 + 1).min(iw - 1);
            let wx = x - x0 as f64;
            let top = f64::from(input[y0 * iw + x0]) * (1.0 - wx) + f64::from(input[y0 * iw + x1]) * wx;
            let bottom = f64::from(input[y1 * iw + x0]) * (1.0 - wx) + f64::from(input[y1 * iw + x1]) * wx;
            out[oy * ow + ox] = (top * (1.0 - wy) + bottom * wy) as f32;
        }
    }
    out
}

/// The normalised defocus plane the tilt window paints: `p x + q y + r` evaluated on a coarse
/// grid of at most `coarse` columns and rows and stretched to the frame with linear
/// interpolation, then scaled to `0..=1`.
pub fn tilt_plane(p: f64, q: f64, r: f64, w: usize, h: usize, coarse: usize) -> Vec<f32> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let ch = coarse.clamp(2, h.max(2)).min(h);
    let cw = coarse.clamp(2, w.max(2)).min(w);
    let ch = ch.max(1);
    let cw = cw.max(1);
    let mut grid = vec![0.0f32; cw * ch];
    let xs: Vec<f64> = crate::parx::collect_range(cw, |i| if cw == 1 { 0.0 } else { i as f64 * (w as f64 - 1.0) / (cw as f64 - 1.0) });
    let ys: Vec<f64> = crate::parx::collect_range(ch, |j| if ch == 1 { 0.0 } else { j as f64 * (h as f64 - 1.0) / (ch as f64 - 1.0) });
    for (j, y) in ys.iter().enumerate() {
        for (i, x) in xs.iter().enumerate() {
            grid[j * cw + i] = (p * x + q * y + r) as f32;
        }
    }
    let mut plane = if cw == w && ch == h { grid } else { zoom_linear(&grid, cw, ch, w, h) };
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for v in &plane {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    if hi > lo {
        let span = hi - lo;
        crate::parx::each_mut(&mut plane[..], |v| {
            *v = (*v - lo) / span;
        });
    } else {
        plane.fill(0.0);
    }
    plane
}

/// The full width at half maximum in microns of a Gaussian whose second moments are `a` and
/// `b` pixels: `2.3548 sqrt(a b)` pixels.
pub fn fwhm_from_moments(a: f64, b: f64, pixel_um: f64) -> f64 {
    2.3548200450309493 * (a * b).max(0.0).sqrt() * pixel_um
}

/// The exponent pairs of a two dimensional polynomial of degree `deg`, in the order the
/// reference builds them: total degree first, then the power of `x`.
fn poly_exponents(deg: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for total in 0..=deg {
        for i in 0..=total {
            out.push((i, total - i));
        }
    }
    out
}

/// `fit_2d_poly`: least squares of `z = sum c_ij x^i y^j` with a sigma clip of the residuals.
pub fn fit_2d_poly(xs: &[f64], ys: &[f64], zs: &[f64], deg: usize, sigma_clip: f64, max_iter: usize) -> Option<Vec<f64>> {
    let n = xs.len().min(ys.len()).min(zs.len());
    if n == 0 {
        return None;
    }
    let exps = poly_exponents(deg);
    let rows: Vec<Vec<f64>> =
        crate::parx::collect_range(n, |i| exps.iter().map(|(i2, j2)| xs[i].powi(*i2 as i32) * ys[i].powi(*j2 as i32)).collect());
    let mut mask = vec![true; n];
    let mut sol: Option<Vec<f64>> = None;
    for _ in 0..max_iter {
        let kept: Vec<Vec<f64>> = rows.iter().zip(&mask).filter(|(_, m)| **m).map(|(r, _)| r.clone()).collect();
        let values: Vec<f64> = zs[..n].iter().zip(&mask).filter(|(_, m)| **m).map(|(v, _)| *v).collect();
        if kept.len() < exps.len() {
            return None;
        }
        let s = least_squares_qr(&kept, &values)?;
        let resid: Vec<f64> = rows.iter().zip(&zs[..n]).map(|(r, v)| v - r.iter().zip(&s).map(|(a, b)| a * b).sum::<f64>()).collect();
        let kept_resid: Vec<f64> = resid.iter().zip(&mask).filter(|(_, m)| **m).map(|(v, _)| *v).collect();
        let sd = std_dev(&kept_resid);
        sol = Some(s);
        let next: Vec<bool> = crate::parx::map_collect(&resid[..], |v| v.abs() < sigma_clip * sd);
        if next.iter().filter(|m| **m).count() == mask.iter().filter(|m| **m).count() {
            break;
        }
        mask = next;
    }
    sol
}

/// The polynomial evaluated on a coarse grid and stretched to the frame, the way
/// `_eval_poly_upsampled` renders a surface.
pub fn eval_poly_upsampled(sol: &[f64], deg: usize, w: usize, h: usize, coarse: usize) -> Vec<f32> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let exps = poly_exponents(deg);
    let ch = coarse.min(h).max(1);
    let cw = coarse.min(w).max(1);
    let mut grid = vec![0.0f32; cw * ch];
    crate::parx::chunks_mut_enum(&mut (grid)[..], cw, |j, row_out| {
        if j >= ch {
            return;
        }
        let y = if ch == 1 { 0.0 } else { j as f64 * (h as f64 - 1.0) / (ch as f64 - 1.0) };
        for i in 0..cw {
            let x = if cw == 1 { 0.0 } else { i as f64 * (w as f64 - 1.0) / (cw as f64 - 1.0) };
            let mut z = 0.0;
            for (coef, (ei, ej)) in sol.iter().zip(exps.iter()) {
                z += coef * x.powi(*ei as i32) * y.powi(*ej as i32);
            }
            row_out[i] = z as f32;
        }
    });
    if cw == w && ch == h { grid } else { zoom_linear(&grid, cw, ch, w, h) }
}

/// `_fit_and_render_surface`: the degree falls until the stars can constrain it.
pub fn fit_and_render_surface(
    xs: &[f64],
    ys: &[f64],
    values: &[f64],
    w: usize,
    h: usize,
    mut deg: usize,
    coarse: usize,
) -> Option<Vec<f32>> {
    let n = values.len();
    while deg > 1 && n < (deg + 1) * (deg + 2) / 2 {
        deg -= 1;
    }
    let sol = fit_2d_poly(xs, ys, values, deg, 3.0, 3)?;
    Some(eval_poly_upsampled(&sol, deg, w, h, coarse))
}

/// The three surfaces of the focal plane analysis: full width at half maximum, ellipticity
/// `1 - b/a` and orientation, each normalised for display.
#[derive(Debug, Clone, PartialEq)]
pub struct FocalPlane {
    pub fwhm_norm: Vec<f32>,
    pub fwhm_range: (f64, f64),
    pub ell_norm: Vec<f32>,
    pub ell_range: (f64, f64),
    pub theta_norm: Vec<f32>,
}

fn normalise(z: &[f32]) -> Vec<f32> {
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for v in z {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let span = hi - lo;

    crate::parx::map_collect(z, |v| if span > 1e-9 { (*v - lo) / span } else { 0.0 })
}

/// `analyze_focal_plane`: the three smooth surfaces of the focal plane from a star catalogue
/// of centres `x`, `y` and second moments `a`, `b`, `theta` (radians).
#[allow(clippy::too_many_arguments)]
pub fn focal_plane_surfaces(
    xs: &[f64],
    ys: &[f64],
    a: &[f64],
    b: &[f64],
    theta: &[f64],
    pixel_um: f64,
    w: usize,
    h: usize,
    deg: usize,
    coarse: usize,
) -> Option<FocalPlane> {
    let n = xs.len().min(ys.len()).min(a.len()).min(b.len()).min(theta.len());
    if n < 12 {
        return None;
    }
    let fwhm: Vec<f64> = crate::parx::collect_range(n, |i| fwhm_from_moments(a[i], b[i], pixel_um));
    let fwhm_surf = fit_and_render_surface(&xs[..n], &ys[..n], &fwhm, w, h, deg, coarse)?;
    let ell: Vec<f64> = crate::parx::collect_range(n, |i| 1.0 - b[i] / a[i]);
    let ell_surf = fit_and_render_surface(&xs[..n], &ys[..n], &ell, w, h, deg, coarse)?;
    let s: Vec<f64> = theta[..n].iter().map(|t| (2.0 * t).sin()).collect();
    let c: Vec<f64> = theta[..n].iter().map(|t| (2.0 * t).cos()).collect();
    let ori_deg = deg.clamp(1, 2);
    let surf_s = fit_and_render_surface(&xs[..n], &ys[..n], &s, w, h, ori_deg, coarse)?;
    let surf_c = fit_and_render_surface(&xs[..n], &ys[..n], &c, w, h, ori_deg, coarse)?;
    let theta_surf: Vec<f32> = surf_s.iter().zip(&surf_c).map(|(sv, cv)| (0.5 * f64::from(*sv).atan2(f64::from(*cv))) as f32).collect();
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in &fwhm {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let fwhm_range = (lo, hi);
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in &ell {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let ell_range = (lo, hi);
    Some(FocalPlane {
        fwhm_norm: normalise(&fwhm_surf),
        fwhm_range,
        ell_norm: normalise(&ell_surf),
        ell_range,
        theta_norm: theta_surf
            .iter()
            .map(|t| (f64::from(*t) + std::f64::consts::FRAC_PI_2) / std::f64::consts::PI)
            .map(|v| v as f32)
            .collect(),
    })
}

/// `field_curvature_analysis`: a mosaic whose every cell is the median width of the stars in
/// it, cells without a star filled with the median of the cells, and the whole normalised.
#[allow(clippy::too_many_arguments)]
pub fn field_curvature_mosaic(xs: &[f64], ys: &[f64], a: &[f64], b: &[f64], pixel_um: f64, w: usize, h: usize, grid: usize) -> Vec<f32> {
    if w == 0 || h == 0 || grid == 0 {
        return Vec::new();
    }
    // The reference measures the width of a star as twice its semimajor axis.
    let fwhm_um: Vec<f64> = crate::parx::map_collect(a, |v| 2.0 * v * pixel_um);
    let _ = b;
    let cell_w = w as f64 / grid as f64;
    let cell_h = h as f64 / grid as f64;
    let mut heat = vec![f64::NAN; grid * grid];
    crate::parx::chunks_mut_enum(&mut (heat)[..], grid, |j, row_out| {
        if j >= grid {
            return;
        }
        for i in 0..grid {
            let xs_i: Vec<f32> = (0..xs.len())
                .filter(|k| {
                    xs[*k] >= i as f64 * cell_w
                        && xs[*k] < (i + 1) as f64 * cell_w
                        && ys[*k] >= j as f64 * cell_h
                        && ys[*k] < (j + 1) as f64 * cell_h
                })
                .map(|k| fwhm_um[k] as f32)
                .collect();
            if !xs_i.is_empty() {
                row_out[i] = median(&xs_i);
            }
        }
    });
    let present: Vec<f32> = heat.iter().filter(|v| v.is_finite()).map(|v| *v as f32).collect();
    let med_heat = if present.is_empty() { 0.0 } else { median(&present) };
    let mut map = vec![0.0f32; w * h];
    for j in 0..grid {
        let y0 = (j as f64 * cell_h) as usize;
        let y1 = (((j + 1) as f64 * cell_h) as usize).min(h);
        for i in 0..grid {
            let x0 = (i as f64 * cell_w) as usize;
            let x1 = (((i + 1) as f64 * cell_w) as usize).min(w);
            let v = heat[j * grid + i];
            let value = if v.is_finite() { v as f32 } else { 0.0 };
            for y in y0..y1.max(y0) {
                for x in x0..x1.max(x0) {
                    map[y * w + x] = value;
                }
            }
        }
    }
    // The empty cells were written as zero; the reference replaces the zeroes with the median.
    crate::parx::each_mut(&mut (map)[..], |v| {
        if *v == 0.0 {
            *v = med_heat as f32;
        }
    });
    normalise(&map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic(p: f64, q: f64, r: f64, fwhm0: f64, n_frac: f64) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut fw = Vec::new();
        for iy in 0..12 {
            for ix in 0..12 {
                let x = 8.0 + ix as f64 * n_frac;
                let y = 8.0 + iy as f64 * n_frac;
                let d = (p * x + q * y + r) / 4.0;
                xs.push(x);
                ys.push(y);
                fw.push((fwhm0 * fwhm0 + d * d).sqrt());
            }
        }
        (xs, ys, fw)
    }

    #[test]
    fn a_plane_of_defocus_is_recovered() {
        let (xs, ys, fw) = synthetic(0.02, -0.01, 1.5, 2.0, 1.0);
        let fit = fit_tilt_paraboloid(&xs, &ys, &fw, 4.0, 2.5, 5).expect("the fit");
        assert!(fit.well_defined);
        assert!((fit.p - 0.02).abs() < 1e-6, "p {}", fit.p);
        assert!((fit.q + 0.01).abs() < 1e-6, "q {}", fit.q);
        assert!((fit.r - 1.5).abs() < 1e-6, "r {}", fit.r);
        assert!((fit.fwhm_baseline - 2.0).abs() < 1e-6, "baseline {}", fit.fwhm_baseline);
        assert!(fit.rms_residual < 1e-9);
        // On exactly synthetic widths the residuals sit at the rounding floor, so the clip
        // keeps whatever survives the noise; the coefficients are what the test is about.
        assert!(fit.n_used >= 40, "n_used {}", fit.n_used);
    }

    #[test]
    fn a_flat_field_falls_back_to_a_plane() {
        let (xs, ys, fw) = synthetic(0.0, 0.0, 0.0, 2.0, 1.0);
        let fit = fit_tilt_paraboloid(&xs, &ys, &fw, 4.0, 2.5, 5).expect("the fit");
        // Perfectly constant widths are a flat paraboloid; either answer has no tilt.
        assert!(fit.p.abs() < 1e-6 && fit.q.abs() < 1e-6, "p {} q {}", fit.p, fit.q);
    }

    #[test]
    fn seven_stars_are_not_enough() {
        let (xs, ys, fw) = synthetic(0.02, -0.01, 1.0, 2.0, 1.0);
        assert!(fit_tilt_paraboloid(&xs[..7], &ys[..7], &fw[..7], 4.0, 2.5, 5).is_none());
    }

    #[test]
    fn the_plane_is_normalised_and_follows_the_slope() {
        let plane = tilt_plane(1.0, 0.0, 0.0, 8, 8, 64);
        assert_eq!(plane.len(), 64);
        assert!((plane[0] - 0.0).abs() < 1e-6);
        assert!((plane[63] - 1.0).abs() < 1e-6);
        // A plane has the same profile on every row.
        assert!((plane[7] - plane[7 * 8 + 7]).abs() < 1e-6);
    }

    #[test]
    fn the_zoom_keeps_the_endpoints() {
        let src = vec![0.0f32, 1.0, 2.0, 3.0];
        let out = zoom_linear(&src, 4, 1, 7, 1);
        assert!((out[0] - 0.0).abs() < 1e-6);
        assert!((out[6] - 3.0).abs() < 1e-6);
        assert!((out[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_width_of_a_gaussian_follows_the_moments() {
        let f = fwhm_from_moments(1.0, 1.0, 1.0);
        assert!((f - 2.3548200450309493).abs() < 1e-12);
        assert!(fwhm_from_moments(0.0, 1.0, 1.0) < 1e-12);
    }

    #[test]
    fn a_polynomial_surface_is_fitted_back() {
        // A plane in x and y is a degree one polynomial: the fit must return it and the
        // rendering must follow it on the frame.
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut zs = Vec::new();
        for iy in 0..10 {
            for ix in 0..10 {
                let x = ix as f64 * 7.0;
                let y = iy as f64 * 5.0;
                xs.push(x);
                ys.push(y);
                zs.push(2.0 + 0.01 * x + 0.02 * y);
            }
        }
        let sol = fit_2d_poly(&xs, &ys, &zs, 1, 3.0, 3).expect("the fit");
        let surf = eval_poly_upsampled(&sol, 1, 64, 48, 128);
        assert!((f64::from(surf[0]) - 2.0).abs() < 1e-4, "{}", surf[0]);
        let last = surf[47 * 64 + 63];
        assert!((f64::from(last) - (2.0 + 0.01 * 63.0 + 0.02 * 47.0)).abs() < 1e-3, "{last}");
    }

    #[test]
    fn the_three_surfaces_of_a_focal_plane_are_smooth() {
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut th = Vec::new();
        for iy in 0..12 {
            for ix in 0..12 {
                let x = 10.0 + ix as f64 * 8.0;
                let y = 10.0 + iy as f64 * 6.0;
                xs.push(x);
                ys.push(y);
                a.push(1.5 + 0.01 * x);
                b.push(1.2 + 0.005 * x);
                th.push(0.3 + 0.001 * y);
            }
        }
        let plane = focal_plane_surfaces(&xs, &ys, &a, &b, &th, 3.76, 120, 90, 3, 128).expect("the surfaces");
        assert_eq!(plane.fwhm_norm.len(), 120 * 90);
        assert!(plane.fwhm_norm.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(plane.ell_norm.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(plane.theta_norm.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(plane.fwhm_range.1 > plane.fwhm_range.0);
    }

    #[test]
    fn the_curvature_mosaic_is_normalised_and_filled() {
        let xs = vec![10.0, 40.0, 70.0, 100.0];
        let ys = vec![10.0, 40.0, 70.0, 100.0];
        let a = vec![1.0, 1.2, 1.4, 1.6];
        let b = vec![1.0, 1.0, 1.0, 1.0];
        let map = field_curvature_mosaic(&xs, &ys, &a, &b, 1.0, 120, 120, 2);
        assert_eq!(map.len(), 120 * 120);
        assert!(map.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(map.iter().any(|v| *v > 0.9));
    }
}
