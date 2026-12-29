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

//! Catalog Background Extraction: the gradient of an image against a reference of the same sky.

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Image, Result};

/// The options of the extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CbeOptions {
    /// Leave the cells of the bright stars, and a margin around them, out of the model.
    pub protect_stars: bool,
    /// Return the gradient map instead of the corrected image.
    pub output_gradient_map: bool,
    /// The size of the smallest gradient that is modelled, in pixels of the image (16 to 1024).
    pub smoothing: i32,
}

impl Default for CbeOptions {
    fn default() -> Self {
        Self { protect_stars: true, output_gradient_map: false, smoothing: 256 }
    }
}

/// What the extraction found in one channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CbeMatch {
    /// The brightness of the image for one unit of the reference.
    pub scale: f64,
    /// How well the structures of the reference are found in the image, from -1 to 1.
    pub correlation: f64,
}

/// Cells on the longer side of the grid the model is built on.
const CELLS: usize = 192;
/// How far the brightness of a structure can differ from the scaled reference: a survey has
/// another filter and a response of its own, so this part of a structure counts as uncertainty.
const MISMATCH: f64 = 0.35;
/// The least weight of a cell on the brightest structures.
const LEAST_TRUST: f64 = 0.03;
/// The weight under which the multiscale term gives way to the surface.
const SURFACE_WEIGHT: f64 = 0.05;
/// The terms of the surface, a polynomial of the second degree.
const TERMS: usize = 6;

/// A small plane of `f64`, the grid of the cells.
#[derive(Clone)]
struct Grid {
    w: usize,
    h: usize,
    v: Vec<f64>,
}

impl Grid {
    fn map(&self, f: impl Fn(usize, f64) -> f64) -> Grid {
        Grid { w: self.w, h: self.h, v: self.v.iter().enumerate().map(|(i, &v)| f(i, v)).collect() }
    }

    /// Gaussian blur of `sigma` cells; the edge cells are repeated outside.
    fn blur(&self, sigma: f64) -> Grid {
        let r = (3.0 * sigma).ceil().max(1.0) as isize;
        let mut kernel: Vec<f64> = (-r..=r).map(|d| (-(d * d) as f64 / (2.0 * sigma * sigma)).exp()).collect();
        let sum: f64 = kernel.iter().sum();
        kernel.iter_mut().for_each(|k| *k /= sum);
        let pass = |src: &[f64], w: usize, h: usize| -> Vec<f64> {
            // Written transposed, so that two passes give the plane back in its own order.
            let columns = crate::parx::task_range(w, |x| {
                (0..h)
                    .map(|y| {
                        kernel
                            .iter()
                            .enumerate()
                            .map(|(i, k)| k * src[y * w + (x as isize + i as isize - r).clamp(0, w as isize - 1) as usize])
                            .sum()
                    })
                    .collect::<Vec<f64>>()
            });
            columns.concat()
        };
        let t = pass(&self.v, self.w, self.h);
        Grid { w: self.w, h: self.h, v: pass(&t, self.h, self.w) }
    }

