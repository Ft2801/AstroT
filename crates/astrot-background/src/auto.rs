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
// -----------------------------------------------------------------------------

use astrot_stats::robust::{mad_f32, quickmedian_f32};

use crate::{Dither, Planes, channel_image, store_channel};

/// `AG_HIGH_K`: the high side of the rejection, in sigmas.
const AG_HIGH_K: f32 = 2.0;
/// `AG_LOW_K`: the low side.
const AG_LOW_K: f32 = 4.0;
/// `AG_N_ITER`: the iterations of the robust fit.
const AG_N_ITER: usize = 20;
/// `AG_PASSES`: the box blurs of one low pass.
const AG_PASSES: i32 = 3;
/// The fills of the inpainting loop (`n_fill`) and its low-pass passes (`passes`).
const AG_N_FILL: usize = 10;
const AG_INPAINT_PASSES: i32 = 2;
/// The growth passes of the structure mask.
const AG_STRUCTURE_PASSES: i32 = 2;

/// `struct autograd_data`: the options of the automatic model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoGrad {
    /// Relative model scale (1 to 10), higher is smoother.
    pub scale: f64,
    /// Extra regularisation of the final model.
    pub smoothness: f64,
    /// Structure protection on or off.
    pub protect: bool,
    /// Brightness above the model that is treated as a structure.
    pub protect_threshold: f64,
    /// How far the protection mask grows.
    pub protect_amount: f64,
    /// Fit a stiff polynomial first and remove it, before the multiscale model.
    pub simplified: bool,
    /// Degree of that polynomial, 1 to 6.
    pub degree: usize,
    /// Internal working scale factor (1, 2, 4 or 8).
    pub downsample: usize,
}

impl Default for AutoGrad {
    /// The defaults of `process_subsky` on `-auto`.
    fn default() -> Self {
        Self {
            scale: 5.0,
            smoothness: 1.0,
            protect: true,
            protect_threshold: 0.05,
            protect_amount: 0.5,
            simplified: false,
            degree: 1,
            downsample: 4,
        }
    }
}

impl AutoGrad {
    /// The name of the model in the log line (`remove_gradient_log_hook`).
    pub fn log_name(&self) -> &'static str {
        if self.simplified { "simplified + multiscale" } else { "multiscale" }
    }
}

/// `background_correction`: what the model is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Correction {
    /// `BACKGROUND_CORRECTION_SUBTRACT`.
    Subtract,
    /// `BACKGROUND_CORRECTION_DIVIDE`.
    Divide,
}

/// `ag_sigma(r, passes)`: the sigma of the Gaussian whose variance is `passes` box blurs of
/// radius `r`, the mapping that keeps the old repeated-box low pass where it was.
fn ag_sigma(r: i32, passes: i32) -> f64 {
    if r < 1 {
        return 0.0;
    }
    (f64::from(passes) * f64::from(r) * f64::from(r + 1) / 3.0).sqrt()
}

/// `ag_box1d_line`: one running-sum box blur of radius `r` along `n` samples of `stride`
/// elements.
///
/// The window is divided by the number of samples that actually fall inside the line, not by its
/// nominal width: replicating the edge value instead biases the mean of a smooth surface towards
/// the interior by about a pixel of slope, and that bias is what the rejection of the model later
/// reads as a structure and cuts away, flattening the background.
fn ag_box1d_line(input: &[f32], output: &mut [f32], n: usize, stride: usize, r: i32) {
    if n == 0 {
        return;
    }
    let last = n as i32 - 1;
    let lo = |x: i32| (x - r).max(0);
    let hi = |x: i32| (x + r).min(last);
    let mut s = 0.0f32;
    for k in lo(0)..=hi(0) {
        s += input[k as usize * stride];
    }
    output[0] = s / (hi(0) - lo(0) + 1) as f32;
    for x in 1..n as i32 {
        let enter = x + r;
        if enter <= last {
            s += input[enter as usize * stride];
        }
        let leave = x - r - 1;
        if leave >= 0 {
            s -= input[leave as usize * stride];
        }
        output[x as usize * stride] = s / (hi(x) - lo(x) + 1) as f32;
    }
}

/// `ag_gauss`: the low pass of a planar buffer, `AG_PASSES` separable box blurs of the radius
/// that variance-matches the requested sigma. Below a quarter of a pixel nothing is done.
fn ag_gauss(input: &[f32], output: &mut [f32], w: usize, h: usize, sigma: f64) {
    let n = w * h;
    let r = (-1.0 + (1.0 + 12.0 * sigma * sigma / f64::from(AG_PASSES)).sqrt()) / 2.0;
    let r = r.round() as i32;
    if sigma < 0.25 || r < 1 {
        output[..n].copy_from_slice(&input[..n]);
        return;
    }
    let mut tmp = vec![0.0f32; n];
    let mut strips = vec![0.0f32; n];
    output[..n].copy_from_slice(&input[..n]);
    for _ in 0..AG_PASSES {
        crate::parx::chunks_mut_enum(&mut tmp[..], w, |y, row| ag_box1d_line(&output[y * w..(y + 1) * w], row, w, 1, r));
        ag_box_columns(&tmp, &mut strips, w, h, r);
        crate::parx::chunks_mut_enum(&mut output[..n], w, |y, row| {
            for (s, out) in row.chunks_mut(AG_STRIP).enumerate() {
                let at = s * AG_STRIP * h + y * out.len();
                out.copy_from_slice(&strips[at..at + out.len()]);
            }
        });
    }
}

/// The columns [`ag_box_columns`] sums side by side.
const AG_STRIP: usize = 64;

