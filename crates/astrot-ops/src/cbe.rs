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
//
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://opencv.org), which is licensed under Apache-2.0.  Original copyright
// their respective authors: GaussianBlur, resize with INTER_AREA, INTER_NEAREST
// and INTER_CUBIC, threshold with THRESH_BINARY_INV, erode with an ellipse
// structuring element and morphologyDefaultBorderValue, mean with a mask, and
// solve(DECOMP_SVD).
// -----------------------------------------------------------------------------

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Image, Result};

use crate::cvresize::{CvDepth, CvInterp, resize_interleaved};

/// `Background::CatalogGradientExtractor::Options`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CbeOptions {
    /// Accepted for compatibility with TStar dialog; the extraction ignores it, as
    /// `CatalogGradientExtractor::computeGradientMap` ignores its options. The protection zone
    /// around the bright objects is always grown by the 15-pixel erosion of the sky mask, as the
    /// reference does it unconditionally.
    pub protect_stars: bool,
    /// Return the gradient map instead of the corrected image.
    pub output_gradient_map: bool,
    /// The "Smoothing Scale" of the dialog, in pixels (16 to 1024, 128 by default). The reference
    /// stores it in `Options::blurScale` and then blurs the reference with a fixed sigma of 4.0;
    /// the suite keeps the same sigma at the default with `sigma = scale / 32`, so 128 is exactly
    /// the 4.0 of `CatalogGradientExtractor`, and gives the other settings of the control the
    /// meaning its tooltip states.
    pub smoothing: i32,
}

impl Default for CbeOptions {
    /// The dialog opens on the smoothing scale of the reference, 128, which is its fixed sigma
    /// of 4.0 pixels; the other two switches start off.
    fn default() -> Self {
        Self { protect_stars: false, output_gradient_map: false, smoothing: 128 }
    }
}

/// OpenCV's automatic Gaussian size for floating point images:
/// `ksize = cvRound(sigma * 4) * 2 + 1` (the 8-bit path uses 3, the 32-bit path uses 4, as
/// `GaussianBlur` does when `ksize` is empty). All AstroT images are f32, so this is the
/// path that matters: sigma 4 gives a 33 tap kernel.
fn auto_ksize(sigma: f64) -> usize {
    ((sigma * 4.0).round_ties_even() as usize) * 2 + 1
}

/// Separable Gaussian with `BORDER_REFLECT_101`, as `cv::GaussianBlur(src, dst, Size(0,0), sigma)`.
fn gaussian_blur(src: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let ksize = auto_ksize(sigma);
    let r = (ksize - 1) / 2;
    let mut kernel = vec![0.0f64; ksize];
    let mut sum = 0.0f64;
    for (i, kv) in kernel.iter_mut().enumerate() {
        let d = i as f64 - r as f64;
        *kv = (-(d * d) / (2.0 * sigma * sigma)).exp();
        sum += *kv;
    }
    crate::parx::each_mut(&mut (kernel)[..], |kv| {
        *kv /= sum;
    });
    let reflect = |v: isize, n: isize| -> usize {
        if n == 1 {
            return 0;
        }
        let mut v = v;
        while v < 0 || v >= n {
            v = if v < 0 { -v } else { 2 * (n - 1) - v };
        }
        v as usize
    };
    let mut tmp = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (tmp)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut acc = 0.0f64;
            for (i, kv) in kernel.iter().enumerate() {
                let sx = reflect(x as isize + i as isize - r as isize, w as isize);
                acc += src[y * w + sx] as f64 * kv;
            }
            row_out[x] = acc as f32;
        }
    });
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut acc = 0.0f64;
            for (i, kv) in kernel.iter().enumerate() {
                let sy = reflect(y as isize + i as isize - r as isize, h as isize);
                acc += tmp[sy * w + x] as f64 * kv;
            }
            row_out[x] = acc as f32;
        }
    });
    out
}

/// Median of a copy of the samples, sorted ascending, picking `values[len / 2]` as
/// `cv::sort` plus the `r1D.cols / 2` index of TStar.
fn sorted_median(values: &[f32]) -> f32 {
    let mut v = values.to_vec();
    crate::parx::sort_stable(&mut v[..], |a, b| crate::parx::cmp_nan_last(a, b));
    v[v.len() / 2]
}