    /// The value at a point in cells, linear between the centres and past the first and last one.
    fn at(&self, x: f64, y: f64) -> f64 {
        let part = |p: f64, n: usize| {
            let i = (p.floor().max(0.0) as usize).min(n.saturating_sub(2));
            (i, (i + 1).min(n - 1), p - i as f64)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (part(x, self.w), part(y, self.h));
        let row = |y: usize| self.v[y * self.w + x0] * (1.0 - fx) + self.v[y * self.w + x1] * fx;
        row(y0) * (1.0 - fy) + row(y1) * fy
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mid = v.len() / 2;
    *v.select_nth_unstable_by(mid, f64::total_cmp).1
}

/// The standard deviation from the median absolute deviation.
fn robust_sigma(v: &[f64]) -> f64 {
    let m = median(v.to_vec());
    1.4826 * median(v.iter().map(|x| (x - m).abs()).collect())
}

/// The median and the maximum of every cell of a plane, on a grid of `gw` x `gh` cells of `cell`
/// pixels of the image, which is `w` x `h`; the plane may have another size and covers the same
/// field. A cell with no data in half of its pixels (zero or not a number) is `None`.
fn cells(
    plane: &[f32],
    (pw, ph): (usize, usize),
    (w, h): (usize, usize),
    cell: usize,
    (gw, gh): (usize, usize),
) -> Vec<Option<(f64, f64)>> {
    let span = |c: usize, n: usize, p: usize| {
        let k = p as f64 / n as f64;
        let from = ((c * cell) as f64 * k).floor() as usize;
        let to = (((c + 1) * cell).min(n) as f64 * k).ceil() as usize;
        let from = from.min(p - 1);
        from..to.clamp(from + 1, p)
    };
    let rows = crate::parx::task_range(gh, |cy| {
        let ys = span(cy, h, ph);
        (0..gw)
            .map(|cx| {
                let xs = span(cx, w, pw);
                let total = xs.len() * ys.len();
                let mut v: Vec<f64> = Vec::with_capacity(total);
                for y in ys.clone() {
                    v.extend(
                        plane[y * pw + xs.start..y * pw + xs.end].iter().filter(|p| p.is_finite() && **p != 0.0).map(|&p| f64::from(p)),
                    );
                }
                if v.is_empty() || v.len() * 2 < total {
                    return None;
                }
                let max = v.iter().copied().fold(f64::MIN, f64::max);
                Some((median(v), max))
            })
            .collect::<Vec<_>>()
    });
    rows.concat()
}

/// Weighted least squares of a polynomial of the second degree on the grid.
fn fit_surface(terms: &[[f64; TERMS]], z: &[f64], weight: &[f64]) -> [f64; TERMS] {
    let mut a = [[0.0f64; TERMS + 1]; TERMS];
    let total: f64 = weight.iter().sum();
    for ((t, &z), &w) in terms.iter().zip(z).zip(weight) {
        if w > 0.0 {
            for (i, row) in a.iter_mut().enumerate() {
                for (slot, tj) in row.iter_mut().zip(t) {
                    *slot += w * t[i] * tj;
                }
                row[TERMS] += w * t[i] * z;
            }
        }
    }
    // A trace of damping keeps the terms that the weighted cells do not tell apart at rest.
    for (i, row) in a.iter_mut().enumerate() {
        row[i] += 1e-9 * total + f64::MIN_POSITIVE;
    }
    for k in 0..TERMS {
        let p = (k..TERMS).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs())).unwrap_or(k);
        a.swap(k, p);
        let pivot = a[k];
        for row in a.iter_mut().skip(k + 1) {
            let f = row[k] / pivot[k];
            for (slot, p) in row.iter_mut().zip(&pivot) {
                *slot -= f * p;
            }
        }
    }
    let mut x = [0.0f64; TERMS];
    for k in (0..TERMS).rev() {
        let tail: f64 = (k + 1..TERMS).map(|j| a[k][j] * x[j]).sum();
        x[k] = (a[k][TERMS] - tail) / a[k][k];
    }
    x
}

/// The cells left once the stars brighter than `limit` are taken out, each with a margin that
/// grows with its brightness, as its halo does.
fn without_stars(valid: &[bool], peaks: &[f64], limit: f64, (gw, gh): (usize, usize)) -> Vec<bool> {
    let mut kept = valid.to_vec();
    for (i, &peak) in peaks.iter().enumerate().filter(|(_, p)| **p > limit) {
        let r = (1.5 + 1.5 * (peak / limit).log2()).min(10.0);
        let reach = r as usize;
        let (cx, cy) = (i % gw, i / gw);
        for y in cy.saturating_sub(reach)..=(cy + reach).min(gh - 1) {
            for x in cx.saturating_sub(reach)..=(cx + reach).min(gw - 1) {
                if (x.abs_diff(cx).pow(2) + y.abs_diff(cy).pow(2)) as f64 <= r * r {
                    kept[y * gw + x] = false;
                }
            }
        }
    }
    kept
}

