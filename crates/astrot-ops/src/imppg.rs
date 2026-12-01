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
// This file is derived from or incorporates code from ImPPG (Image
// Post-Processor), Copyright (C) 2015-2025 Filip Szczerek, licensed under
// GPL-3.0-or-later (src/math_utils, src/backend/src/cpu_bmp, src/common).
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The solar post-processing of ImPPG 2.1 (its CPU back end), sample for sample: normalisation,
//! Lucy-Richardson deconvolution with a Gaussian kernel (and the deringing of overexposed edges),
//! a chain of unsharp masks (fixed or adaptive to the brightness), then a free tone curve
//! (Catmull-Rom spline, polyline or gamma). Every step works on single precision planes in
//! [0, 1]; the settings read and write the XML files of the reference.
//!
//! Faithful details kept on purpose: the deconvolution returns the estimate before the last one
//! (the swap of its loop), the deringing mask looks at the four diagonal neighbours only, the
//! convolution adds the border taps after the inner ones, and the adaptive mask of an RGB image is
//! the mean of the three channels.

use astrot_core::{Error, Result};

use crate::parx;

/// `YOUNG_VAN_VLIET_MIN_KERNEL_RADIUS`: from this radius the recursive Gaussian is used.
const YVV_MIN_RADIUS: i32 = 8;
/// `DERINGING_BRIGHTNESS_THRESHOLD`.
const DERINGING_THRESHOLD: f32 = 254.0 / 255.0;
/// `RAW_IMAGE_BLUR_SIGMA_FOR_ADAPTIVE_UNSHARP_MASK`.
const ADAPTIVE_BLUR_SIGMA: f32 = 1.0;
/// `DEFAULT_LUT_SIZE` of the approximated tone curve.
const LUT_SIZE: usize = 1 << 16;

// ------------------------------------------------------------------ Gaussian convolution

/// `CalculateGaussianKernelProjection`: `2 radius - 1` taps, normalised.
pub fn kernel_projection(radius: i32, sigma: f32) -> Vec<f32> {
    let n = (2 * radius - 1).max(1) as usize;
    let mut k: Vec<f32> = (0..n)
        .map(|i| {
            let d = (radius - 1) - i as i32;
            (-((d * d) as f32) / (2.0f32 * sigma * sigma)).exp()
        })
        .collect();
    let mut sum = 0.0f32;
    for v in &k {
        sum += *v;
    }
    for v in &mut k {
        *v /= sum;
    }
    k
}

/// The radius of a kernel: `ceil(3 sigma)` in single precision.
fn kernel_radius(sigma: f32) -> i32 {
    (sigma * 3.0f32).ceil() as i32
}

/// `Transpose`: `w` columns and `h` rows into `h` columns and `w` rows, into `out`.
fn transpose_into(input: &[f32], w: usize, h: usize, out: &mut [f32]) {
    parx::chunks_mut_enum(out, h.max(1), |x, row| {
        for (y, v) in row.iter_mut().enumerate() {
            *v = input[y * w + x];
        }
    });
}

/// `Transpose`: `w` columns and `h` rows into `h` columns and `w` rows.
fn transpose(input: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    transpose_into(input, w, h, &mut out);
    out
}

/// `ConvolveSeparableTranspose` into caller-supplied scratch and output planes (`w * h` each).
#[allow(clippy::too_many_arguments)]
fn convolve_separable_transpose_into(
    input: &[f32],
    w: usize,
    h: usize,
    kernel: &[f32],
    radius: i32,
    conv_rows: &mut [f32],
    conv_rows_t: &mut [f32],
    output: &mut [f32],
) {
    let (wi, hi) = (w as i32, h as i32);
    let r = radius;
    let k = |i: i32| kernel[(i + r - 1) as usize];
    conv_rows.fill(0.0);
    if wi > 2 * (r - 1) {
        let len = (wi - 2 * (r - 1)) as usize;
        let off = (r - 1) as usize;
        parx::chunks_mut_enum(conv_rows, w.max(1), |y, out| {
            let src = &input[y * w..(y + 1) * w];
            // Convolve1Dstep_OfsZero then Convolve1Dstep_OfsNonZero for every tap
            let kv = k(0);
            for i in 0..len {
                let influence = src[off + i] * kv;
                out[off + i] += influence;
            }
            for t in 1..=(r - 1) {
                let kv = k(t);
                let t = t as usize;
                for i in 0..len {
                    let influence = src[off + i] * kv;
                    out[off + i + t] += influence;
                    out[off + i - t] += influence;
                }
            }
        });
    }
    // the near-border elements: the border values replicated outside of the array
    parx::chunks_mut_enum(conv_rows, w.max(1), |y, out| {
        let src = &input[y * w..(y + 1) * w];
        for x in (-r + 1)..=(r - 2) {
            for i in 0..r {
                let influence = src[(x - i).clamp(0, wi - 1) as usize] * k(i);
                if x + i >= 0 && x + i < wi {
                    out[(x + i) as usize] += influence;
                }
                if x - i >= 0 && x - i < wi && i != 0 {
                    out[(x - i) as usize] += influence;
                }
            }
        }
        for x in (wi - (r - 1))..=(wi + r - 1) {
            for i in 0..r {
                let influence = src[(x + i).clamp(0, wi - 1) as usize] * k(i);
                if x + i < wi && x + i >= 0 {
                    out[(x + i) as usize] += influence;
                }
                if x - i < wi && x - i >= 0 && i != 0 {
                    out[(x - i) as usize] += influence;
                }
            }
        }
    });
    // the columns: the border elements first, straight into the transposed output
    output.fill(0.0);
    parx::chunks_mut_enum(output, h.max(1), |x, out| {
        let cr = |y: i32| conv_rows[x + y as usize * w];
        for y in (-r + 1)..=(r - 2) {
            for i in 0..r {
                let influence = cr((y - i).clamp(0, hi - 1)) * k(i);
                if y + i >= 0 && y + i < hi {
                    out[(y + i) as usize] += influence;
                }
                if y - i >= 0 && y - i < hi && i != 0 {
                    out[(y - i) as usize] += influence;
                }
            }
        }
        for y in (hi - (r - 1))..=(hi + r - 1) {
            for i in 0..r {
                let influence = cr((y + i).clamp(0, hi - 1)) * k(i);
                if y + i < hi && y + i >= 0 {
                    out[(y + i) as usize] += influence;
                }
                if y - i < hi && y - i >= 0 && i != 0 {
                    out[(y - i) as usize] += influence;
                }
            }
        }
    });
    // then the inner rows of the transposed rows
    transpose_into(conv_rows, w, h, conv_rows_t);
    if hi > 2 * (r - 1) {
        let len = (hi - 2 * (r - 1)) as usize;
        let off = (r - 1) as usize;
        parx::chunks_mut_enum(output, h.max(1), |x, out| {
            let src = &conv_rows_t[x * h..(x + 1) * h];
            let kv = k(0);
            for i in 0..len {
                let influence = src[off + i] * kv;
                out[off + i] += influence;
            }
            for t in 1..=(r - 1) {
                let kv = k(t);
                let t = t as usize;
                for i in 0..len {
                    let influence = src[off + i] * kv;
                    out[off + i + t] += influence;
                    out[off + i - t] += influence;
                }
            }
        });
    }
}