/// [`ag_box1d_line`] down every column of `input`, a strip of [`AG_STRIP`] columns at a time: the
/// strips are written one after the other in `strips`, the rows of each one together.
fn ag_box_columns(input: &[f32], strips: &mut [f32], w: usize, h: usize, r: i32) {
    if h == 0 {
        return;
    }
    let last = h as i32 - 1;
    crate::parx::chunks_mut_enum(strips, AG_STRIP * h, |s, strip| {
        let (x0, sw) = (s * AG_STRIP, strip.len() / h);
        let line = |y: i32| &input[y as usize * w + x0..][..sw];
        let mut sum = [0.0f32; AG_STRIP];
        let sum = &mut sum[..sw];
        for y in 0..=r.min(last) {
            sum.iter_mut().zip(line(y)).for_each(|(s, &v)| *s += v);
        }
        for (y, out) in strip.chunks_exact_mut(sw).enumerate() {
            let y = y as i32;
            if y > 0 {
                if y + r <= last {
                    sum.iter_mut().zip(line(y + r)).for_each(|(s, &v)| *s += v);
                }
                if y - r > 0 {
                    sum.iter_mut().zip(line(y - r - 1)).for_each(|(s, &v)| *s -= v);
                }
            }
            let count = ((y + r).min(last) - (y - r).max(0) + 1) as f32;
            out.iter_mut().zip(&*sum).for_each(|(o, &s)| *o = s / count);
        }
    });
}

/// `ag_mad_sigma`: the median of `x` and `1.4826` times its mean absolute deviation, from
/// the engine's `quickmedian_float` and `stats_float_mad` of the reference.
fn ag_mad_sigma(x: &[f32], buf: &mut [f32]) -> (f32, f32) {
    let n = x.len();
    if n == 0 {
        return (0.0, 1e-12);
    }
    buf[..n].copy_from_slice(x);
    let med = quickmedian_f32(&mut buf[..n]) as f32;
    let mad = mad_f32(x, f64::from(med));
    (med, (1.4826 * mad + 1e-12) as f32)
}

/// `ag_inpaint_lowpass`: the low pass of `img` where `mask` keeps a sample, and a harmonic-style
/// fill elsewhere, so a rejected hole of any size is bridged by the surface around it.
#[allow(clippy::too_many_arguments)]
fn ag_inpaint_lowpass(
    img: &[f32],
    mask: &[bool],
    w: usize,
    h: usize,
    radius: i32,
    n_fill: usize,
    passes: i32,
    output: &mut [f32],
    f0: &mut [f32],
    f1: &mut [f32],
) {
    let n = w * h;
    let sigma = ag_sigma(radius, passes);
    let mut nkept = 0usize;
    let mut sum = 0.0f64;
    for (i, m) in mask.iter().enumerate().take(n) {
        if *m {
            nkept += 1;
            sum += f64::from(img[i]);
        }
    }
    if nkept == 0 {
        output[..n].fill(0.0);
        return;
    }
    if nkept == n {
        // no holes: a plain low pass
        ag_gauss(&img[..n], &mut output[..n], w, h, sigma);
        return;
    }
    let known_mean = (sum / nkept as f64) as f32;
    // Normalised convolution: the ratio of the blurred weighted image to the blurred weights is
    // the surface of the known pixels, so a hole of any size is bridged by its neighbours. A
    // fixed count of passes at the small working sigma only reaches a couple of pixels, and a
    // hole wider than that would sit at `known_mean` and drag the whole model towards the mean
    // of the frame. The scale is doubled until the kernel reaches a sample from every pixel.
    let mut wsum = vec![0.0f32; n];
    let mut wtmp = vec![0.0f32; n];
    crate::parx::each_mut_enum2(&mut f0[..n], &mut f1[..n], |i, f0_at, f1_at| {
        (*f0_at) = if mask[i] { img[i] } else { 0.0 };
        (*f1_at) = if mask[i] { 1.0 } else { 0.0 };
    });
    let mut scale = sigma.max(1.0);
    let limit = w.max(h) as f64;
    loop {
        ag_gauss(&f0[..n], &mut wsum[..n], w, h, scale);
        ag_gauss(&f1[..n], &mut wtmp[..n], w, h, scale);
        let covered = wtmp[..n].iter().all(|v| *v > 1e-6);
        if covered || scale >= limit {
            break;
        }
        scale *= 2.0;
    }
    crate::parx::each_mut_enum(&mut f0[..n], |i, f0_at| {
        (*f0_at) = if mask[i] {
            img[i]
        } else if wtmp[i] > 1e-6 {
            wsum[i] / wtmp[i]
        } else {
            known_mean
        };
    });
    for _ in 0..n_fill {
        ag_gauss(&f0[..n], &mut f1[..n], w, h, sigma);
        crate::parx::each_mut_enum(&mut f0[..n], |i, f0_at| {
            (*f0_at) = if mask[i] { img[i] } else { f1[i] };
        });
    }
    ag_gauss(&f0[..n], &mut output[..n], w, h, sigma);
}

/// `ag_structure_mask`: `true` where an extended structure must stay out of the fit, the
/// brightness above the threshold grown by a low pass.
#[allow(clippy::too_many_arguments)]
fn ag_structure_mask(
    residual: &[f32],
    w: usize,
    h: usize,
    model_radius: i32,
    protect_threshold: f32,
    protect_amount: f32,
    structure_mask: &mut [bool],
    det: &mut [f32],
    grown: &mut [f32],
) {
    let n = w * h;
    crate::parx::each_mut_enum(&mut det[..n], |i, det_at| {
        (*det_at) = if residual[i] > protect_threshold { 1.0 } else { 0.0 };
    });
    if !det[..n].iter().any(|v| *v > 0.0) {
        structure_mask[..n].fill(false);
        return;
    }
    let grow_r = (f64::from(model_radius) * (0.5 + f64::from(protect_amount))).round() as i32;
    let grow_r = grow_r.max(1);
    ag_gauss(&det[..n], &mut grown[..n], w, h, ag_sigma(grow_r, AG_STRUCTURE_PASSES));
    let cutoff = (1.0 - protect_amount) * 0.5 + 1e-3;
    crate::parx::each_mut_enum(&mut structure_mask[..n], |i, structure_mask_at| {
        (*structure_mask_at) = grown[i] > cutoff;
    });
}