/// The gradient of one channel, as a plane of the size of the image with a median of zero.
///
/// The image is the true sky plus a gradient. The reference shows the true sky, so its scaled
/// brightness is taken away first; what is left is modelled by a surface of the second degree
/// plus a term that follows the residuals down to the smoothing scale. Where the reference shows
/// a bright structure the residuals are uncertain: they weigh less and the surface prevails.
fn channel_gradient(
    target: &[f32],
    (w, h): (usize, usize),
    sky: &[Option<(f64, f64)>],
    (cell, (gw, gh)): (usize, (usize, usize)),
    opts: CbeOptions,
) -> Result<(Vec<f32>, CbeMatch)> {
    let n = gw * gh;
    let image = cells(target, (w, h), (w, h), cell, (gw, gh));
    let mut valid: Vec<bool> = image.iter().zip(sky).map(|(a, b)| a.is_some() && b.is_some()).collect();
    if valid.iter().filter(|v| **v).count() < (n / 10).max(TERMS) {
        return Err(Error::param("reference", "The reference does not cover this field: choose another survey."));
    }
    let known = |values: &[Option<(f64, f64)>]| -> Grid {
        let fill = median(values.iter().zip(&valid).filter(|(_, ok)| **ok).filter_map(|(v, _)| v.map(|v| v.0)).collect());
        Grid { w: gw, h: gh, v: values.iter().zip(&valid).map(|(v, ok)| if *ok { v.map_or(fill, |v| v.0) } else { fill }).collect() }
    };
    let (d, r) = (known(&image), known(sky));

    if opts.protect_stars {
        let peaks: Vec<f64> = image.iter().map(|c| c.map_or(0.0, |c| c.1 - c.0)).collect();
        let seen: Vec<f64> = peaks.iter().zip(&valid).filter(|(_, ok)| **ok).map(|(p, _)| *p).collect();
        let mut limit = median(seen.clone()) + 15.0 * robust_sigma(&seen).max(1e-9);
        // A crowded field raises the limit until half of the cells is left for the model.
        for _ in 0..16 {
            let kept = without_stars(&valid, &peaks, limit, (gw, gh));
            if kept.iter().filter(|v| **v).count() * 2 >= valid.iter().filter(|v| **v).count() {
                valid = kept;
                break;
            }
            limit *= 1.5;
        }
    }
    let used = |v: &[f64]| -> Vec<f64> { v.iter().zip(&valid).filter(|(_, ok)| **ok).map(|(v, _)| *v).collect() };

    // The brightness above the darkest sky of the reference, and the scale between the two images
    // from the structures of middle size, where a gradient has no part.
    let floor = {
        let mut v = used(&r.v);
        v.sort_unstable_by(f64::total_cmp);
        v[v.len() / 10]
    };
    let excess = r.map(|_, v| (v - floor).max(0.0));
    let middle = |g: &Grid| {
        let (fine, broad) = (g.blur(1.5), g.blur(10.0));
        used(&fine.map(|i, v| v - broad.v[i]).v)
    };
    let (a, b) = (middle(&d), middle(&excess));
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let (ab, aa, bb) = (dot(&a, &b), dot(&a, &a), dot(&b, &b));
    let (scale, correlation) = if aa > 0.0 && bb > 0.0 { ((ab / bb).max(0.0), ab / (aa * bb).sqrt()) } else { (0.0, 0.0) };

    let smooth = d.blur(1.5);
    let noise = (1.2 * robust_sigma(&used(&d.map(|i, v| v - smooth.v[i]).v))).max(1e-9);
    // Only the part of the brightness that the two images share is taken away. A survey can be
    // saturated or have a background of its own: then the structures are left to the weights,
    // which know them from the contrast of the two images even where the scale finds nothing.
    let shared = scale * correlation.max(0.0).powi(2);
    let contrast = |v: Vec<f64>| {
        let mut v = v;
        v.sort_unstable_by(f64::total_cmp);
        v[(v.len() - 1) * 95 / 100] - v[(v.len() - 1) / 10]
    };
    let shown = contrast(used(&excess.v));
    let depth = if shown > 0.0 { scale.max(contrast(used(&d.v)) / shown) } else { scale };
    let trust = |e: f64| (1.0 / (1.0 + (MISMATCH * depth * e / (3.0 * noise)).powi(2))).max(LEAST_TRUST);
    let base: Vec<f64> = excess.v.iter().zip(&valid).map(|(e, ok)| if *ok { trust(*e) } else { 0.0 }).collect();
    let z: Vec<f64> = d.v.iter().zip(&excess.v).map(|(d, e)| d - shared * e).collect();
    let at = |i: usize, n: usize| if n > 1 { 2.0 * i as f64 / (n - 1) as f64 - 1.0 } else { 0.0 };
    let terms: Vec<[f64; TERMS]> = (0..n)
        .map(|i| {
            let (x, y) = (at(i % gw, gw), at(i / gw, gh));
            [1.0, x, y, x * x, y * y, x * y]
        })
        .collect();
    // The surface, fitted again with the weights of its own residuals.
    let mut weight = base.clone();
    let mut surface = vec![0.0f64; n];
    for _ in 0..12 {
        let c = fit_surface(&terms, &z, &weight);
        surface = terms.iter().map(|t| t.iter().zip(&c).map(|(t, c)| t * c).sum()).collect();
        let left: Vec<f64> = z.iter().zip(&surface).map(|(z, s)| z - s).collect();
        let clean: Vec<f64> = left.iter().zip(&base).filter(|(_, b)| **b > 0.3).map(|(l, _)| *l).collect();
        let spread = robust_sigma(&if clean.len() > 20 { clean } else { used(&left) }).max(noise);
        weight = base.iter().zip(&left).map(|(b, l)| b / (1.0 + (l / (3.0 * spread)).powi(2))).collect();
    }
    let sigma = (f64::from(opts.smoothing.clamp(16, 1024)) / cell as f64).max(0.5);
    let plane = |v: Vec<f64>| Grid { w: gw, h: gh, v };
    // The multiscale term: what the surface leaves, followed from wide scales down to the
    // smoothing scale, which has a second pass for the part that a blur rounds off. A cell that
    // stands out of its own surroundings is an object that the reference lacks, so it counts less.
    let average = |v: &[f64], weight: &[f64], sigma: f64, rest: f64| -> Vec<f64> {
        let pull = plane(v.iter().zip(weight).map(|(v, w)| v * w).collect()).blur(sigma);
        let mass = plane(weight.to_vec()).blur(sigma);
        pull.v.iter().zip(&mass.v).map(|(p, m)| p / (m + rest)).collect()
    };
    let mut model = surface;
    for factor in [4.0, 2.0, 1.0, 1.0] {
        if factor > 1.0 && factor * sigma > CELLS as f64 / 2.0 {
            continue;
        }
        let left: Vec<f64> = z.iter().zip(&model).map(|(z, m)| z - m).collect();
        let mut weight = base.clone();
        for _ in 0..2 {
            let near = average(&left, &weight, 3.0, 1e-6);
            let off: Vec<f64> = left.iter().zip(&near).map(|(l, n)| l - n).collect();
            let spread = robust_sigma(&used(&off)).max(noise);
            weight = base.iter().zip(&off).map(|(b, o)| b / (1.0 + (o / (3.0 * spread)).powi(2))).collect();
        }
        let term = average(&left, &weight, factor * sigma, SURFACE_WEIGHT);
        model.iter_mut().zip(&term).for_each(|(m, t)| *m += t);
    }
    let model = plane(model);
    let level = median(model.v.clone());

    let mut out = vec![0.0f32; w * h];
    let k = 1.0 / cell as f64;
    crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
        for (x, slot) in row.iter_mut().enumerate() {
            *slot = (model.at((x as f64 + 0.5) * k - 0.5, (y as f64 + 0.5) * k - 0.5) - level) as f32;
        }
    });
    Ok((out, CbeMatch { scale, correlation }))
}