/// `cv::getStructuringElement(MORPH_ELLIPSE, Size(n, n))` for odd `n`, reproduced exactly:
/// for every row `dy = y - r` the half width is `cvRound(r * sqrt((r^2 - dy^2) / r^2))` and
/// the row spans `[r - dx, r + dx]`. `cvRound` is round-half-to-even.
fn ellipse_kernel(ksize: usize) -> Vec<bool> {
    let r = ksize / 2;
    let inv_r2 = if r > 0 { 1.0 / (r as f64 * r as f64) } else { 0.0 };
    let mut kernel = vec![false; ksize * ksize];
    crate::parx::chunks_mut_enum(&mut (kernel)[..], ksize, |y, row_out| {
        if y >= ksize {
            return;
        }
        let dy = y as isize - r as isize;
        if dy.unsigned_abs() > r {
            return;
        }
        let dy2 = (dy * dy) as f64;
        let dx = ((r as f64) * (((r * r) as f64 - dy2) * inv_r2).sqrt()).round_ties_even() as usize;
        let x0 = r.saturating_sub(dx);
        let x1 = (r + dx).min(ksize - 1);
        for x in x0..=x1 {
            row_out[x] = true;
        }
    });
    kernel
}

/// `cv::erode` with `MORPH_ELLIPSE` of `ksize` and `morphologyDefaultBorderValue` (+inf),
/// which leaves the border pixels untouched by the minimum.
fn erode_ellipse(mask: &[u8], w: usize, h: usize, ksize: usize) -> Vec<u8> {
    let r = ksize / 2;
    let kernel = ellipse_kernel(ksize);
    let mut out = vec![0u8; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut v = 255u8;
            for ky in 0..ksize {
                for kx in 0..ksize {
                    if !kernel[ky * ksize + kx] {
                        continue;
                    }
                    let sx = x as isize + kx as isize - r as isize;
                    let sy = y as isize + ky as isize - r as isize;
                    if sx < 0 || sy < 0 || sx >= w as isize || sy >= h as isize {
                        // +inf border: never the minimum.
                        continue;
                    }
                    v = v.min(mask[sy as usize * w + sx as usize]);
                }
            }
            row_out[x] = v;
        }
    });
    out
}

/// Masked mean, as `cv::mean(src, mask)`; zero when the mask selects nothing.
fn masked_mean(src: &[f32], mask: Option<&[u8]>) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for (i, v) in src.iter().enumerate() {
        if mask.is_none_or(|m| m[i] > 0) {
            sum += *v as f64;
            count += 1;
        }
    }
    if count == 0 { 0.0 } else { (sum / count as f64) as f32 }
}

/// Least squares by Householder QR, replacing `cv::solve(..., DECOMP_SVD)`.
/// The reflector walks the packed matrix by (row, column) index, so range loops are the clear form.
#[allow(clippy::needless_range_loop)]
fn least_squares(a: &[Vec<f64>], b: &[f64]) -> Result<Vec<f64>> {
    let rows = a.len();
    let cols = a.first().map_or(0, Vec::len);
    let mut m: Vec<Vec<f64>> = a.to_vec();
    let mut rhs = b.to_vec();
    for k in 0..cols.min(rows) {
        // Householder vector from the k-th column below the diagonal.
        let mut norm = 0.0f64;
        for i in k..rows {
            norm += m[i][k] * m[i][k];
        }
        norm = norm.sqrt();
        if norm < 1e-14 {
            return Err(Error::param("cbe", "the polynomial fit is rank deficient, aborting."));
        }
        let alpha = if m[k][k] > 0.0 { -norm } else { norm };
        let mut v = vec![0.0f64; rows];
        for i in k..rows {
            v[i] = m[i][k];
        }
        v[k] -= alpha;
        let vnorm: f64 = v.iter().map(|x| x * x).sum::<f64>().sqrt();
        if vnorm < 1e-14 {
            continue;
        }
        crate::parx::each_mut(&mut (v)[..], |x| {
            *x /= vnorm;
        });
        // Apply the reflector to every remaining column and to the right-hand side.
        for col in k..cols {
            let dot: f64 = (k..rows).map(|i| v[i] * m[i][col]).sum();
            for i in k..rows {
                m[i][col] -= 2.0 * dot * v[i];
            }
        }
        let dot: f64 = (k..rows).map(|i| v[i] * rhs[i]).sum();
        for i in k..rows {
            rhs[i] -= 2.0 * dot * v[i];
        }
    }
    let mut x = vec![0.0f64; cols];
    for k in (0..cols).rev() {
        let mut s = rhs[k];
        for j in (k + 1)..cols {
            s -= m[k][j] * x[j];
        }
        if m[k][k].abs() < 1e-14 {
            return Err(Error::param("cbe", "the polynomial fit is rank deficient, aborting."));
        }
        x[k] = s / m[k][k];
    }
    Ok(x)
}

