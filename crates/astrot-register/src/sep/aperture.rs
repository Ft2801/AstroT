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
// This file is derived from SEP (https://github.com/sep-developers/sep),
// aperture.c, Copyright 2014 the SEP developers, licensed under
// LGPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The aperture photometry of SEP 1.4.1 that the star tools use: `sep.flux_radius`.

const FLUX_RADIUS_BUFSIZE: usize = 64;
/// `SEP_APER_TRUNC`
pub const APER_TRUNC: i16 = 0x0010;

/// `boxextent`: the pixels of the box around a circle, clipped to the image.
fn boxextent(x: f64, y: f64, rx: f64, ry: f64, w: i64, h: i64, flag: &mut i16) -> (i64, i64, i64, i64) {
    let (mut xmin, mut xmax) = ((x - rx + 0.5) as i64, (x + rx + 1.4999999) as i64);
    let (mut ymin, mut ymax) = ((y - ry + 0.5) as i64, (y + ry + 1.4999999) as i64);
    if xmin < 0 {
        xmin = 0;
        *flag |= APER_TRUNC;
    }
    if xmax > w {
        xmax = w;
        *flag |= APER_TRUNC;
    }
    if ymin < 0 {
        ymin = 0;
        *flag |= APER_TRUNC;
    }
    if ymax > h {
        ymax = h;
        *flag |= APER_TRUNC;
    }
    (xmin, xmax, ymin, ymax)
}

/// `sep_sum_circann_multi` without noise, mask or segmentation: the flux of `n` annuli out to
/// `rmax`, pixels near a bin edge sampled `subpix` x `subpix` times.
#[allow(clippy::too_many_arguments)] // the arguments of the C function
fn sum_circann_multi(data: &[f32], w: i64, h: i64, x: f64, y: f64, rmax: f64, n: usize, subpix: i64, flag: &mut i16) -> Vec<f64> {
    let mut sum = vec![0.0f64; n];
    *flag = 0;
    let scale = 1.0 / subpix as f64;
    let scale2 = scale * scale;
    let offset = 0.5 * (scale - 1.0);
    let r_out = rmax + 1.5;
    let r_out2 = r_out * r_out;
    let step = rmax / n as f64;
    let stepdens = 1.0 / step;
    let prevbinmargin = 0.7072;
    let nextbinmargin = step - 0.7072;
    let (xmin, xmax, ymin, ymax) = boxextent(x, y, r_out, r_out, w, h, flag);
    for iy in ymin..ymax {
        let pos = (iy % h) * w;
        for ix in xmin..xmax {
            let mut dx = ix as f64 - x;
            let mut dy = iy as f64 - y;
            let rpix2 = dx * dx + dy * dy;
            if rpix2 < r_out2 {
                let pix = f64::from(data[(pos + ix) as usize]);
                let rpix = rpix2.sqrt();
                let d = rpix % step;
                if d < prevbinmargin || d > nextbinmargin {
                    dx += offset;
                    dy += offset;
                    for _ in 0..subpix {
                        let mut dx1 = dx;
                        let dy2 = dy * dy;
                        for _ in 0..subpix {
                            let j = ((dx1 * dx1 + dy2).sqrt() * stepdens) as i64;
                            if (j as usize) < n && j >= 0 {
                                sum[j as usize] += scale2 * pix;
                            }
                            dx1 += scale;
                        }
                        dy += scale;
                    }
                } else {
                    let j = (rpix * stepdens) as i64;
                    if (j as usize) < n && j >= 0 {
                        sum[j as usize] += pix;
                    }
                }
            }
        }
    }
    sum
}

/// `sep.sum_circle(data, x, y, r, subpix)` for one position, without noise or mask: the flux, the
/// pixels on the rim sampled `subpix` x `subpix` times, and the flags.
pub fn sum_circle(data: &[f32], w: usize, h: usize, x: f64, y: f64, r: f64, subpix: i64) -> (f64, i16) {
    let (wi, hi) = (w as i64, h as i64);
    let mut flag = 0i16;
    let scale = 1.0 / subpix as f64;
    let scale2 = scale * scale;
    let offset = 0.5 * (scale - 1.0);
    let r2 = r * r;
    let r_in = (r - 0.7072).max(0.0);
    // the box is the one of the circle itself, not of its rim
    let (r_in2, r_out) = (r_in * r_in, r + 0.7072);
    let r_out2 = r_out * r_out;
    let (xmin, xmax, ymin, ymax) = boxextent(x, y, r, r, wi, hi, &mut flag);
    let mut total = 0.0f64;
    for iy in ymin..ymax {
        let pos = (iy % hi) * wi;
        for ix in xmin..xmax {
            let mut dx = ix as f64 - x;
            let mut dy = iy as f64 - y;
            let rpix2 = dx * dx + dy * dy;
            if rpix2 < r_out2 {
                let mut overlap = 1.0f64;
                if rpix2 > r_in2 {
                    dx += offset;
                    dy += offset;
                    overlap = 0.0;
                    for _ in 0..subpix {
                        let mut dx1 = dx;
                        let dy2 = dy * dy;
                        for _ in 0..subpix {
                            if dx1 * dx1 + dy2 < r2 {
                                overlap += scale2;
                            }
                            dx1 += scale;
                        }
                        dy += scale;
                    }
                }
                total += f64::from(data[(pos + ix) as usize]) * overlap;
            }
        }
    }
    (total, flag)
}

/// `inverse`: the radius at which the cumulative profile reaches `ytarg`.
fn inverse(xmax: f64, y: &[f64], ytarg: f64) -> f64 {
    let n = y.len();
    let step = xmax / n as f64;
    let mut i = 0usize;
    while i < n && y[i] < ytarg {
        i += 1;
    }
    if i == 0 {
        if ytarg <= 0.0 || y[0] == 0.0 {
            return 0.0;
        }
        return step * ytarg / y[0];
    }
    if i == n {
        return xmax;
    }
    step * (i as f64 + (ytarg - y[i - 1]) / (y[i] - y[i - 1]))
}

/// `sep.flux_radius(data, x, y, rmax, frac, normflux, subpix)` for one position: the radius
/// holding `frac` of `normflux` (of the flux inside `rmax` when not given), and the flags.
#[allow(clippy::too_many_arguments)]
pub fn flux_radius(
    data: &[f32],
    w: usize,
    h: usize,
    x: f64,
    y: f64,
    rmax: f64,
    frac: f64,
    normflux: Option<f64>,
    subpix: i64,
) -> (f64, i16) {
    let mut flag = 0i16;
    let mut sum = sum_circann_multi(data, w as i64, h as i64, x, y, rmax, FLUX_RADIUS_BUFSIZE, subpix, &mut flag);
    for i in 1..FLUX_RADIUS_BUFSIZE {
        sum[i] += sum[i - 1];
    }
    let f = normflux.unwrap_or(sum[FLUX_RADIUS_BUFSIZE - 1]);
    (inverse(rmax, &sum, frac * f), flag)
}