/// `ConvolveSeparableTranspose`: the separable convolution of a `w` x `h` plane by the projected
/// kernel, the border replicated, returned transposed (`w` rows of `h` samples). The inner taps
/// are added first, the border loops after them, as the reference does.
pub fn convolve_separable_transpose(input: &[f32], w: usize, h: usize, kernel: &[f32], radius: i32) -> Vec<f32> {
    let n = w * h;
    let mut conv_rows = vec![0.0f32; n];
    let mut conv_rows_t = vec![0.0f32; n];
    let mut output = vec![0.0f32; n];
    convolve_separable_transpose_into(input, w, h, kernel, radius, &mut conv_rows, &mut conv_rows_t, &mut output);
    output
}

/// `CalculateYvVCoefficients`: `(b0inv, b1, b2, b3, B)` of the recursive Gaussian.
fn yvv_coefficients(sigma: f32) -> (f32, f32, f32, f32, f32) {
    let q = if (0.5..=2.5).contains(&sigma) {
        3.97156f32 - 4.14554f32 * (1.0f32 - 0.26891f32 * sigma).sqrt()
    } else {
        0.98711f32 * sigma - 0.9633f32
    };
    let b0 = 1.57825f32 + 2.44413f32 * q + 1.4281f32 * q * q + 0.422205f32 * q * q * q;
    let b1 = 2.44413f32 * q + 2.85619f32 * q * q + 1.26661f32 * q * q * q;
    let b2 = -1.4281f32 * q * q - 1.26661f32 * q * q * q;
    let b3 = 0.422205f32 * q * q * q;
    let bb = 1.0f32 - ((b1 + b2 + b3) / b0);
    (1.0f32 / b0, b1, b2, b3, bb)
}

/// `YvVFilterValues`, forward then backward on one line in place.
fn yvv_line(line: &mut [f32], c: (f32, f32, f32, f32, f32)) {
    let (b0inv, b1, b2, b3, bb) = c;
    let n = line.len();
    if n == 0 {
        return;
    }
    let (mut p1, mut p2, mut p3) = (line[0], line[0], line[0]);
    for v in line.iter_mut() {
        let next = bb * *v + (b1 * p1 + b2 * p2 + b3 * p3) * b0inv;
        p3 = p2;
        p2 = p1;
        p1 = next;
        *v = next;
    }
    let (mut p1, mut p2, mut p3) = (line[n - 1], line[n - 1], line[n - 1]);
    for v in line.iter_mut().rev() {
        let next = bb * *v + (b1 * p1 + b2 * p2 + b3 * p3) * b0inv;
        p3 = p2;
        p2 = p1;
        p1 = next;
        *v = next;
    }
}

/// `ConvolveGaussianRecursiveTranspose` into caller-supplied `rows` scratch and `output`.
fn yvv_transpose_into(input: &[f32], w: usize, h: usize, sigma: f32, rows: &mut [f32], output: &mut [f32]) {
    let c = yvv_coefficients(sigma);
    rows.copy_from_slice(input);
    parx::chunks_mut(rows, w.max(1), |line| yvv_line(line, c));
    transpose_into(rows, w, h, output);
    parx::chunks_mut(output, h.max(1), |line| yvv_line(line, c));
}

/// `ConvolveGaussianRecursiveTranspose`: the Young & van Vliet Gaussian, rows then columns,
/// returned transposed.
pub fn yvv_transpose(input: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let n = w * h;
    let mut rows = vec![0.0f32; n];
    let mut t = vec![0.0f32; n];
    yvv_transpose_into(input, w, h, sigma, &mut rows, &mut t);
    t
}