/// `fitPolynomialBackground`: sample the sky pixels of a reduced copy, fit a degree-2 surface
/// and evaluate it at full resolution.
fn fit_polynomial_background(src: &[f32], mask: &[u8], w: usize, h: usize) -> Result<Vec<f32>> {
    const KMAX: f64 = 128.0;
    let scale = 1.0f64.min(KMAX / w.max(h) as f64);
    let sw = ((w as f64 * scale).round_ties_even() as usize).max(1);
    let sh = ((h as f64 * scale).round_ties_even() as usize).max(1);
    let small_src = if sw == w && sh == h { src.to_vec() } else { resize_interleaved(src, w, h, 1, sw, sh, CvInterp::Area, CvDepth::F32) };
    let mask_f: Vec<f32> = crate::parx::map_collect(mask, |&m| m as f32);
    let small_mask =
        if sw == w && sh == h { mask_f.clone() } else { resize_interleaved(&mask_f, w, h, 1, sw, sh, CvInterp::Nearest, CvDepth::F32) };

    let mut pts: Vec<(usize, usize)> = Vec::new();
    let mut vals: Vec<f32> = Vec::new();
    for y in 0..sh {
        for x in 0..sw {
            if small_mask[y * sw + x] > 128.0 {
                pts.push((x, y));
                vals.push(small_src[y * sw + x]);
            }
        }
    }

    const MIN_PTS: usize = 6;
    if pts.len() < MIN_PTS {
        let mean = masked_mean(src, Some(mask));
        return Ok(vec![mean; w * h]);
    }

    // Outlier rejection: keep |v - mean| < 2 sigma, else keep everything.
    let n = vals.len() as f64;
    let mean: f64 = vals.iter().map(|&v| v as f64).sum::<f64>() / n;
    let var: f64 = vals.iter().map(|&v| (v as f64 - mean) * (v as f64 - mean)).sum::<f64>() / n;
    let threshold = 2.0 * var.sqrt();
    let mut clean: Vec<(usize, usize, f32)> = Vec::with_capacity(vals.len());
    for (i, &v) in vals.iter().enumerate() {
        if ((v as f64) - mean).abs() < threshold {
            clean.push((pts[i].0, pts[i].1, v));
        }
    }
    if clean.len() < MIN_PTS {
        clean = pts.iter().zip(vals.iter()).map(|(&(x, y), &v)| (x, y, v)).collect();
    }

    let norm_x = 2.0f32 / (sw as f32 - 1.0).max(1.0);
    let norm_y = 2.0f32 / (sh as f32 - 1.0).max(1.0);
    let mut design: Vec<Vec<f64>> = Vec::with_capacity(clean.len());
    let mut rhs: Vec<f64> = Vec::with_capacity(clean.len());
    for &(x, y, v) in &clean {
        let px = x as f32 * norm_x - 1.0;
        let py = y as f32 * norm_y - 1.0;
        design.push(vec![1.0, px as f64, py as f64, (px * px) as f64, (py * py) as f64, (px * py) as f64]);
        rhs.push(v as f64);
    }
    let coeffs = least_squares(&design, &rhs)?;

    let full_x = 2.0f32 / (w as f32 - 1.0).max(1.0);
    let full_y = 2.0f32 / (h as f32 - 1.0).max(1.0);
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        let py = y as f32 * full_y - 1.0;
        let py2 = py * py;
        for x in 0..w {
            let px = x as f32 * full_x - 1.0;
            let px2 = px * px;
            let val = coeffs[0]
                + coeffs[1] * px as f64
                + coeffs[2] * py as f64
                + coeffs[3] * px2 as f64
                + coeffs[4] * py2 as f64
                + coeffs[5] * (px * py) as f64;
            row_out[x] = val as f32;
        }
    });
    Ok(out)
}

fn channel(img: &Image, c: usize) -> Vec<f32> {
    img.plane(c).map(<[f32]>::to_vec).unwrap_or_else(|| vec![0.0; img.pixel_count()])
}