/// `ag_poly_nterms`: the number of terms `x^i y^j` with `i + j <= degree`.
fn ag_poly_nterms(degree: usize) -> usize {
    (degree + 1) * (degree + 2) / 2
}

/// Cholesky solve of a symmetric positive definite system, the one `gsl_linalg_cholesky_decomp1`
/// and `cholesky_solve` run on the normal equations. `false` when the matrix is not definite.
fn cholesky_solve(a: &mut [f64], t: usize, b: &[f64], x: &mut [f64]) -> bool {
    for i in 0..t {
        for j in 0..=i {
            let mut sum = a[i * t + j];
            for k in 0..j {
                sum -= a[i * t + k] * a[j * t + k];
            }
            if i == j {
                if sum <= 0.0 {
                    return false;
                }
                a[i * t + j] = sum.sqrt();
            } else {
                a[i * t + j] = sum / a[j * t + j];
            }
        }
    }
    // L y = b
    let mut y = vec![0.0f64; t];
    for i in 0..t {
        let mut sum = b[i];
        for k in 0..i {
            sum -= a[i * t + k] * y[k];
        }
        y[i] = sum / a[i * t + i];
    }
    // L^T x = y
    for i in (0..t).rev() {
        let mut sum = y[i];
        for k in (i + 1)..t {
            sum -= a[k * t + i] * x[k];
        }
        x[i] = sum / a[i * t + i];
    }
    true
}

/// `ag_poly_fit`: least squares over the masked pixels of the polynomial basis of `degree`, then
/// the model over every pixel. `xn` and `yn` are the normalized `[-1, 1]` coordinate axes.
#[allow(clippy::too_many_arguments)]
fn ag_poly_fit(ch: &[f32], mask: &[bool], w: usize, h: usize, degree: usize, xn: &[f64], yn: &[f64], model: &mut [f32]) -> bool {
    let t = ag_poly_nterms(degree);
    let mut ei = Vec::with_capacity(t);
    let mut ej = Vec::with_capacity(t);
    for i in 0..=degree {
        for j in 0..=degree - i {
            ei.push(i);
            ej.push(j);
        }
    }
    // the powers of the two axes: every term of a pixel is the product of one of each
    let powers = |axis: &[f64]| -> Vec<Vec<f64>> { (0..=degree).map(|e| axis.iter().map(|v| v.powf(e as f64)).collect()).collect() };
    let (xp, yp) = (powers(xn), powers(yn));
    // Each row of the normal equations is a sum of its own over the kept pixels, in their order;
    // the matrix is symmetric, so a row starts at its diagonal.
    let rows = crate::parx::task_range(t, |a| {
        crate::parx::simd(|| {
            let mut row = vec![0.0f64; t - a];
            let mut rhs = 0.0f64;
            let xa = &xp[ei[a]];
            let xs: Vec<&[f64]> = ei[a..].iter().map(|&e| &xp[e][..]).collect();
            for y in 0..h {
                let ya = yp[ej[a]][y];
                let ys: Vec<f64> = ej[a..].iter().map(|&e| yp[e][y]).collect();
                for x in 0..w {
                    let idx = y * w + x;
                    if !mask[idx] {
                        continue;
                    }
                    let ta = xa[x] * ya;
                    for ((sum, xc), yc) in row.iter_mut().zip(&xs).zip(&ys) {
                        *sum += ta * (xc[x] * yc);
                    }
                    rhs += ta * f64::from(ch[idx]);
                }
            }
            (row, rhs)
        })
    });
    let mut ata = vec![0.0f64; t * t];
    let mut atb = vec![0.0f64; t];
    for (a, (row, rhs)) in rows.into_iter().enumerate() {
        for (c, v) in (a..).zip(row) {
            ata[a * t + c] = v;
            ata[c * t + a] = v;
        }
        atb[a] = rhs;
    }
    // A tiny ridge term keeps the normal equations well conditioned.
    for a in 0..t {
        ata[a * t + a] += 1e-9;
    }
    let mut coef = vec![0.0f64; t];
    if !cholesky_solve(&mut ata, t, &atb, &mut coef) {
        return false;
    }
    crate::parx::chunks_mut_enum(&mut (model)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut v = 0.0f64;
            for k in 0..t {
                v += coef[k] * xp[ei[k]][x] * yp[ej[k]][y];
            }
            row_out[x] = v as f32;
        }
    });
    true
}

/// `AG_FIT`: the model of one iteration, the polynomial of the simplified first stage or the
/// inpainted low pass of the multiscale surface.
#[allow(clippy::too_many_arguments)]
fn ag_fit(
    ch: &[f32],
    mask: &[bool],
    w: usize,
    h: usize,
    radius: i32,
    p: &AutoGrad,
    use_poly: bool,
    xn: &[f64],
    yn: &[f64],
    model: &mut [f32],
    s0: &mut [f32],
    s1: &mut [f32],
) -> bool {
    if use_poly {
        ag_poly_fit(ch, mask, w, h, p.degree, xn, yn, model)
    } else {
        ag_inpaint_lowpass(ch, mask, w, h, radius, AG_N_FILL, AG_INPAINT_PASSES, model, s0, s1);
        true
    }
}