/// The Gaussian of `sigma` returned transposed into `output`, reusing `tmp1`/`tmp2`.
#[allow(clippy::too_many_arguments)]
fn gaussian_transpose_into(
    input: &[f32],
    w: usize,
    h: usize,
    sigma: f32,
    kernel: &[f32],
    radius: i32,
    tmp1: &mut [f32],
    tmp2: &mut [f32],
    output: &mut [f32],
) {
    if radius < YVV_MIN_RADIUS {
        convolve_separable_transpose_into(input, w, h, kernel, radius, tmp1, tmp2, output);
    } else {
        yvv_transpose_into(input, w, h, sigma, tmp1, output);
    }
}

/// The Gaussian of `sigma` returned transposed: the kernel below a radius of 8, the recursive
/// filter from there (`ConvolutionMethod::AUTO`).
fn gaussian_transpose(input: &[f32], w: usize, h: usize, sigma: f32, kernel: &[f32], radius: i32) -> Vec<f32> {
    if radius < YVV_MIN_RADIUS { convolve_separable_transpose(input, w, h, kernel, radius) } else { yvv_transpose(input, w, h, sigma) }
}

/// `ConvolveSeparable`: the Gaussian blur of a plane.
pub fn gaussian_blur(input: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let radius = kernel_radius(sigma);
    let kernel = if radius < YVV_MIN_RADIUS { kernel_projection(radius, sigma) } else { Vec::new() };
    let t = gaussian_transpose(input, w, h, sigma, &kernel, radius);
    transpose(&t, h, w)
}

fn clamp01(plane: &mut [f32]) {
    parx::each_mut(plane, |v| *v = v.clamp(0.0, 1.0));
}

// ------------------------------------------------------------------ Lucy-Richardson

/// `LucyRichardsonGaussian`. The reference swaps the two estimates at the end of each iteration
/// and then copies the one before the swap, so `iterations` passes give the estimate of
/// `iterations - 1` (one pass gives the input back): that is what it shows and saves.
pub fn lucy_richardson(input: &[f32], w: usize, h: usize, iterations: u32, sigma: f32) -> Vec<f32> {
    if iterations == 0 {
        return input.to_vec();
    }
    let n = w * h;
    let radius = kernel_radius(sigma);
    let kernel = kernel_projection(radius, sigma);
    let input_t = transpose(input, w, h);
    let mut prev = input.to_vec();
    let mut next = vec![0.0f32; n];
    let mut est_t = vec![0.0f32; n];
    let mut tmp1 = vec![0.0f32; n];
    let mut tmp2 = if radius < YVV_MIN_RADIUS { vec![0.0f32; n] } else { Vec::new() };
    for _ in 0..iterations {
        gaussian_transpose_into(&prev, w, h, sigma, &kernel, radius, &mut tmp1, &mut tmp2, &mut est_t);
        parx::each_mut_zip(&mut est_t[..], &input_t[..], |v, &inp| *v = inp / (*v + 1.0e-8f32));
        // the transposed array as a plane of `h` columns and `w` rows: back to the frame
        gaussian_transpose_into(&est_t, h, w, sigma, &kernel, radius, &mut tmp1, &mut tmp2, &mut next);
        parx::each_mut_zip(&mut next[..], &prev[..], |c, &p| *c *= p);
        std::mem::swap(&mut prev, &mut next);
    }
    next
}

/// `FillTresholdVicinityMask`: the pixels within `ceil(2 sigma) - 1` of a pixel that reaches the
/// threshold next to one below it (the four diagonal neighbours, as in the reference).
fn vicinity_mask(input: &[f32], w: usize, h: usize, threshold: f32, sigma: f32) -> Vec<u8> {
    let (wi, hi) = (w as i32, h as i32);
    let scan_row = |y: i32| -> Vec<(i32, i32)> {
        let mut row_border = Vec::new();
        for x in 0..wi {
            if input[(y * wi + x) as usize] < threshold {
                for j in -1..=1 {
                    for i in -1..=1 {
                        if i != 0
                            && j != 0
                            && x + i >= 0
                            && x + i < wi
                            && y + j >= 0
                            && y + j < hi
                            && input[((y + j) * wi + x + i) as usize] >= threshold
                        {
                            row_border.push((x + i, y + j));
                        }
                    }
                }
            }
        }
        row_border
    };
    let rows: Vec<Vec<(i32, i32)>> = if w * h < parx::MIN_LEN {
        (0..hi).map(scan_row).collect()
    } else {
        use rayon::prelude::*;
        (0..hi).into_par_iter().map(scan_row).collect()
    };
    let dist = (sigma * 2.0f32).ceil() as i32;
    let mut mask = vec![0u8; w * h];
    for row in rows {
        for (x, y) in row {
            for i in -(dist - 1)..=(dist - 1) {
                for j in -(dist - 1)..=(dist - 1) {
                    if x + i >= 0 && x + i < wi && y + j >= 0 && y + j < hi {
                        mask[((y + j) * wi + x + i) as usize] = 1;
                    }
                }
            }
        }
    }
    mask
}