/// The gradient of every channel of `target` against `reference`, an image of the same field of
/// any size; a reference with one channel serves them all.
pub fn compute_gradient_map(target: &Image, reference: &Image, opts: CbeOptions) -> Result<(Image, Vec<CbeMatch>)> {
    let (w, h, channels) = (target.width(), target.height(), target.channels());
    let size = (reference.width(), reference.height());
    let mut data = Vec::with_capacity(w * h * channels);
    let mut found = Vec::with_capacity(channels);
    let cell = w.max(h).div_ceil(CELLS).max(1);
    let grid = (w.div_ceil(cell), h.div_ceil(cell));
    let skies: Vec<_> = reference.planes().take(channels).map(|r| cells(r, size, (w, h), cell, grid)).collect();
    for (plane, c) in target.planes().zip(0..) {
        let sky = &skies[skies.len().saturating_sub(1).min(c)];
        let (gradient, m) = channel_gradient(plane, (w, h), sky, (cell, grid), opts)?;
        data.extend(gradient);
        found.push(m);
    }
    Ok((Image::from_planar(w, h, channels, data)?, found))
}

/// Subtract the gradient, or put its map in place of the image. The pixels without data (zero)
/// stay as they are.
pub fn extract(target: &mut Image, reference: &Image, opts: CbeOptions) -> Result<Vec<CbeMatch>> {
    let (gradient, found) = compute_gradient_map(target, reference, opts)?;
    if opts.output_gradient_map {
        let meta = target.meta.clone();
        *target = gradient;
        target.meta = meta;
        return Ok(found);
    }
    crate::parx::each_mut_zip(target.data_mut(), gradient.data(), |t, g| {
        if *t != 0.0 {
            *t -= *g;
        }
    });
    Ok(found)
}