/// `computeGradientMap`: the large-scale surface of the target over the sky of the reference.
pub fn compute_gradient_map(target: &Image, reference: Option<&Image>) -> Result<Image> {
    compute_gradient_map_with(target, reference, 4.0)
}

/// [`compute_gradient_map`] with the sigma of the blur that isolates the sky of the reference:
/// the reference calls it with 4.0.
pub fn compute_gradient_map_with(target: &Image, reference: Option<&Image>, sigma: f64) -> Result<Image> {
    let (w, h, tc) = (target.width(), target.height(), target.channels());
    let ref_resized: Option<Image> = match reference {
        Some(r) if r.width() != w || r.height() != h => {
            let mut out = Vec::with_capacity(w * h * r.channels());
            for c in 0..r.channels() {
                out.extend(resize_interleaved(&channel(r, c), r.width(), r.height(), 1, w, h, CvInterp::Cubic, CvDepth::F32));
            }
            Some(Image::from_planar(w, h, r.channels(), out)?)
        }
        Some(r) => Some(r.clone()),
        None => None,
    };

    let mut planes: Vec<Vec<f32>> = Vec::with_capacity(tc);
    for c in 0..tc {
        let tgt = channel(target, c);
        let gradient = match &ref_resized {
            Some(r) => {
                let rc = if r.channels() == 1 { 0 } else { c.min(r.channels() - 1) };
                let ref_chan = channel(r, rc);
                let blurred = gaussian_blur(&ref_chan, w, h, sigma.max(0.1));
                let median = sorted_median(&blurred);
                let dev: Vec<f32> = crate::parx::map_collect(&blurred[..], |v| (v - median).abs());
                let mad = sorted_median(&dev);
                let sigma = mad * 1.4826;
                let thresh = median + sigma;
                // THRESH_BINARY_INV: 255 where the blurred reference is at or below the
                // threshold (sky), 0 elsewhere.
                let sky: Vec<u8> = crate::parx::map_collect(&blurred[..], |&v| if v > thresh { 0 } else { 255 });
                let sky = erode_ellipse(&sky, w, h, 15);
                let mut g = fit_polynomial_background(&tgt, &sky, w, h)?;
                let sky_mean = masked_mean(&g, Some(&sky));
                crate::parx::each_mut(&mut (g)[..], |v| {
                    *v -= sky_mean;
                });
                g
            }
            None => {
                let ones = vec![255u8; w * h];
                let mut g = fit_polynomial_background(&tgt, &ones, w, h)?;
                let mean = masked_mean(&g, None);
                crate::parx::each_mut(&mut (g)[..], |v| {
                    *v -= mean;
                });
                g
            }
        };
        planes.push(gradient);
    }
    let mut data = Vec::with_capacity(w * h * tc);
    for p in planes {
        data.extend(p);
    }
    Image::from_planar(w, h, tc, data)
}