/// `BlurThresholdVicinity`: the plane blurred around the edges of the overexposed areas (the
/// deringing applied before the deconvolution).
pub fn blur_threshold_vicinity(input: &[f32], w: usize, h: usize, threshold: f32, sigma: f32) -> Vec<f32> {
    let mask = vicinity_mask(input, w, h, threshold, sigma);
    let mut out = gaussian_blur(input, w, h, sigma);
    parx::each_mut_enum(&mut out[..], |i, v| {
        if mask[i] == 0 {
            *v = input[i];
        }
    });
    out
}

// ------------------------------------------------------------------ unsharp masking

/// One unsharp mask (`UnsharpMask`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnsharpMask {
    pub adaptive: bool,
    pub sigma: f32,
    pub amount_min: f32,
    pub amount_max: f32,
    pub threshold: f32,
    pub width: f32,
}

impl Default for UnsharpMask {
    fn default() -> Self {
        Self { adaptive: false, sigma: 1.3, amount_min: 1.0, amount_max: 1.0, threshold: 0.01, width: 0.1 }
    }
}

impl UnsharpMask {
    /// `IsEffective`: an amount of 1 leaves the image as it is.
    pub fn is_effective(&self) -> bool {
        (!self.adaptive && self.amount_max != 1.0) || (self.adaptive && (self.amount_min != 1.0 || self.amount_max != 1.0))
    }

    /// `GetAdaptiveUnshMaskTransitionCurve`: the cubic between the two amounts.
    pub fn transition(&self) -> [f32; 4] {
        let (w, t, lo, hi) = (self.width, self.threshold, self.amount_min, self.amount_max);
        let divisor = 4.0f32 * w * w * w;
        let a = (lo - hi) / divisor;
        let b = 3.0f32 * (hi - lo) * t / divisor;
        let c = 3.0f32 * (hi - lo) * (w - t) * (w + t) / divisor;
        let d = (2.0f32 * w * w * w * (lo + hi) + 3.0f32 * t * w * w * (lo - hi) + t * t * t * (hi - lo)) / divisor;
        [a, b, c, d]
    }
}

/// `c_UnsharpMaskingThread::DoWork` on one plane: the plane against its Gaussian, the amount fixed
/// or taken from the blurred brightness of the raw image, then clamped.
pub fn unsharp(input: &[f32], w: usize, h: usize, um: &UnsharpMask, raw_blurred: Option<&[f32]>) -> Vec<f32> {
    let gauss = gaussian_blur(input, w, h, um.sigma);
    let mut out = vec![0.0f32; w * h];
    match (um.adaptive, raw_blurred) {
        (true, Some(lum)) => {
            let [a, b, c, d] = um.transition();
            let (lo, hi, t, tw) = (um.amount_min, um.amount_max, um.threshold, um.width);
            parx::each_mut_enum(&mut out[..], |i, v| {
                let l = lum[i];
                let amount = if l < t - tw {
                    lo
                } else if l > t + tw {
                    hi
                } else {
                    l * (l * (a * l + b) + c) + d
                };
                *v = amount * input[i] + (1.0f32 - amount) * gauss[i];
            });
        }
        _ => {
            let amount = um.amount_max;
            parx::each_mut_enum(&mut out[..], |i, v| *v = amount * input[i] + (1.0f32 - amount) * gauss[i]);
        }
    }
    clamp01(&mut out);
    out
}

// ------------------------------------------------------------------ tone curve

/// The tone curve (`c_ToneCurve`): points sorted by `x`, interpolated by Catmull-Rom splines
/// (quadratic in the first and last intervals), by a polyline, or a gamma between the first and
/// the last point. The curve need not be monotonic.
#[derive(Debug, Clone, PartialEq)]
pub struct ToneCurve {
    points: Vec<(f32, f32)>,
    spline: Vec<[f32; 4]>,
    pub smooth: bool,
    is_gamma: bool,
    gamma: f32,
}

impl Default for ToneCurve {
    fn default() -> Self {
        let mut c = Self { points: vec![(0.0, 0.0), (1.0, 1.0)], spline: Vec::new(), smooth: true, is_gamma: false, gamma: 1.0 };
        c.calculate_spline();
        c
    }
}

impl ToneCurve {
    /// A curve through `points` (sorted by `x`, at least two, `x` strictly increasing).
    pub fn from_points(points: &[(f32, f32)], smooth: bool) -> Result<Self> {
        if points.len() < 2 {
            return Err(Error::param("curve", "a tone curve needs at least two points"));
        }
        let mut c = Self { points: Vec::new(), spline: Vec::new(), smooth, is_gamma: false, gamma: 1.0 };
        for &(x, y) in points {
            c.add_point(x, y)?;
        }
        Ok(c)
    }

    pub fn points(&self) -> &[(f32, f32)] {
        &self.points
    }

    pub fn is_gamma(&self) -> bool {
        self.is_gamma
    }

    pub fn gamma(&self) -> f32 {
        self.gamma
    }

    /// `SetGammaMode`: the gamma curve keeps the first and the last point only.
    pub fn set_gamma(&mut self, on: bool, gamma: f32) {
        self.is_gamma = on;
        self.gamma = gamma;
        if on && self.points.len() > 2 {
            let (first, last) = (self.points[0], self.points[self.points.len() - 1]);
            self.points = vec![first, last];
        }
        self.calculate_spline();
    }