/// `CBEDialog::onHiPSImageReady`: the survey cutout reprojected onto the grid of the target.
///
/// The grid is the one of the target, reduced to `max_dim` on its longer side with the aspect
/// ratio kept, because the gradient is heavily smoothed and the dialog does not spend the CPU of
/// a full resolution reprojection. Each output pixel goes through the solution of the target and
/// back through the solution of the cutout; the value is the bilinear sample around the landing
/// point, and a pixel that lands outside the cutout, or on the other half of the sky, stays at
/// zero. The result carries the metadata of the target, as the dialog sets it.
pub fn align_reference_to_target(
    target: &Image,
    target_wcs: &Wcs,
    reference: &Image,
    reference_wcs: &Wcs,
    max_dim: usize,
) -> Result<Image> {
    let (tw, th) = (target.width(), target.height());
    let (mut w, mut h) = (tw, th);
    if max_dim > 0 && (tw > max_dim || th > max_dim) {
        let scale = (max_dim as f64 / tw as f64).min(max_dim as f64 / th as f64);
        w = ((tw as f64 * scale).round() as usize).max(1);
        h = ((th as f64 * scale).round() as usize).max(1);
    }
    let (step_x, step_y) = (tw as f64 / w as f64, th as f64 / h as f64);
    let (rw, rh, rc) = (reference.width(), reference.height(), reference.channels());
    let planes: Vec<&[f32]> = reference.planes().collect();
    // A row of every plane, one after the other: the place in the reference is the same for all.
    let mut rows = vec![0.0f32; w * h * rc];
    crate::parx::chunks_mut_enum(&mut rows[..], (w * rc).max(1), |y, row| {
        let ty = y as f64 * step_y;
        for x in 0..w {
            let tx = x as f64 * step_x;
            // The dialog works with zero based pixels; the solutions of this port are one based.
            let Some([ra, dec]) = target_wcs.pixel_to_world([tx + 1.0, ty + 1.0]) else {
                continue;
            };
            let Some([px, py]) = reference_wcs.world_to_pixel(ra, dec) else {
                continue;
            };
            // Zero based, as the arrays are. The round trip through the tangent plane lands a
            // hair outside the first row or column for pixels that sit exactly on the edge of the
            // cutout, so a landing point within a billionth of a pixel is pulled back in.
            const EPS: f64 = 1e-9;
            let (mut px, mut py) = (px - 1.0, py - 1.0);
            if px < 0.0 && px > -EPS {
                px = 0.0;
            }
            if py < 0.0 && py > -EPS {
                py = 0.0;
            }
            let (ix, iy) = (px.floor(), py.floor());
            if !(ix >= 0.0 && ix < (rw as f64 - 1.0) && iy >= 0.0 && iy < (rh as f64 - 1.0)) {
                continue;
            }
            let (ix, iy) = (ix as usize, iy as usize);
            let (fx, fy) = (px - ix as f64, py - iy as f64);
            let (w00, w10, w01, w11) = ((1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy);
            for (c, plane) in planes.iter().enumerate() {
                let (v00, v10, v01, v11) =
                    (plane[iy * rw + ix], plane[iy * rw + ix + 1], plane[(iy + 1) * rw + ix], plane[(iy + 1) * rw + ix + 1]);
                row[c * w + x] = v00 * w00 as f32 + v10 * w10 as f32 + v01 * w01 as f32 + v11 * w11 as f32;
            }
        }
    });
    let mut data = vec![0.0f32; w * h * rc];
    crate::parx::chunks_mut_enum(&mut data[..], w.max(1), |i, row| row.copy_from_slice(&rows[(i % h * rc + i / h) * w..][..w]));
    drop(rows);
    let mut out = Image::from_planar(w, h, rc, data)?;
    out.meta = target.meta.clone();
    Ok(out)
}

/// `ReferenceAlignDialog::rebuildBuffer`: the reference flipped and rotated about its centre.
///
/// The dialog flips the reference horizontally and vertically when asked, rotates it about the
/// centre of the canvas, sampling bilinearly and leaving the pixels that fall outside at zero,
/// and then crops the canvas back to the field of view by removing the padding region, centred.
/// `padding` is the factor the cutout was grown by: the dialog of the CBE chain passes 1.0, so it
/// crops nothing, and the preview of a padded cutout passes 2.0.
pub fn reference_align(reference: &Image, flip_h: bool, flip_v: bool, rotate_deg: f64, padding: f64) -> Result<Image> {
    let (w, h, c) = (reference.width(), reference.height(), reference.channels());
    let planes: Vec<&[f32]> = reference.planes().collect();
    let mut flipped = vec![0.0f32; w * h * c];
    for (ch, plane) in planes.iter().enumerate() {
        crate::parx::chunks_exact_mut_enum(&mut flipped[ch * w * h..(ch + 1) * w * h], w, |y, row| {
            let sy = if flip_v { h - 1 - y } else { y };
            for (x, slot) in row.iter_mut().enumerate() {
                let sx = if flip_h { w - 1 - x } else { x };
                *slot = plane[sy * w + sx];
            }
        });
    }
    let rotated = if rotate_deg == 0.0 {
        flipped
    } else {
        // The inverse of getRotationMatrix2D, sampled as warpAffine does with INTER_LINEAR.
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        let (sin, cos) = rotate_deg.to_radians().sin_cos();
        let mut out = vec![0.0f32; w * h * c];
        for ch in 0..c {
            let p = &flipped[ch * w * h..(ch + 1) * w * h];
            crate::parx::chunks_exact_mut_enum(&mut out[ch * w * h..(ch + 1) * w * h], w, |y, row| {
                let dy = y as f64 - cy;
                for (x, slot) in row.iter_mut().enumerate() {
                    let dx = x as f64 - cx;
                    let px = cos * dx - sin * dy + cx;
                    let py = sin * dx + cos * dy + cy;
                    if px < 0.0 || py < 0.0 || px > (w as f64 - 1.0) || py > (h as f64 - 1.0) {
                        continue;
                    }
                    let (ix, iy) = (px.floor(), py.floor());
                    let (ix, iy) = ((ix as usize).min(w - 1), (iy as usize).min(h - 1));
                    let (fx, fy) = (px - ix as f64, py - iy as f64);
                    let (x1, y1) = ((ix + 1).min(w - 1), (iy + 1).min(h - 1));
                    let (w00, w10, w01, w11) = ((1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy);
                    *slot = (p[iy * w + ix] as f64 * w00
                        + p[iy * w + x1] as f64 * w10
                        + p[y1 * w + ix] as f64 * w01
                        + p[y1 * w + x1] as f64 * w11) as f32;
                }
            });
        }
        out
    };
    let pad = if padding.is_finite() && padding > 0.0 { padding } else { 1.0 };
    let crop_w = ((w as f64 / pad).round() as usize).min(w);
    let crop_h = ((h as f64 / pad).round() as usize).min(h);
    if crop_w == w && crop_h == h {
        let mut out = Image::from_planar(w, h, c, rotated)?;
        out.meta = reference.meta.clone();
        return Ok(out);
    }
    let (start_x, start_y) = ((w - crop_w) / 2, (h - crop_h) / 2);
    let mut out = vec![0.0f32; crop_w * crop_h * c];
    for ch in 0..c {
        crate::parx::chunks_exact_mut_enum(&mut out[ch * crop_w * crop_h..(ch + 1) * crop_w * crop_h], crop_w, |y, row| {
            let src = ch * w * h + (start_y + y) * w + start_x;
            row.copy_from_slice(&rotated[src..src + crop_w]);
        });
    }
    let mut img = Image::from_planar(crop_w, crop_h, c, out)?;
    img.meta = reference.meta.clone();
    Ok(img)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::unreachable)]
mod tests {
    use super::*;

    fn plane_image(w: usize, h: usize, c: usize, f: impl Fn(usize, usize, usize) -> f32) -> Image {
        let mut img = Image::new(w, h, c).unwrap_or_else(|_| Image::filled(1, 1, c, 0.0).unwrap_or_else(|_| unreachable!()));
        for ch in 0..c {
            for y in 0..h {
                for x in 0..w {
                    let _ = img.set(x, y, ch, f(x, y, ch));
                }
            }
        }
        img
    }

    fn wcs_at(crval: [f64; 2], crpix: [f64; 2]) -> Wcs {
        // 1 arcminute pixels, north up, east left: the standard orientation.
        let s = 1.0 / 60.0;
        Wcs { crval, crpix, cd: [-s, 0.0, 0.0, s], sip_a: Vec::new(), sip_b: Vec::new(), sip_ap: Vec::new(), sip_bp: Vec::new() }
    }

    #[test]
    fn the_cutout_is_reprojected_onto_the_grid_of_the_target() {
        let reference = plane_image(64, 64, 1, |x, y, _| (x * 64 + y) as f32);
        let wcs = wcs_at([100.0, 20.0], [32.5, 32.5]);
        // The same solution on both sides: the landing point of every pixel is the pixel itself.
        let out = align_reference_to_target(&reference, &wcs, &reference, &wcs, 2048).unwrap_or_else(|_| reference.clone());
        assert_eq!((out.width(), out.height()), (64, 64));
        // An identical solution is the identity. The last column and the last row sit on the
        // edge of the cutout, where the bilinear sample has no neighbour after it, so they are
        // left out of the comparison as the dialog leaves them to the round trip.
        for y in 0..63usize {
            for x in 0..63usize {
                let got = out.get(x, y, 0).unwrap_or(f32::NAN);
                let want = reference.get(x, y, 0).unwrap_or(f32::NAN);
                assert!((got - want).abs() < 1e-3, "pixel {x},{y}: {got} against {want}");
            }
        }
        // The reference sits four pixels to the east: the sample of the target pixel lands four
        // pixels later in the cutout, so the cutout is shifted left.
        let shifted = wcs_at([100.0, 20.0], [36.5, 32.5]);
        let out = align_reference_to_target(&reference, &wcs, &reference, &shifted, 2048).unwrap_or_else(|_| reference.clone());
        // The last row and the last column of the cutout have no pixel after them to interpolate
        // towards, so they are outside the comparison, as they are outside the bilinear sample.
        for y in 0..62usize {
            for x in 0..58usize {
                let got = out.get(x, y, 0).unwrap_or(f32::NAN);
                let want = reference.get(x + 4, y, 0).unwrap_or(f32::NAN);
                assert!((got - want).abs() < 1e-3, "pixel {x},{y}: {got} against {want}");
            }
            assert_eq!(out.get(61, y, 0), Some(0.0), "the last columns fall outside the cutout");
            assert_eq!(out.get(63, y, 0), Some(0.0), "the last columns fall outside the cutout");
        }
    }

    #[test]
    fn the_reprojection_caps_the_grid_and_zeroes_what_falls_outside() {
        let target = plane_image(100, 40, 1, |_, _, _| 0.0);
        let reference = plane_image(32, 32, 1, |_, _, _| 0.25);
        let target_wcs = wcs_at([10.0, 10.0], [50.5, 20.5]);
        let reference_wcs = wcs_at([10.0, 10.0], [16.5, 16.5]);
        let out = align_reference_to_target(&target, &target_wcs, &reference, &reference_wcs, 50).unwrap();
        assert_eq!((out.width(), out.height()), (50, 20), "the longer side is capped keeping the aspect ratio");
        let centre = out.get(25, 10, 0).unwrap_or(f32::NAN);
        assert!((centre - 0.25).abs() < 1e-6, "the centre is covered by the cutout: {centre}");
        assert_eq!(out.get(1, 1, 0), Some(0.0), "the corners of the target are outside the small cutout");
    }

    #[test]
    fn the_alignment_dialog_flips_rotates_and_crops_the_padding_away() {
        let img = plane_image(8, 8, 1, |x, y, _| (x + 10 * y) as f32);
        let same = reference_align(&img, false, false, 0.0, 1.0).unwrap();
        assert_eq!(same.data(), img.data(), "no flip, no rotation and no crop is the identity");
        let mirrored = reference_align(&img, true, false, 0.0, 1.0).unwrap();
        assert_eq!(mirrored.get(0, 0, 0), img.get(7, 0, 0), "a horizontal flip mirrors the columns");
        let upside = reference_align(&img, false, true, 0.0, 1.0).unwrap();
        assert_eq!(upside.get(0, 0, 0), img.get(0, 7, 0), "a vertical flip mirrors the rows");
        // A right angle about the centre of an even canvas keeps the corners of the content.
        let quarter = reference_align(&img, false, false, 90.0, 1.0).unwrap();
        assert_eq!((quarter.width(), quarter.height()), (8, 8));
        let centre = quarter.get(4, 4, 0).unwrap_or(f32::NAN);
        assert!((centre - 37.0).abs() <= 10.0, "the centre stays covered: {centre}");
        // The padding crop keeps the middle half of the canvas.
        let cropped = reference_align(&img, false, false, 0.0, 2.0).unwrap();
        assert_eq!((cropped.width(), cropped.height()), (4, 4));
        assert_eq!(cropped.get(0, 0, 0), img.get(2, 2, 0));
    }

    /// A field with a wide nebula and stars, and the same field with a gradient on top.
    fn field(w: usize, h: usize, gradient: impl Fn(f32, f32) -> f32) -> (Image, Image) {
        let sky = |x: usize, y: usize| {
            let (dx, dy) = (x as f32 - 0.65 * w as f32, y as f32 - 0.4 * h as f32);
            let star = if x % 37 < 2 && y % 41 < 2 { 0.4 } else { 0.0 };
            let grain = ((x * 7919 + y * 104_729) % 101) as f32 * 1e-5;
            0.05 + 0.04 * (-(dx * dx + dy * dy) / (0.1 * (w * w) as f32)).exp() + star + grain
        };
        let truth = plane_image(w, h, 1, |x, y, _| sky(x, y));
        let target = plane_image(w, h, 1, |x, y, _| sky(x, y) + gradient(x as f32 / w as f32, y as f32 / h as f32));
        (truth, target)
    }

    /// The spread of what is left of the gradient, in units of the brightness of the image.
    fn left(result: &Image, truth: &Image) -> f64 {
        let d: Vec<f64> = result.data().iter().zip(truth.data()).map(|(a, b)| f64::from(a - b)).collect();
        let mean = d.iter().sum::<f64>() / d.len() as f64;
        (d.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / d.len() as f64).sqrt()
    }

    #[test]
    fn the_gradient_goes_and_the_wide_nebula_stays() {
        // The gradient has a spread of about 0.012; the reference has another scale and level.
        let (truth, mut target) = field(600, 400, |x, y| 0.03 * x + 0.02 * y);
        let reference = plane_image(300, 200, 1, |x, y, _| 0.02 + 0.4 * truth.get(2 * x, 2 * y, 0).unwrap());
        let before = left(&target, &truth);
        let found = extract(&mut target, &reference, CbeOptions::default()).unwrap();
        let after = left(&target, &truth);
        assert!(after < before * 0.1, "{after} of {before}");
        assert!((found[0].scale - 2.5).abs() < 0.15, "{found:?}");
        assert!(found[0].correlation > 0.9, "{found:?}");
    }

    #[test]
    fn a_small_smoothing_scale_follows_a_local_gradient() {
        let glow = |x: f32, y: f32| 0.04 * (-(x * x + y * y) / 0.06).exp();
        let residual = |smoothing: i32| {
            let (truth, mut target) = field(600, 400, glow);
            extract(&mut target, &truth, CbeOptions { smoothing, ..CbeOptions::default() }).unwrap();
            left(&target, &truth)
        };
        let (fine, broad) = (residual(16), residual(1024));
        assert!(fine < 0.8 * broad, "{fine} against {broad}");
    }

    #[test]
    fn the_halo_of_a_bright_star_stays_out_of_the_model() {
        let (truth, _) = field(600, 400, |_, _| 0.0);
        let mut target = truth.clone();
        for y in 0..400 {
            for x in 0..600 {
                let r2 = (x as f32 - 200.0).powi(2) + (y as f32 - 200.0).powi(2);
                let _ = target.set(x, y, 0, truth.get(x, y, 0).unwrap() + 0.9 * (-r2 / 18.0).exp() + 0.02 * (-r2 / 1500.0).exp());
            }
        }
        let depth = |protect_stars: bool| {
            let opts = CbeOptions { protect_stars, smoothing: 16, ..CbeOptions::default() };
            let at = |image: &Image| f64::from(compute_gradient_map(image, &truth, opts).unwrap().0.get(200, 200, 0).unwrap());
            (at(&target) - at(&truth)).abs()
        };
        assert!(depth(true) < 0.6 * depth(false), "{} against {}", depth(true), depth(false));
    }

    #[test]
    fn the_map_is_centred_and_the_empty_borders_stay_black() {
        let (truth, mut target) = field(300, 200, |x, _| 0.05 * x);
        for y in 0..200 {
            for x in 0..10 {
                let _ = target.set(x, y, 0, 0.0);
            }
        }
        let opts = CbeOptions { output_gradient_map: true, ..CbeOptions::default() };
        let mut map = target.clone();
        extract(&mut map, &truth, opts).unwrap();
        let (a, b) = (map.get(20, 100, 0).unwrap(), map.get(290, 100, 0).unwrap());
        assert!(a < -0.01 && b > 0.01, "{a} {b}");
        extract(&mut target, &truth, CbeOptions::default()).unwrap();
        assert_eq!(target.get(5, 100, 0), Some(0.0));
    }

    #[test]
    fn a_reference_without_the_field_is_refused() {
        let (_, mut target) = field(120, 80, |x, _| 0.05 * x);
        let before = target.data().to_vec();
        assert!(extract(&mut target, &plane_image(60, 40, 3, |_, _, _| 0.0), CbeOptions::default()).is_err());
        assert_eq!(target.data(), &before[..]);
    }
}