/// `ag_estimate_background`: the robust background model of one channel, either the multiscale
/// surface (`use_poly` false) or the polynomial of the first stage of the simplified model.
/// The samples that `sky` leaves out are empty: they never enter the fit nor its statistics.
#[allow(clippy::too_many_arguments)]
fn ag_estimate_background(
    ch: &[f32],
    sky: Option<&[bool]>,
    w: usize,
    h: usize,
    radius: i32,
    p: &AutoGrad,
    use_poly: bool,
    model: &mut [f32],
) -> bool {
    let n = w * h;
    let radius = radius.max(1);
    let is_sky = |i: usize| sky.is_none_or(|sky| sky[i]);
    let mut new_keep: Vec<bool> = crate::parx::collect_range(n, is_sky);
    let mut smask = vec![false; n];
    let mut residual = vec![0.0f32; n];
    let mut reference = vec![0.0f32; n];
    let mut sortbuf = vec![0.0f32; n];
    let mut s0 = vec![0.0f32; n];
    let mut s1 = vec![0.0f32; n];
    let mut s2 = vec![0.0f32; n];
    let (xn, yn) = if use_poly {
        (
            crate::parx::collect_range(w, |x| x as f64 / if w > 1 { (w - 1) as f64 } else { 1.0 } * 2.0 - 1.0),
            crate::parx::collect_range(h, |y| y as f64 / if h > 1 { (h - 1) as f64 } else { 1.0 } * 2.0 - 1.0),
        )
    } else {
        (Vec::new(), Vec::new())
    };

    if !ag_fit(ch, &new_keep, w, h, radius, p, use_poly, &xn, &yn, model, &mut s0, &mut s1) {
        return false;
    }
    let mut prev = n;
    let mut min_keep = (0.02 * n as f64) as usize;
    if min_keep < 16 {
        min_keep = 16;
    }
    let hp_radius = radius.max(2);
    for it in 0..AG_N_ITER {
        crate::parx::each_mut_enum(&mut residual[..n], |i, residual_at| {
            (*residual_at) = if is_sky(i) { ch[i] - model[i] } else { 0.0 };
        });
        // The rejection reads the high pass of the residual at the scale of the model, not the
        // residual itself: what it has to remove is a structure, a compact deviation, while the
        // smooth error of the surface (its edge bias, the part of the gradient not yet followed)
        // is exactly what the fit absorbs. Clipping the plain residual gave the smooth error to
        // the mask, which then inpainted it from the interior and flattened the background.
        ag_gauss(&residual[..n], &mut reference[..n], w, h, ag_sigma(hp_radius, AG_PASSES));
        crate::parx::each_mut_enum(&mut reference[..n], |i, reference_at| {
            (*reference_at) = residual[i] - (*reference_at);
        });
        // The clip is measured on every pixel, not on the ones that survived the previous round:
        // a statistic that only reads the surviving set depends on its own mask, so the window
        // shrinks with it and the surface collapses towards a constant.
        let (med, sigma) = match sky {
            None => ag_mad_sigma(&reference[..n], &mut sortbuf),
            Some(sky) => ag_mad_sigma(&crate::parx::gather(&reference[..n], |i, v| sky[i].then_some(*v)), &mut sortbuf),
        };
        let hi = med + AG_HIGH_K * sigma;
        let lo = med - AG_LOW_K * sigma;
        crate::parx::each_mut_enum(&mut new_keep[..n], |i, new_keep_at| {
            (*new_keep_at) = reference[i] <= hi && reference[i] >= lo && is_sky(i);
        });
        if p.protect {
            crate::parx::each_mut_enum(&mut s2[..n], |i, s2_at| {
                (*s2_at) = reference[i] - med;
            });
            ag_structure_mask(&s2[..n], w, h, radius, p.protect_threshold as f32, p.protect_amount as f32, &mut smask, &mut s0, &mut s1);
            crate::parx::each_mut_enum(&mut new_keep[..n], |i, new_keep_at| {
                if smask[i] {
                    (*new_keep_at) = false;
                }
            });
        }
        let mut kept = new_keep.iter().filter(|k| **k).count();
        if kept < min_keep {
            // never empty the fit set
            sortbuf[..n].copy_from_slice(&reference[..n]);
            crate::parx::sort_stable(&mut sortbuf[..n], |a, b| crate::parx::cmp_nan_last(a, b));
            let rank = if min_keep >= n { n - 1 } else { min_keep };
            let thr = sortbuf[rank];
            kept = 0;
            for i in 0..n {
                new_keep[i] = reference[i] <= thr && is_sky(i);
                if new_keep[i] {
                    kept += 1;
                }
            }
        }
        if !ag_fit(ch, &new_keep, w, h, radius, p, use_poly, &xn, &yn, model, &mut s0, &mut s1) {
            return false;
        }
        let change = kept.abs_diff(prev) as f64 / n as f64;
        prev = kept;
        if it > 0 && change < 1e-4 {
            break;
        }
    }
    // A Gaussian of a low-degree polynomial is that same polynomial, so the extra smoothing only
    // ever applies to the multiscale surface.
    if !use_poly && p.smoothness > 0.0 {
        let mut sr = (f64::from(radius) * p.smoothness).round() as i32;
        if sr < 1 {
            sr = 1;
        }
        ag_gauss(&model[..n], &mut s0[..n], w, h, ag_sigma(sr, AG_PASSES));
        model[..n].copy_from_slice(&s0[..n]);
    }
    true
}

/// `ag_downsample`: the block mean of an integer factor `f`, into a buffer of `(w / f) * (h / f)`
/// samples.
fn ag_downsample(img: &[f64], w: usize, h: usize, f: usize) -> (Vec<f32>, usize, usize) {
    let ow = w / f;
    let oh = h / f;
    let mut out = vec![0.0f32; ow * oh];
    crate::parx::chunks_mut_enum(&mut (out)[..], ow, |y, row_out| {
        if y >= oh {
            return;
        }
        for x in 0..ow {
            let mut s = 0.0f64;
            for by in 0..f {
                for bx in 0..f {
                    s += img[(y * f + by) * w + (x * f + bx)];
                }
            }
            row_out[x] = (s / (f * f) as f64) as f32;
        }
    });
    (out, ow, oh)
}