    /// `AddPoint`: kept sorted; two points at the same `x` are refused.
    pub fn add_point(&mut self, x: f32, y: f32) -> Result<usize> {
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return Err(Error::param("curve", "the points of a tone curve lie in [0, 1]"));
        }
        let at = self.points.partition_point(|p| p.0 < x);
        if self.points.get(at).is_some_and(|p| p.0 == x) {
            return Err(Error::param("curve", "two points of a tone curve have the same x"));
        }
        self.points.insert(at, (x, y));
        self.calculate_spline();
        Ok(at)
    }

    /// `CalculateSpline`.
    fn calculate_spline(&mut self) {
        let p = &self.points;
        let n = p.len();
        self.spline.clear();
        for i in 0..n.saturating_sub(1) {
            let (dxs, dys) =
                if i == 0 { (p[i + 1].0 - p[i].0, p[i + 1].1 - p[i].1) } else { (p[i + 1].0 - p[i - 1].0, p[i + 1].1 - p[i - 1].1) };
            let (dxe, dye) =
                if i == n - 2 { (p[i + 1].0 - p[i].0, p[i + 1].1 - p[i].1) } else { (p[i + 2].0 - p[i].0, p[i + 2].1 - p[i].1) };
            let dx = p[i + 1].0 - p[i].0;
            let mut tan1 = dys / dxs;
            let mut tan2 = dye / dxe;
            tan1 *= dx;
            tan2 *= dx;
            let sp = if n > 2 && i == 0 {
                let (p0, p1, p2) = (p[0], p[1], p[2]);
                let tanr = (p2.1 - p0.1) / (p2.0 - p0.0) * (p1.0 - p0.0);
                let d = p0.1;
                let b = tanr - p1.1 + d;
                let c = p1.1 - b - d;
                [0.0, b, c, d]
            } else if n > 2 && i == n - 2 {
                let (p0, p1, p2) = (p[n - 1], p[n - 2], p[n - 3]);
                let tanl = (p0.1 - p2.1) / (p0.0 - p2.0) * (p0.0 - p1.0);
                let d = p1.1;
                let c = tanl;
                let b = p0.1 - c - d;
                [0.0, b, c, d]
            } else {
                let d = p[i].1;
                let c = tan1;
                let a = tan2 - 2.0f32 * p[i + 1].1 + c + 2.0f32 * d;
                let b = p[i + 1].1 - a - c - d;
                [a, b, c, d]
            };
            self.spline.push(sp);
        }
    }

    /// `GetPreciseValue`: the curve at `input`, clamped to [0, 1].
    pub fn value(&self, input: f32) -> f32 {
        let p = &self.points;
        let result = if self.is_gamma {
            if input <= p[0].0 {
                return p[0].1;
            } else if input >= p[1].0 {
                return p[1].1;
            }
            p[0].1 + ((input - p[0].0) / (p[1].0 - p[0].0)).powf(1.0f32 / self.gamma) * (p[1].1 - p[0].1)
        } else {
            let next = p.partition_point(|q| q.0 < input);
            if next == p.len() && input >= p[p.len() - 1].0 {
                return p[p.len() - 1].1;
            }
            if next == 0 {
                return p[0].1;
            }
            let delta_x = p[next].0 - p[next - 1].0;
            if !self.smooth {
                let delta_y = p[next].1 - p[next - 1].1;
                p[next - 1].1 + delta_y * (input - p[next - 1].0) / delta_x
            } else {
                let t = (input - p[next - 1].0) / delta_x;
                let [a, b, c, d] = self.spline[next - 1];
                t * (t * (t * a + b) + c) + d
            }
        };
        result.clamp(0.0, 1.0)
    }

    /// `RefreshLut`: the 65536 values of the approximated curve (the preview of the reference).
    pub fn lut(&self) -> Vec<f32> {
        parx::collect_range(LUT_SIZE, |i| self.value(i as f32 * (1.0f32 / (LUT_SIZE - 1) as f32)))
    }

    /// `IsIdentity`.
    pub fn is_identity(&self) -> bool {
        let p = &self.points;
        p.len() == 2 && p[0] == (0.0, 0.0) && p[1] == (1.0, 1.0) && (!self.is_gamma || self.gamma == 1.0)
    }

    /// `Invert`: the points reflected horizontally (a negative image).
    pub fn invert(&mut self) {
        let (xmax, xmin) = (self.points[0].0, self.points[self.points.len() - 1].0);
        self.points = self.points.iter().rev().map(|&(x, y)| (xmin + xmax - x, y)).collect();
        self.calculate_spline();
    }

    /// `Stretch`: the points spread over [min, max].
    pub fn stretch(&mut self, min: f32, max: f32) {
        let (cmin, cmax) = (self.points[0].0, self.points[self.points.len() - 1].0);
        self.points = self.points.iter().map(|&(x, y)| (min + (x - cmin) * (max - min) / (cmax - cmin), y)).collect();
        self.calculate_spline();
    }

    /// The curve on every sample (precise values, as the reference saves).
    pub fn apply(&self, plane: &mut [f32]) {
        parx::each_mut(plane, |v| *v = self.value(*v));
    }
}

// ------------------------------------------------------------------ settings and pipeline

/// `ProcessingSettings`.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub normalization: Option<(f32, f32)>,
    pub lr_sigma: f32,
    pub lr_iterations: u32,
    pub deringing: bool,
    /// At least one (a no-op mask by default).
    pub masks: Vec<UnsharpMask>,
    pub curve: ToneCurve,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            normalization: None,
            lr_sigma: 1.0,
            lr_iterations: 0,
            deringing: false,
            masks: vec![UnsharpMask::default()],
            curve: ToneCurve::default(),
        }
    }
}