/// `CatalogGradientExtractor::extract`: subtract the gradient, or return it.
/// Returns the number of samples changed.
pub fn extract(target: &mut Image, reference: Option<&Image>, opts: CbeOptions) -> Result<usize> {
    let sigma = f64::from(opts.smoothing.clamp(16, 1024)) / 32.0;
    let grad = compute_gradient_map_with(target, reference, sigma)?;
    if opts.output_gradient_map {
        *target = grad;
        return Ok(0);
    }
    let n = target.data().len().min(grad.data().len());
    crate::parx::each_mut_zip(&mut target.data_mut()[..n], &grad.data()[..n], |t, g| {
        *t -= *g;
    });
    Ok(n)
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
    let planes: Vec<Vec<f32>> = crate::parx::collect_range(rc, |c| channel(reference, c));
    let mut data = vec![0.0f32; w * h * rc];
    crate::parx::simd(|| {
        for y in 0..h {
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
                    data[c * w * h + y * w + x] = v00 * w00 as f32 + v10 * w10 as f32 + v01 * w01 as f32 + v11 * w11 as f32;
                }
            }
        }
    });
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
    let planes: Vec<Vec<f32>> = crate::parx::collect_range(c, |ch| channel(reference, ch));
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

    #[test]
    fn flattens_a_linear_gradient() {
        // A target whose background is a strong horizontal ramp over a flat reference sky.
        let mut target = plane_image(120, 90, 3, |x, _y, _c| 0.02 + 0.4 * x as f32 / 119.0);
        let reference = plane_image(120, 90, 3, |_x, _y, _c| 0.1);
        let before = target.data().to_vec();
        let n = extract(&mut target, Some(&reference), CbeOptions::default()).unwrap_or(0);
        assert_eq!(n, before.len());
        // The sky level is preserved and the ramp is gone.
        let row = 45;
        let left = target.get(0, row, 0).unwrap_or(-1.0);
        let right = target.get(119, row, 0).unwrap_or(-1.0);
        assert!((left - right).abs() < 0.01, "left {left} right {right}");
        assert!((left - 0.22).abs() < 0.05, "level {left}");
    }

    #[test]
    fn gradient_map_is_zero_centred_and_smooth() {
        let target = plane_image(64, 64, 3, |x, y, _c| 0.1 + 0.2 * x as f32 / 63.0 - 0.1 * y as f32 / 63.0);
        let grad = compute_gradient_map(&target, None).unwrap_or_else(|_| Image::filled(1, 1, 1, 0.0).unwrap_or_else(|_| unreachable!()));
        let mean: f32 = grad.data().iter().sum::<f32>() / grad.data().len() as f32;
        assert!(mean.abs() < 1e-3, "mean {mean}");
        let a = grad.get(0, 0, 0).unwrap_or(0.0);
        let b = grad.get(63, 63, 0).unwrap_or(0.0);
        assert!(a * b < 0.0, "corners {a} {b} should have opposite signs");
    }

    #[test]
    fn reference_protection_keeps_bright_objects_out_of_the_fit() {
        // A bright blob in the target is masked out by the same blob in the reference.
        let mut target = plane_image(96, 96, 1, |x, y, _c| {
            let dx = x as f32 - 48.0;
            let dy = y as f32 - 48.0;
            0.05 + 0.6 * (-(dx * dx + dy * dy) / 18.0).exp()
        });
        let reference = target.clone();
        let cropped_center = target.get(48, 48, 0).unwrap_or(0.0);
        let _ = extract(&mut target, Some(&reference), CbeOptions::default());
        // The fit is a plane over the sky and cannot reproduce the blob: after subtraction
        // the centre keeps most of its signal, while the flat corners lose only the offset.
        let center = target.get(48, 48, 0).unwrap_or(0.0);
        assert!(center > 0.5 * cropped_center, "centre {center} of {cropped_center}");
    }

    #[test]
    fn gradient_output_replaces_the_image() {
        let mut target = plane_image(40, 40, 3, |x, _y, _c| 0.1 + 0.01 * x as f32);
        let opts = CbeOptions { output_gradient_map: true, ..CbeOptions::default() };
        let n = extract(&mut target, None, opts).unwrap_or(0);
        assert_eq!(n, 0);
        let mean: f32 = target.data().iter().sum::<f32>() / target.data().len() as f32;
        assert!(mean.abs() < 1e-3);
    }

    #[test]
    fn mismatched_reference_is_resized() {
        let mut target = plane_image(80, 60, 3, |x, _y, _c| 0.1 + 0.3 * x as f32 / 79.0);
        let reference = plane_image(40, 30, 3, |_x, _y, _c| 0.1);
        let _ = extract(&mut target, Some(&reference), CbeOptions::default());
        let left = target.get(0, 30, 0).unwrap_or(-1.0);
        let right = target.get(79, 30, 0).unwrap_or(-1.0);
        assert!((left - right).abs() < 0.01);
    }

    #[test]
    fn ellipse_kernel_matches_the_reference_structuring_element() {
        // Rows of `getStructuringElement(MORPH_ELLIPSE, Size(15, 15))` in OpenCV: the number
        // of set pixels per row, top to bottom.
        let expected = [1usize, 9, 11, 13, 13, 15, 15, 15, 15, 15, 13, 13, 11, 9, 1];
        let kernel = ellipse_kernel(15);
        let rows: Vec<usize> = (0..15).map(|y| (0..15).filter(|&x| kernel[y * 15 + x]).count()).collect();
        assert_eq!(rows, expected);
        // The middle row is the full width and the first row only the centre column.
        assert!(kernel[7 * 15 + 7]);
        assert!(!kernel[0]);
    }

    #[test]
    fn gaussian_size_follows_the_float_reference_size() {
        // `GaussianBlur` with an empty ksize uses cvRound(sigma * 4) * 2 + 1 for 32 bit images.
        assert_eq!(auto_ksize(4.0), 33);
        assert_eq!(auto_ksize(1.0), 9);
    }
}