/// `ag_resize_bilinear`: the bilinear upscale of the small model to the frame, the pixel centres
/// mapped end to end as `(n - 1)` does.
fn ag_resize_bilinear(img: &[f32], sw: usize, sh: usize, ow: usize, oh: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; ow * oh];
    if sw == ow && sh == oh {
        out.copy_from_slice(img);
        return out;
    }
    crate::parx::chunks_mut_enum(&mut (out)[..], ow, |y, row_out| {
        if y >= oh {
            return;
        }
        let fy = if oh > 1 { y as f64 * (sh - 1) as f64 / (oh - 1) as f64 } else { 0.0 };
        let y0 = fy as usize;
        let y1 = if y0 + 1 < sh { y0 + 1 } else { sh - 1 };
        let wy = fy - y0 as f64;
        for x in 0..ow {
            let fx = if ow > 1 { x as f64 * (sw - 1) as f64 / (ow - 1) as f64 } else { 0.0 };
            let x0 = fx as usize;
            let x1 = if x0 + 1 < sw { x0 + 1 } else { sw - 1 };
            let wx = fx - x0 as f64;
            let (ia, ib) = (f64::from(img[y0 * sw + x0]), f64::from(img[y0 * sw + x1]));
            let (ic, id) = (f64::from(img[y1 * sw + x0]), f64::from(img[y1 * sw + x1]));
            let top = ia * (1.0 - wx) + ib * wx;
            let bottom = ic * (1.0 - wx) + id * wx;
            row_out[x] = (top * (1.0 - wy) + bottom * wy) as f32;
        }
    });
    out
}

/// `auto_gradient_channel`: one channel corrected in place, the input being both source and
/// result.
/// The pixels of `empty` hold no sky: they stay as they are and out of the model.
pub fn auto_gradient_channel(
    image: &mut [f64],
    empty: Option<&[bool]>,
    w: usize,
    h: usize,
    p: &AutoGrad,
    mode: Correction,
) -> Result<(), &'static str> {
    if w < 2 || h < 2 || image.len() < w * h {
        return Err("the frame is too small for the automatic model");
    }
    let mut f = p.downsample;
    if f < 1 || f > w || f > h {
        f = 1;
    }
    let (mut small, sw, sh) = ag_downsample(image, w, h, f);
    if sw < 2 || sh < 2 {
        return Err("the downsampled frame is too small for the automatic model");
    }
    let mind = sw.min(sh);
    let mut radius = (p.scale / 100.0 * mind as f64).round() as i32;
    if radius < 1 {
        radius = 1;
    }

    // a block with an empty pixel is no measure of the sky
    let sky: Option<Vec<bool>> = empty.map(|empty| {
        crate::parx::collect_range(sw * sh, |i| {
            let (x, y) = (i % sw * f, i / sw * f);
            (y..y + f).all(|y| empty[y * w + x..y * w + x + f].iter().all(|e| !e))
        })
    });
    let sky = sky.as_deref();
    let mut model_small = vec![0.0f32; sw * sh];
    let ok = if p.simplified {
        // Two stages: the stiff polynomial takes out the bulk of the gradient first, so the
        // sigma the rejection clips on and the threshold of the structure mask are measured on a
        // flattened image instead of on the gradient itself.
        let mut poly = vec![0.0f32; sw * sh];
        let first = ag_estimate_background(&small, sky, sw, sh, radius, p, true, &mut poly);
        if !first {
            return Err("the polynomial of the simplified model could not be fitted");
        }
        crate::parx::each_mut_enum(&mut small[..sw * sh], |i, small_at| {
            (*small_at) -= poly[i];
        });
        let second = ag_estimate_background(&small, sky, sw, sh, radius, p, false, &mut model_small);
        if !second {
            return Err("the multiscale model could not be fitted");
        }
        crate::parx::each_mut_enum(&mut model_small[..sw * sh], |i, model_small_at| {
            (*model_small_at) += poly[i];
        });
        true
    } else {
        ag_estimate_background(&small, sky, sw, sh, radius, p, false, &mut model_small)
    };
    if !ok {
        return Err("the multiscale model could not be fitted");
    }

    let bg = ag_resize_bilinear(&model_small, sw, sh, w, h);
    let Some(empty) = empty else {
        correct(&mut image[..w * h], &bg, mode);
        return Ok(());
    };
    let lit = crate::parx::gather(empty, |i, e| (!e).then_some(i));
    let mut sky: Vec<f64> = crate::parx::map_collect(&lit, |i| image[*i]);
    correct(&mut sky, &crate::parx::map_collect(&lit, |i| bg[*i]), mode);
    lit.iter().zip(sky).for_each(|(i, v)| image[*i] = v);
    Ok(())
}

/// The correction that applies the model to the frame: subtract the model and add the median of
/// the model back, or divide by it (clamped at `1e-6`) and scale to that median.
pub fn correct(image: &mut [f64], bg: &[f32], mode: Correction) {
    let n = image.len().min(bg.len());
    let level = quickmedian_f32(&mut crate::parx::copied(&bg[..n]));
    match mode {
        Correction::Divide => {
            crate::parx::each_mut_enum(&mut image[..n], |i, image_at| {
                let b = if bg[i] > 1e-6 { f64::from(bg[i]) } else { f64::from(1e-6f32) };
                (*image_at) = (*image_at) / b * level;
            });
        }
        Correction::Subtract => {
            crate::parx::each_mut_enum(&mut image[..n], |i, image_at| {
                (*image_at) = (*image_at) - f64::from(bg[i]) + level;
            });
        }
    }
}