/// `NormalizeFpImage`: the samples of every channel mapped linearly so the darkest becomes `min`
/// and the brightest `max`, then clamped.
pub fn normalize(planes: &mut [Vec<f32>], min: f32, max: f32) {
    let mut lmin = f32::MAX;
    let mut lmax = -f32::MAX;
    for p in planes.iter() {
        for &v in p {
            if v < lmin {
                lmin = v;
            }
            if v > lmax {
                lmax = v;
            }
        }
    }
    let a = (max - min) / (lmax - lmin);
    let b = max - a * lmax;
    for p in planes.iter_mut() {
        parx::each_mut(p, |v| *v = (a * *v + b).clamp(0.0, 1.0));
    }
}

/// The intermediate results of a run: after the deconvolution, after each mask, at the end.
#[derive(Debug, Clone)]
pub struct Stages {
    pub sharpened: Vec<Vec<f32>>,
    pub masked: Vec<Vec<Vec<f32>>>,
    pub output: Vec<Vec<f32>>,
}

/// The whole processing of `planes` (one for a mono image, three for RGB), each `w` x `h`.
pub fn process(mut planes: Vec<Vec<f32>>, w: usize, h: usize, s: &Settings) -> Result<Stages> {
    if planes.is_empty() || planes.iter().any(|p| p.len() != w * h) {
        return Err(Error::param("image", "the planes must all hold the width times the height"));
    }
    if s.masks.is_empty() {
        return Err(Error::param("unsharp", "at least one unsharp mask is required"));
    }
    if s.lr_iterations > 0 && s.lr_sigma <= 0.0 {
        return Err(Error::param("lr_sigma", "the sigma of the deconvolution must be positive"));
    }
    if let Some((lo, hi)) = s.normalization {
        normalize(&mut planes, lo, hi);
    }
    // the brightness of the adaptive masks: the raw image (the mean of an RGB one) blurred
    let raw_blurred = s.masks.iter().any(|m| m.adaptive).then(|| {
        let mono: Vec<f32> = if planes.len() == 3 {
            (0..w * h).map(|i| ((planes[0][i] + planes[1][i] + planes[2][i]) as f64 / 3.0) as f32).collect()
        } else {
            planes[0].clone()
        };
        gaussian_blur(&mono, w, h, ADAPTIVE_BLUR_SIGMA)
    });
    let sharpened: Vec<Vec<f32>> = if s.lr_iterations == 0 {
        planes
    } else {
        parx::map_collect(&planes[..], |p| {
            let src = if s.deringing { blur_threshold_vicinity(p, w, h, DERINGING_THRESHOLD, s.lr_sigma) } else { p.clone() };
            let mut out = lucy_richardson(&src, w, h, s.lr_iterations, s.lr_sigma);
            clamp01(&mut out);
            out
        })
    };
    let mut masked: Vec<Vec<Vec<f32>>> = Vec::with_capacity(s.masks.len());
    let mut current = sharpened.clone();
    for um in &s.masks {
        if um.is_effective() {
            if um.adaptive && raw_blurred.is_none() {
                return Err(Error::param("unsharp", "no brightness for the adaptive mask"));
            }
            current = parx::map_collect(&current[..], |p| unsharp(p, w, h, um, raw_blurred.as_deref()));
        }
        masked.push(current.clone());
    }
    let mut output = current;
    if !s.curve.is_identity() {
        for p in &mut output {
            s.curve.apply(p);
        }
    }
    Ok(Stages { sharpened, masked, output })
}

// ------------------------------------------------------------------ the XML of the settings

/// `NumFormatter::Format(value, 5)`: fixed notation with five decimals, a point as separator.
fn fmt(v: f32) -> String {
    format!("{:.5}", v as f64)
}

/// `SerializeSettings`: the settings file of the reference.
pub fn to_xml(s: &Settings) -> String {
    let b = |v: bool| if v { "true" } else { "false" };
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<imppg>\n");
    x.push_str(&format!(
        "    <lucy-richardson sigma=\"{}\" iterations=\"{}\" deringing=\"{}\"/>\n",
        fmt(s.lr_sigma),
        s.lr_iterations,
        b(s.deringing)
    ));
    x.push_str("    <unsharp_mask_list>\n");
    for m in &s.masks {
        x.push_str(&format!(
            "        <unsharp_mask adaptive=\"{}\" sigma=\"{}\" amount_min=\"{}\" amount_max=\"{}\" amount_threshold=\"{}\" amount_width=\"{}\"/>\n",
            b(m.adaptive),
            fmt(m.sigma),
            fmt(m.amount_min),
            fmt(m.amount_max),
            fmt(m.threshold),
            fmt(m.width)
        ));
    }
    x.push_str("    </unsharp_mask_list>\n");
    let c = &s.curve;
    let gamma = if c.is_gamma { format!(" gamma=\"{}\"", fmt(c.gamma)) } else { String::new() };
    let pts: String = c.points.iter().map(|(px, py)| format!("{};{};", fmt(*px), fmt(*py))).collect();
    x.push_str(&format!("    <tone_curve smooth=\"{}\" is_gamma=\"{}\"{}>{}</tone_curve>\n", b(c.smooth), b(c.is_gamma), gamma, pts));
    let (en, lo, hi) = match s.normalization {
        Some((lo, hi)) => (true, lo, hi),
        None => (false, 0.0, 1.0),
    };
    x.push_str(&format!("    <normalization enabled=\"{}\" min=\"{}\" max=\"{}\"/>\n", b(en), fmt(lo), fmt(hi)));
    x.push_str("</imppg>\n");
    x
}