/// `auto_gradient_image_hook`: the automatic model on every channel of the image. CFA images are
/// treated as a plain mono frame, as the reference does, and the per-channel lines of the log are
/// the ones of `remove_gradient_image_hook`.
pub fn apply(
    p: &mut Planes,
    w: usize,
    h: usize,
    auto: &AutoGrad,
    mode: Correction,
    mut dither: Option<&mut Dither>,
    messages: &mut Vec<String>,
) -> Result<(), String> {
    let nch = p.channels();
    // the model works on the rows from the other end
    let at = |i: usize| (h - 1 - i / w) * w + i % w;
    let empty = astrot_core::empty_border(w, h, |i| match &*p {
        Planes::Words(d) => d.iter().all(|c| c[at(i)] == 0),
        Planes::Floats(d) => d.iter().all(|c| c[at(i)] == 0.0),
    });
    // the dithering draws its numbers channel after channel; the models are independent
    let mut images: Vec<_> = (0..nch).map(|c| (channel_image(p, w, h, c, dither.as_deref_mut()), Ok(()))).collect();
    crate::parx::each_task(&mut images, |(img, done)| *done = auto_gradient_channel(img, empty.as_deref(), w, h, auto, mode));
    for (c, (img, done)) in images.into_iter().enumerate() {
        done.map_err(|e| e.to_string())?;
        messages.push(format!("Automatic gradient removed from {} channel.", crate::channel_name(c, nch)));
        store_channel(&img, p, w, h, c);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)] // the assertions read the fixtures field by field
mod tests {
    use super::*;

    /// `ag_sigma` is the variance-matching radius, and the chain of box blurs is normalized.
    #[test]
    fn the_sigma_of_the_low_pass_is_the_one_it_inverts() {
        assert_eq!(ag_sigma(0, AG_PASSES), 0.0);
        let s = ag_sigma(10, 3);
        assert!((s - (3.0 * 10.0 * 11.0 / 3.0f64).sqrt()).abs() < 1e-12);
        let (w, h) = (32, 24);
        let src = vec![0.25f32; w * h];
        let mut out = vec![0.0f32; w * h];
        ag_gauss(&src, &mut out, w, h, s);
        assert!(out.iter().all(|v| (*v - 0.25).abs() < 1e-6));
    }

    /// One running-sum line keeps the mean and divides the window by the samples it really
    /// holds, so the ends carry no bias of their own.
    #[test]
    fn the_box_line_is_a_running_sum() {
        let n = 10;
        let src: Vec<f32> = (1..=n).map(|v| v as f32).collect();
        let mut out = vec![0.0f32; n];
        ag_box1d_line(&src, &mut out, n, 1, 2);
        // first sample: the window only holds three samples, and the mean is over those
        assert!((out[0] - 2.0).abs() < 1e-6, "{}", out[0]);
        // interior: a box of five consecutive samples
        assert!((out[5] - (4.0 + 5.0 + 6.0 + 7.0 + 8.0) / 5.0).abs() < 1e-6, "{}", out[5]);
        // last sample: the same three samples on the right
        assert!((out[9] - 9.0).abs() < 1e-6, "{}", out[9]);
        let mean: f32 = out.iter().sum::<f32>() / n as f32;
        assert!(mean > 4.0 && mean < 7.0, "no drift: {mean}");
    }