/// One element of the settings file: its name, its attributes, its text.
struct Elem {
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<Elem>,
}

impl Elem {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
}

/// A small XML reader for the settings files: elements, attributes, text; the declaration and
/// the comments are skipped.
fn parse_xml(src: &str) -> Result<Elem> {
    let bad = || Error::param("settings", "not a valid settings file");
    let mut stack: Vec<Elem> = vec![Elem { name: String::new(), attrs: Vec::new(), text: String::new(), children: Vec::new() }];
    let mut rest = src;
    while let Some(lt) = rest.find('<') {
        let text = &rest[..lt];
        if let Some(top) = stack.last_mut() {
            top.text.push_str(text);
        }
        rest = &rest[lt..];
        if rest.starts_with("<?") {
            let end = rest.find("?>").ok_or_else(bad)?;
            rest = &rest[end + 2..];
        } else if rest.starts_with("<!--") {
            let end = rest.find("-->").ok_or_else(bad)?;
            rest = &rest[end + 3..];
        } else if rest.starts_with("</") {
            let end = rest.find('>').ok_or_else(bad)?;
            let name = rest[2..end].trim();
            let done = stack.pop().ok_or_else(bad)?;
            if done.name != name {
                return Err(bad());
            }
            stack.last_mut().ok_or_else(bad)?.children.push(done);
            rest = &rest[end + 1..];
        } else {
            let end = rest.find('>').ok_or_else(bad)?;
            let mut inner = &rest[1..end];
            let closed = inner.ends_with('/');
            if closed {
                inner = &inner[..inner.len() - 1];
            }
            let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
            let mut el = Elem { name: inner[..name_end].to_string(), attrs: Vec::new(), text: String::new(), children: Vec::new() };
            let mut a = inner[name_end..].trim_start();
            while !a.is_empty() {
                let eq = a.find('=').ok_or_else(bad)?;
                let key = a[..eq].trim().to_string();
                let after = a[eq + 1..].trim_start();
                let q = after.chars().next().ok_or_else(bad)?;
                if q != '"' && q != '\'' {
                    return Err(bad());
                }
                let close = after[1..].find(q).ok_or_else(bad)?;
                el.attrs.push((key, after[1..1 + close].to_string()));
                a = after[close + 2..].trim_start();
            }
            if closed {
                stack.last_mut().ok_or_else(bad)?.children.push(el);
            } else {
                stack.push(el);
            }
            rest = &rest[end + 1..];
        }
    }
    let root = stack.pop().ok_or_else(bad)?;
    if !stack.is_empty() {
        return Err(bad());
    }
    root.children.into_iter().find(|e| e.name == "imppg").ok_or_else(bad)
}

/// `NumFormatter::Parse`: a comma is taken as the decimal point.
fn num(s: Option<&str>) -> Result<f32> {
    s.map(|v| v.trim().replace(',', "."))
        .and_then(|v| v.parse::<f32>().ok())
        .ok_or_else(|| Error::param("settings", "a number of the settings file is not valid"))
}

fn boolean(s: Option<&str>) -> Result<bool> {
    match s {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => Err(Error::param("settings", "a switch of the settings file is not valid")),
    }
}

fn mask_of(e: &Elem) -> Result<UnsharpMask> {
    Ok(UnsharpMask {
        adaptive: boolean(e.attr("adaptive"))?,
        sigma: num(e.attr("sigma"))?,
        amount_min: num(e.attr("amount_min"))?,
        amount_max: num(e.attr("amount_max"))?,
        threshold: num(e.attr("amount_threshold"))?,
        width: num(e.attr("amount_width"))?,
    })
}

/// `DeserializeSettings`: the settings of a file of the reference (or of AstroT).
pub fn from_xml(src: &str) -> Result<Settings> {
    let root = parse_xml(src)?;
    let mut s = Settings::default();
    for e in &root.children {
        match e.name.as_str() {
            "lucy-richardson" => {
                s.lr_sigma = num(e.attr("sigma"))?;
                s.lr_iterations = e
                    .attr("iterations")
                    .and_then(|v| v.trim().parse::<u32>().ok())
                    .ok_or_else(|| Error::param("settings", "iterations"))?;
                s.deringing = boolean(e.attr("deringing"))?;
            }
            // the files of the versions with one mask
            "unsharp_mask" => s.masks = vec![mask_of(e)?],
            "unsharp_mask_list" => {
                s.masks = e.children.iter().filter(|c| c.name == "unsharp_mask").map(mask_of).collect::<Result<Vec<_>>>()?;
                if s.masks.is_empty() {
                    return Err(Error::param("settings", "an empty list of unsharp masks"));
                }
            }
            "tone_curve" => {
                let smooth = boolean(e.attr("smooth"))?;
                let is_gamma = boolean(e.attr("is_gamma"))?;
                let values: Vec<f32> = e
                    .text
                    .replace(',', ".")
                    .split(';')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(|v| v.parse::<f32>().map_err(|_| Error::param("settings", "a point of the tone curve is not valid")))
                    .collect::<Result<_>>()?;
                if values.len() % 2 != 0 {
                    return Err(Error::param("settings", "an odd number of tone curve values"));
                }
                // points with the same x (older files) become one with the mean y
                let mut pts: Vec<(f32, f32)> = Vec::new();
                let (mut acc_x, mut acc_sum, mut acc_n) = (0.0f64, 0.0f64, 0usize);
                let mut last: Option<f32> = None;
                for pair in values.chunks_exact(2) {
                    let (x, y) = (pair[0], pair[1]);
                    if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) || last.is_some_and(|l| x < l) {
                        return Err(Error::param("settings", "the tone curve points are out of order"));
                    }
                    match last {
                        Some(l) if x > l => {
                            pts.push((acc_x as f32, (acc_sum / acc_n as f64) as f32));
                            (acc_x, acc_sum, acc_n) = (x as f64, y as f64, 1);
                        }
                        Some(_) => {
                            acc_sum += y as f64;
                            acc_n += 1;
                        }
                        None => (acc_x, acc_sum, acc_n) = (x as f64, y as f64, 1),
                    }
                    last = Some(x);
                }
                if acc_n > 0 {
                    pts.push((acc_x as f32, (acc_sum / acc_n as f64) as f32));
                }
                let mut c = ToneCurve::from_points(&pts, smooth)?;
                if is_gamma {
                    c.set_gamma(true, num(e.attr("gamma"))?);
                }
                s.curve = c;
            }
            "normalization" => {
                let en = boolean(e.attr("enabled"))?;
                let (lo, hi) = (num(e.attr("min"))?, num(e.attr("max"))?);
                s.normalization = en.then_some((lo, hi));
            }
            _ => {}
        }
    }
    Ok(s)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_plane_stays_flat() {
        let (w, h) = (37, 23);
        // a flat plane stays flat, through the kernel and through the recursive filter
        let flat = vec![0.4f32; w * h];
        for s in [0.8f32, 2.0, 3.0] {
            assert!(gaussian_blur(&flat, w, h, s).iter().all(|v| (v - 0.4).abs() < 2e-4), "sigma {s}");
        }
    }

    #[test]
    fn one_iteration_gives_the_input_back() {
        let (w, h) = (20, 12);
        let img: Vec<f32> = (0..w * h).map(|i| 0.2 + ((i * 31) % 17) as f32 / 40.0).collect();
        assert_eq!(lucy_richardson(&img, w, h, 1, 1.3), img);
        assert_ne!(lucy_richardson(&img, w, h, 3, 1.3), img);
    }

    #[test]
    fn the_curve_follows_the_points_and_can_be_inverted() {
        let mut c = ToneCurve::from_points(&[(0.0, 0.0), (0.3, 0.8), (0.6, 0.2), (1.0, 1.0)], true).unwrap();
        assert!((c.value(0.3) - 0.8).abs() < 1e-6 && (c.value(0.6) - 0.2).abs() < 1e-6);
        assert_eq!(c.value(0.0), 0.0);
        c.invert();
        assert!((c.value(0.7) - 0.8).abs() < 1e-6);
        assert!(ToneCurve::default().is_identity());
        let mut g = ToneCurve::default();
        g.set_gamma(true, 2.0);
        assert!((g.value(0.25) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_settings_file_reads_back() {
        let mut s = Settings { lr_sigma: 1.3, lr_iterations: 50, deringing: true, ..Default::default() };
        s.masks = vec![
            UnsharpMask { adaptive: true, sigma: 2.0, amount_min: 1.0, amount_max: 3.5, threshold: 0.05, width: 0.02 },
            UnsharpMask::default(),
        ];
        s.curve = ToneCurve::from_points(&[(0.0, 0.0), (0.25, 0.6), (1.0, 1.0)], true).unwrap();
        s.normalization = Some((0.0, 0.9));
        let x = to_xml(&s);
        assert!(x.contains("<lucy-richardson sigma=\"1.30000\" iterations=\"50\" deringing=\"true\"/>"), "{x}");
        assert_eq!(from_xml(&x).unwrap(), s);
        // the legacy single mask and a comma as the decimal point
        let old = "<?xml version=\"1.0\"?><imppg><unsharp_mask adaptive=\"false\" sigma=\"1,5\" amount_min=\"1\" amount_max=\"2\" amount_threshold=\"0.01\" amount_width=\"0.1\"/></imppg>";
        let o = from_xml(old).unwrap();
        assert_eq!(o.masks.len(), 1);
        assert_eq!(o.masks[0].sigma, 1.5);
    }

    #[test]
    fn a_full_run_keeps_the_range() {
        let (w, h) = (48, 40);
        let img: Vec<f32> = (0..w * h).map(|i| ((i % w) as f32 / w as f32) * 0.8 + ((i / w) % 3) as f32 * 0.05).collect();
        let mut s = Settings { lr_sigma: 1.3, lr_iterations: 10, deringing: true, ..Default::default() };
        s.masks = vec![UnsharpMask { adaptive: true, sigma: 1.0, amount_min: 1.0, amount_max: 2.0, threshold: 0.3, width: 0.1 }];
        s.curve = ToneCurve::from_points(&[(0.0, 1.0), (1.0, 0.0)], false).unwrap();
        let out = process(vec![img], w, h, &s).unwrap();
        assert!(out.output[0].iter().all(|v| (0.0..=1.0).contains(v)));
    }
}