    /// A ramp survives the low pass at its ends: a window that runs off the line is averaged over
    /// the samples it holds, which for a straight line is the value at its centre.
    #[test]
    fn the_columns_side_by_side_match_the_columns_one_by_one() {
        for (w, h, r) in [(150, 40, 3), (64, 9, 20), (5, 1, 2), (130, 33, 16)] {
            let v: Vec<f32> = (0..(w * h) as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 8) as f32 / 1e7).collect();
            let mut strips = vec![0.0f32; w * h];
            ag_box_columns(&v, &mut strips, w, h, r);
            for x in 0..w {
                let mut line = vec![0.0f32; w * h - x];
                ag_box1d_line(&v[x..], &mut line, h, w, r);
                let (strip, sw) = (x / AG_STRIP, AG_STRIP.min(w - x / AG_STRIP * AG_STRIP));
                for y in 0..h {
                    let got = strips[strip * AG_STRIP * h + y * sw + x % AG_STRIP];
                    assert_eq!(got.to_bits(), line[y * w].to_bits(), "{w}x{h} radius {r} at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn the_low_pass_has_no_edge_bias_on_a_ramp() {
        let (w, h) = (64, 64);
        let mut src = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                src[y * w + x] = 0.1 + 0.004 * x as f32 + 0.006 * y as f32;
            }
        }
        let mut out = vec![0.0f32; w * h];
        ag_gauss(&src, &mut out, w, h, ag_sigma(1, 3));
        // One pass of radius one lifts the first sample of a straight line by `r / 2` pixels of
        // its slope; the chain of passes stays within the square of that and never near the
        // inward drift of the replicated edge, which was three pixels and flattened the model.
        for i in [0, w - 1, (h - 1) * w, w * h - 1] {
            let slope = 0.004 + 0.006;
            assert!((out[i] - src[i]).abs() < 2.0 * slope, "{} vs {}", out[i], src[i]);
        }
    }

    /// The low pass of a single bright pixel spreads it but keeps the total.
    #[test]
    fn the_low_pass_spreads_a_point() {
        let (w, h) = (41, 41);
        let mut src = vec![0.0f32; w * h];
        src[20 * w + 20] = 1.0;
        let mut out = vec![0.0f32; w * h];
        ag_gauss(&src, &mut out, w, h, ag_sigma(5, 3));
        let peak = out.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak < 1.0 && peak > 0.0);
        let sum: f32 = out.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "{sum}");
        assert!(out[20 * w + 20] == peak, "the peak stays at the center");
    }

    /// The low pass of a plane stays that plane away from the borders: the fit can represent a
    /// smooth gradient, which is the whole point of the model.
    #[test]
    fn the_low_pass_keeps_a_plane() {
        let (w, h) = (129, 97);
        let mut src = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                src[y * w + x] = 0.2 + 0.001 * x as f32 + 0.002 * y as f32;
            }
        }
        let mut out = vec![0.0f32; w * h];
        ag_gauss(&src, &mut out, w, h, ag_sigma(5, 2));
        let (x, y) = (60, 50);
        assert!((out[y * w + x] - src[y * w + x]).abs() < 1e-5, "{} vs {}", out[y * w + x], src[y * w + x]);
    }

    /// The median and the robust sigma of the residual are the engine's statistics.
    #[test]
    fn the_robust_sigma_is_a_mad() {
        let x = vec![0.0f32; 1000];
        let mut buf = vec![0.0f32; 1000];
        let (med, sigma) = ag_mad_sigma(&x, &mut buf);
        assert_eq!(med, 0.0);
        assert!(sigma < 1e-6, "{sigma}");
        let y: Vec<f32> = (0..1000).map(|i| if i % 2 == 0 { 1.0 } else { -1.0 }).collect();
        let (med, sigma) = ag_mad_sigma(&y, &mut buf);
        assert!(med.abs() < 1e-6);
        assert!((sigma - 1.4826).abs() < 1e-3, "{sigma}");
        assert_eq!(ag_mad_sigma(&[], &mut buf), (0.0, 1e-12));
    }

    /// The polynomial of the simplified model is recovered exactly on a synthetic gradient; an
    /// empty sample set is solved to the zero model by the ridge term, as in the reference.
    #[test]
    fn the_polynomial_stage_removes_a_plane() {
        let (w, h) = (64, 48);
        let mut ch = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                ch[y * w + x] = 0.1 + 0.002 * x as f32 + 0.003 * y as f32;
            }
        }
        let xn: Vec<f64> = (0..w).map(|x| x as f64 / (w - 1) as f64 * 2.0 - 1.0).collect();
        let yn: Vec<f64> = (0..h).map(|y| y as f64 / (h - 1) as f64 * 2.0 - 1.0).collect();
        let mask = vec![true; w * h];
        let mut model = vec![0.0f32; w * h];
        assert!(ag_poly_fit(&ch, &mask, w, h, 1, &xn, &yn, &mut model));
        for i in 0..w * h {
            assert!((model[i] - ch[i]).abs() < 1e-4, "{i}: {} vs {}", model[i], ch[i]);
        }
        // degree 3 reproduces a higher order surface as well
        let mut quad = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let (xi, yi) = (x as i32, y as i32);
                quad[y * w + x] = 0.1 + 0.00002 * (xi * xi - yi * yi) as f32;
            }
        }
        assert!(ag_poly_fit(&quad, &mask, w, h, 3, &xn, &yn, &mut model));
        for i in 0..w * h {
            assert!((model[i] - quad[i]).abs() < 1e-4, "{i}: {} vs {}", model[i], quad[i]);
        }
        let none = vec![false; w * h];
        assert!(ag_poly_fit(&ch, &none, w, h, 1, &xn, &yn, &mut model));
        assert!(model.iter().all(|v| *v == 0.0), "the ridge term leaves the zero model");
    }

    /// A structure brighter than the threshold is masked together with its surroundings, and a
    /// frame without structures is not masked at all.
    #[test]
    fn the_structure_mask_follows_the_threshold() {
        let (w, h) = (32, 32);
        let mut residual = vec![0.0f32; w * h];
        let mut det = vec![0.0f32; w * h];
        let mut grown = vec![0.0f32; w * h];
        let mut mask = vec![false; w * h];
        ag_structure_mask(&residual, w, h, 4, 0.05, 0.5, &mut mask, &mut det, &mut grown);
        assert!(mask.iter().all(|m| !*m), "nothing above the threshold");
        assert_eq!(det.iter().sum::<f32>(), 0.0);
        for y in 12..20 {
            for x in 12..20 {
                residual[y * w + x] = 1.0;
            }
        }
        ag_structure_mask(&residual, w, h, 4, 0.05, 0.5, &mut mask, &mut det, &mut grown);
        assert_eq!(det.iter().sum::<f32>(), 64.0, "the detected set is the structure itself");
        let inside = mask.iter().filter(|m| **m).count();
        assert!(inside > 64, "the mask grows around the structure: {inside}");
        assert!(mask[16 * w + 16], "the structure itself is masked");
        assert!(mask[16 * w + 11], "and so is the neighborhood");
        // a structure below the threshold is not detected
        let small = vec![0.01f32; w * h];
        ag_structure_mask(&small, w, h, 4, 0.05, 0.5, &mut mask, &mut det, &mut grown);
        assert!(mask.iter().all(|m| !*m));
    }

    /// The inpaint bridges holes and leaves the known pixels of the low pass in place.
    #[test]
    fn the_inpaint_fills_the_holes() {
        let (w, h) = (33, 33);
        let src = vec![0.4f32; w * h];
        let mut mask = vec![true; w * h];
        for y in 10..23 {
            for x in 10..23 {
                mask[y * w + x] = false;
            }
        }
        let mut out = vec![0.0f32; w * h];
        let mut f0 = vec![0.0f32; w * h];
        let mut f1 = vec![0.0f32; w * h];
        ag_inpaint_lowpass(&src, &mask, w, h, 4, AG_N_FILL, AG_INPAINT_PASSES, &mut out, &mut f0, &mut f1);
        assert!(out.iter().all(|v| (*v - 0.4).abs() < 1e-5), "a flat frame with a hole stays flat");
        // every pixel rejected: the reference returns zeros instead of failing
        let none = vec![false; w * h];
        ag_inpaint_lowpass(&src, &none, w, h, 4, AG_N_FILL, AG_INPAINT_PASSES, &mut out, &mut f0, &mut f1);
        assert!(out.iter().all(|v| *v == 0.0));
    }

    /// The downsampling is a block mean and the upscale is its inverse on a plane.
    #[test]
    fn the_downsample_and_the_upscale_agree_on_a_plane() {
        let (w, h) = (40, 32);
        let img: Vec<f64> = (0..w * h).map(|i| 0.1 + 0.001 * (i % w) as f64).collect();
        let (small, sw, sh) = ag_downsample(&img, w, h, 4);
        assert_eq!((sw, sh), (10, 8));
        // block (x 5, y 4) averages the columns 20..23, rows 16..19 of a horizontal ramp
        let mid = small[4 * sw + 5];
        let want = 0.1 + 0.001 * 21.5;
        assert!((f64::from(mid) - want).abs() < 1e-6, "{mid} vs {want}");
        let back = ag_resize_bilinear(&small, sw, sh, w, h);
        let (x, y) = (w / 2, h / 2);
        assert!((back[y * w + x] as f64 - img[y * w + x]).abs() < 0.01);
        // the mapping is end to end: the first and last samples land on the first and last pixels
        assert!((f64::from(back[0]) - f64::from(small[0])).abs() < 1e-6);
        assert!((f64::from(back[w * h - 1]) - f64::from(small[sw * sh - 1])).abs() < 1e-6);
    }

    /// The correction adds the median of the model back (subtract) or scales to it (divide).
    #[test]
    fn the_correction_keeps_the_level() {
        let mut img = vec![1.0f64, 2.0, 3.0, 4.0];
        let bg = vec![0.0f32, 1.0, 2.0, 3.0];
        correct(&mut img, &bg, Correction::Subtract);
        // level = median of the model = (1 + 2) / 2 = 1.5
        assert_eq!(img, vec![2.5, 2.5, 2.5, 2.5]);
        let mut img = vec![1.0f64, 2.0, 3.0, 4.0];
        correct(&mut img, &bg, Correction::Divide);
        // the zero background is clamped to 1e-6 like the reference
        assert!((img[0] - 1e6 * 1.5).abs() < 1.0, "{}", img[0]);
        assert!((img[3] - 4.0 / 3.0 * 1.5).abs() < 1e-6, "{}", img[3]);
    }

    /// End to end on the loaded-frame entry point: every channel is processed and logged, the
    /// frame keeps its level and its size, and the automatic model of a frame that is too small
    /// is refused instead of fitted.
    #[test]
    fn the_image_hook_processes_every_channel() {
        let (w, h) = (48, 40);
        let mut rgb = Vec::new();
        for c in 0..3 {
            let mut plane = vec![0.0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    plane[y * w + x] = 0.3 + 0.05 * c as f32 + 0.0005 * (x + y) as f32;
                }
            }
            rgb.push(plane);
        }
        let mut planes = Planes::Floats(rgb);
        let mut messages = Vec::new();
        apply(&mut planes, w, h, &AutoGrad::default(), Correction::Subtract, None, &mut messages).expect("the model");
        assert_eq!(
            messages,
            vec![
                "Automatic gradient removed from red channel.",
                "Automatic gradient removed from green channel.",
                "Automatic gradient removed from blue channel.",
            ]
        );
        let Planes::Floats(v) = &planes else { panic!("the sample kind is preserved") };
        assert_eq!(v.len(), 3);
        for (c, plane) in v.iter().enumerate() {
            assert_eq!(plane.len(), w * h);
            assert!(plane.iter().all(|value| value.is_finite()), "channel {c}");
        }
        let tiny = vec![0.5f32; 1];
        let mut bad = Planes::Floats(vec![tiny]);
        assert!(apply(&mut bad, 1, 1, &AutoGrad::default(), Correction::Subtract, None, &mut Vec::new()).is_err());
    }

    /// The name of the model in the log line.
    #[test]
    fn the_model_name_matches_the_reference() {
        assert_eq!(AutoGrad::default().log_name(), "multiscale");
        assert_eq!(AutoGrad { simplified: true, ..AutoGrad::default() }.log_name(), "simplified + multiscale");
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod gradient_tests {
    use super::*;

    fn stats(v: &[f64]) -> (f64, f64) {
        let m = v.iter().sum::<f64>() / v.len() as f64;
        let s = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
        (m, s)
    }

    /// Deterministic Gaussian-like noise, so the check does not pull a generator into the crate.
    fn noise(seed: u64, n: usize) -> Vec<f64> {
        let mut st = seed;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let mut acc = 0.0;
            for _ in 0..12 {
                st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                acc += (st >> 11) as f64 / (1u64 << 53) as f64;
            }
            out.push(acc - 6.0);
        }
        out
    }

    /// The model of a graded frame follows the gradient and the correction takes it away, at every
    /// level of noise: that is the whole job of the automatic model, and it is what the model
    /// stopped doing once the rejection had cut the surface down to a constant.
    #[test]
    fn the_automatic_model_removes_a_gradient() {
        for sigma in [0.0, 0.005, 0.02] {
            let (w, h) = (192usize, 192usize);
            let nz = noise(7, w * h);
            let img: Vec<f64> =
                (0..w * h).map(|i| 0.2 + 0.3 * (i % w) as f64 / w as f64 + 0.2 * (i / w) as f64 / h as f64 + sigma * nz[i]).collect();
            let before = stats(&img);
            let mut work = img.clone();
            auto_gradient_channel(&mut work, None, w, h, &AutoGrad::default(), Correction::Subtract).expect("a model");
            let after = stats(&work);
            assert!(after.1 < before.1 * 0.25, "noise {sigma}: the gradient is still there, std {:.4} -> {:.4}", before.1, after.1);
            assert!((after.0 - before.0).abs() < 0.05, "noise {sigma}: the level moved from {:.4} to {:.4}", before.0, after.0);
        }
    }

    /// The low pass keeps the mean of a ramp: the window of the border is divided by the samples
    /// it holds, so the surface carries no drift that the rejection could read as a structure.
    #[test]
    fn the_low_pass_keeps_the_mean_of_a_ramp() {
        let (w, h) = (64usize, 64usize);
        let img: Vec<f32> = (0..w * h).map(|i| 0.2 + 0.3 * (i % w) as f32 / w as f32).collect();
        let mut out = vec![0.0f32; w * h];
        ag_gauss(&img, &mut out, w, h, ag_sigma(1, 3));
        let mean_in = img.iter().map(|v| f64::from(*v)).sum::<f64>() / (w * h) as f64;
        let mean_out = out.iter().map(|v| f64::from(*v)).sum::<f64>() / (w * h) as f64;
        assert!((mean_in - mean_out).abs() < 1e-5, "{mean_in} vs {mean_out}");
    }
}
