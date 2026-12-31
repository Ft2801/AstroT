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
//
// The kernel estimator is the l0 descent method of Jeremy Anger, Gabriele
// Facciolo and Mauricio Delbracio, "Efficient Blind Deblurring under High Noise
// Levels", as distributed with the engine (filters/deconvolution/estimate_kernel.hpp
// and the helpers of utils.hpp, fft.hpp and edgetaper.hpp) under the MIT licence.
// The C++ sources carry: Copyright (c) 2018 Jeremy Anger, Gabriele Facciolo,
// Mauricio Delbracio.  Ported to Rust and modified for AstroT in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};

use crate::deconvolution::{cmul, conj};
use crate::fft::{self, Complex};
use crate::fftwf::{AlignedBuf, C32, RealPlane};

/// The side of the kernel a blind estimation starts from, the `-ks=` option of `makepsf`
/// (`args->ks`, 15 by default).
pub const DEFAULT_KERNEL_SIZE: usize = 15;

/// A sample plane held the way the reference holds `img_t<T>`: the channel is the fastest
/// index, `data[(y * width + x) * depth + channel]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Img {
    pub width: usize,
    pub height: usize,
    pub depth: usize,
    pub data: Vec<f32>,
}

impl Img {
    /// A plane of the given size, every sample zero.
    pub fn new(width: usize, height: usize, depth: usize) -> Self {
        Self { width, height, depth, data: vec![0.0; width * height * depth] }
    }

    /// A plane of the given size with every sample at `value`.
    pub fn filled(width: usize, height: usize, depth: usize, value: f32) -> Self {
        Self { width, height, depth, data: vec![value; width * height * depth] }
    }

    /// One sample of a single channel plane.
    #[inline]
    pub fn at(&self, x: usize, y: usize, channel: usize) -> f32 {
        self.data[(y * self.width + x) * self.depth + channel]
    }

    /// Sets one sample of a single channel plane.
    #[inline]
    pub fn set(&mut self, x: usize, y: usize, channel: usize, value: f32) {
        self.data[(y * self.width + x) * self.depth + channel] = value;
    }

    /// `img_t::resize`: a new geometry keeps the samples that were there and zeroes the ones
    /// that are new, exactly as `std::vector::resize` does in the reference.
    pub fn resize(&mut self, width: usize, height: usize, depth: usize) {
        if self.width == width && self.height == height && self.depth == depth {
            return;
        }
        self.width = width;
        self.height = height;
        self.depth = depth;
        self.data.resize(width * height * depth, 0.0);
    }

    /// `img_t::set_value`.
    pub fn set_value(&mut self, value: f32) {
        crate::parx::each_mut(&mut (self.data)[..], |v| {
            *v = value;
        });
    }

    /// `img_t::max`: the fold of `a > b ? a : b` from zero, so a plane of negative samples
    /// has the maximum zero.
    pub fn max(&self) -> f32 {
        crate::deconvolution::last_best(&self.data, |a, b| a > b)
    }

    /// `img_t::min`: the fold of `a < b ? a : b` from zero, so a plane of positive samples has
    /// the minimum zero.
    pub fn min(&self) -> f32 {
        crate::deconvolution::last_best(&self.data, |a, b| a < b)
    }

    /// `img_t::sum`: `std::accumulate` from zero, in the order of the samples.
    pub fn sum(&self) -> f32 {
        self.data.iter().fold(0.0f32, |a, &b| a + b)
    }

    /// `img_t::gradientx`: the forward difference along the rows, zero on the last column.
    pub fn gradientx(&mut self, u: &Img) {
        let (w, d) = (self.width, self.depth);
        if w == 0 || self.height == 0 || d == 0 {
            return;
        }
        crate::parx::chunks_mut_enum(&mut self.data, w * d, |y, row| {
            for x in 0..w.saturating_sub(1) {
                for l in 0..d {
                    row[x * d + l] = u.at(x + 1, y, l) - u.at(x, y, l);
                }
            }
            for l in 0..d {
                row[(w - 1) * d + l] = 0.0;
            }
        });
    }

    /// `img_t::gradienty`: the forward difference along the columns, zero on the last row.
    pub fn gradienty(&mut self, u: &Img) {
        let (w, h, d) = (self.width, self.height, self.depth);
        if w == 0 || h == 0 || d == 0 {
            return;
        }
        crate::parx::chunks_mut_enum(&mut self.data, w * d, |y, row| {
            if y < h.saturating_sub(1) {
                for x in 0..w {
                    for l in 0..d {
                        row[x * d + l] = u.at(x, y + 1, l) - u.at(x, y, l);
                    }
                }
            } else {
                row.fill(0.0);
            }
        });
    }
}

/// `std::norm` of a `std::complex<float>` as the reference compiles it: `re re + im im`.
#[inline]
fn norm(c: C32) -> f32 {
    c.re * c.re + c.im * c.im
}

/// `std::max(T(0), x)`: `0 < x ? x : 0`.
#[inline]
fn max0(x: f32) -> f32 {
    if 0.0 < x { x } else { 0.0 }
}

/// `fft::psf2otf`: the kernel close-packed into a plane of the requested size and transformed.
fn psf2otf(plane: &RealPlane, kernel: &Img) -> AlignedBuf {
    let (rows, at) = plane.kernel_rows((kernel.width, kernel.height), |x, y| kernel.at(x, y, 0));
    plane.spectrum_of_rows(&rows, &at)
}

/// `utils::circular_gradients`: the forward differences of a plane that wraps around.
#[cfg(test)]
fn circular_gradients(input: &Img) -> (Img, Img) {
    let (w, h, d) = (input.width, input.height, input.depth);
    let mut gx = Img::new(w, h, d);
    let mut gy = Img::new(w, h, d);
    if w > 0 && h > 0 && d > 0 {
        crate::parx::chunks_mut_enum(&mut gx.data, w * d, |y, row| {
            for x in 0..w {
                let nx = (x + 1) % w;
                for l in 0..d {
                    row[x * d + l] = input.at(nx, y, l) - input.at(x, y, l);
                }
            }
        });
        crate::parx::chunks_mut_enum(&mut gy.data, w * d, |y, row| {
            let ny = (y + 1) % h;
            for x in 0..w {
                for l in 0..d {
                    row[x * d + l] = input.at(x, ny, l) - input.at(x, y, l);
                }
            }
        });
    }
    (gx, gy)
}

/// `utils::circular_divergence`: the adjoint of [`circular_gradients`].
#[cfg(test)]
fn circular_divergence(gx: &Img, gy: &Img) -> Img {
    let (w, h, d) = (gx.width, gx.height, gx.depth);
    let mut out = Img::new(w, h, d);
    if w > 0 && h > 0 && d > 0 {
        crate::parx::chunks_mut_enum(&mut out.data, w * d, |y, row| {
            let prev_y = (y + h - 1) % h;
            for x in 0..w {
                let prev_x = (x + w - 1) % w;
                for l in 0..d {
                    row[x * d + l] = gx.at(x, y, l) - gx.at(prev_x, y, l) + gy.at(x, y, l) - gy.at(x, prev_y, l);
                }
            }
        });
    }
    out
}

/// `utils::center_kernel`: the kernel is rolled so that its centre of mass sits in the middle.
///
/// The reference has two versions of this; the one that is compiled when OpenMP is on (which
/// is every release build) leaves the samples whose source falls outside the kernel at their
/// old value instead of zeroing them, and that is the one reproduced here.
fn center_kernel(kernel: &mut Img) {
    let sum = kernel.sum();
    if sum == 0.0 {
        return;
    }
    let (mut dx, mut dy) = (0.0f32, 0.0f32);
    for y in 0..kernel.height {
        for x in 0..kernel.width {
            dx += kernel.at(x, y, 0) * x as f32;
            dy += kernel.at(x, y, 0) * y as f32;
        }
    }
    let shift_x = (dx / sum).round() as i64;
    let shift_y = (dy / sum).round() as i64;
    let copy = kernel.clone();
    let (cx, cy) = (kernel.width as i64 / 2, kernel.height as i64 / 2);
    for y in 0..kernel.height as i64 {
        for x in 0..kernel.width as i64 {
            let nx = x + shift_x - cx;
            let ny = y + shift_y - cy;
            if nx >= 0 && nx < kernel.width as i64 && ny >= 0 && ny < kernel.height as i64 {
                let v = copy.at(nx as usize, ny as usize, 0);
                kernel.set(x as usize, y as usize, 0, v);
            }
        }
    }
}

/// `labeling::labels`: the connected components of the non-zero samples, eight connected, the
/// background carrying the label zero. The labels are numbered from one, the roots being the
/// smallest label of each component as in the union-find of the reference.
fn label_components(kernel: &Img) -> Vec<usize> {
    let (w, h) = (kernel.width, kernel.height);
    let mut labels = vec![0usize; w * h];
    let mut equivalence: Vec<usize> = vec![0];
    let mut next_label = 0usize;
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                if kernel.at(x, y, 0) == 0.0 {
                    continue;
                }
                let tl = if y > 0 && x > 0 { labels[(y - 1) * w + x - 1] } else { 0 };
                let t = if y > 0 { labels[(y - 1) * w + x] } else { 0 };
                let tr = if y > 0 && x + 1 < w { labels[(y - 1) * w + x + 1] } else { 0 };
                let l = if x > 0 { labels[y * w + x - 1] } else { 0 };
                if tl + t + tr + l == 0 {
                    next_label += 1;
                    labels[y * w + x] = next_label;
                    equivalence.push(next_label);
                    continue;
                }
                let max = tl.max(t).max(tr).max(l);
                labels[y * w + x] = max;
                for label in [tl, t, tr, l] {
                    if label != 0 && label != max {
                        equivalence[label] = max;
                    }
                }
            }
        }
    });
    fn root(equivalence: &mut [usize], mut label: usize) -> usize {
        while label != equivalence[label] {
            equivalence[label] = equivalence[equivalence[label]];
            label = equivalence[label];
        }
        label
    }
    for label in labels.iter_mut() {
        *label = root(&mut equivalence, *label);
    }
    labels
}

/// `utils::remove_isolated_cc`: the components that hold less than a tenth of the kernel are
/// dropped, the kernel being normalised first.
fn remove_isolated_cc(kernel: &mut Img) {
    let sum = kernel.sum();
    if sum == 0.0 {
        return;
    }
    crate::parx::each_mut(&mut (kernel.data)[..], |v| {
        *v /= sum;
    });
    let labels = label_components(kernel);
    let mut component_sum: std::collections::HashMap<usize, f32> = std::collections::HashMap::new();
    for (i, &label) in labels.iter().enumerate() {
        *component_sum.entry(label).or_insert(0.0) += kernel.data[i];
    }
    for (i, &label) in labels.iter().enumerate() {
        if component_sum.get(&label).copied().unwrap_or(0.0) < 0.1 {
            kernel.data[i] = 0.0;
        }
    }
}

/// `gaussblur` of `core/arithm.c`: a Gaussian built in the Fourier domain with
/// `alpha = 1 / (pi sigma^2)` and the sum normalised to one.
pub fn gauss_blur(input: &[f32], width: usize, height: usize, sigma: f32) -> Vec<f32> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let n = width * height;
    let inverse_sigma_squared = 1.0 / f64::from(sigma) / f64::from(sigma);
    let alpha = inverse_sigma_squared / std::f64::consts::PI;
    let mut kernel = vec![0.0f64; n];
    crate::parx::chunks_exact_mut_enum(&mut kernel, width, |j, row| {
        let dy = if j < height / 2 { j as f64 } else { j as f64 - height as f64 };
        for (i, slot) in row.iter_mut().enumerate() {
            let dx = if i < width / 2 { i as f64 } else { i as f64 - width as f64 };
            let r = (dx * dx + dy * dy).sqrt();
            *slot = alpha * (-r * r * inverse_sigma_squared).exp();
        }
    });
    let sum = kernel.iter().fold(0.0f64, |acc, &v| acc + v);
    crate::parx::each_mut(&mut (kernel)[..], |v| {
        *v /= sum;
    });
    let mut signal: Vec<Complex> = crate::parx::map_collect(input, |&v| Complex::new(f64::from(v), 0.0));
    let mut kernel_freq: Vec<Complex> = crate::parx::map_collect(&kernel[..], |&v| Complex::new(v, 0.0));
    fft::fft2(&mut signal, width, height);
    fft::fft2(&mut kernel_freq, width, height);
    crate::parx::each_mut_zip(&mut (signal)[..], &(kernel_freq)[..], |s, k| {
        *s = *s * *k;
    });
    fft::ifft2(&mut signal, width, height);

    crate::parx::map_collect(&signal[..], |v| v.re as f32)
}

/// `bilinear` of `core/arithm.c`: the sample of a plane at a fractional position, clamped to
/// the last row and column outside it.
fn bilinear(input: &[f32], width: usize, height: usize, i_in: f32, j_in: f32) -> f32 {
    let ii = i_in as i64;
    let jj = j_in as i64;
    let clamp = |v: i64, hi: i64| v.clamp(0, hi) as usize;
    let (x0, x1) = (clamp(ii, width as i64 - 1), clamp(ii + 1, width as i64 - 1));
    let (y0, y1) = (clamp(jj, height as i64 - 1), clamp(jj + 1, height as i64 - 1));
    let a = input[y0 * width + x0];
    let b = input[y1 * width + x0];
    let c = input[y0 * width + x1];
    let d = input[y1 * width + x1];
    let xoffset = i_in - ii as f32;
    let yoffset = j_in - jj as f32;
    (a * (1.0 - xoffset) * (1.0 - yoffset)) + (b * (1.0 - xoffset) * yoffset) + (c * xoffset * (1.0 - yoffset)) + (d * xoffset * yoffset)
}

/// `shrink` of `core/arithm.c`: the plane is blurred and then sampled on the smaller grid, the
/// blur radius following the scale factor.
pub fn shrink(input: &[f32], out_w: usize, out_h: usize, in_w: usize, in_h: usize, scale: f32, sigma: f32) -> Vec<f32> {
    if scale == -2.0 {
        let mut out = vec![0.0f32; out_w * out_h];
        crate::parx::chunks_mut_enum(&mut (out)[..], out_w, |j, row_out| {
            if j >= out_h {
                return;
            }
            for i in 0..out_w {
                let g = input[(2 * j) * in_w + 2 * i]
                    + input[(2 * j) * in_w + 2 * i + 1]
                    + input[(2 * j + 1) * in_w + 2 * i]
                    + input[(2 * j + 1) * in_w + 2 * i + 1];
                row_out[i] = g * 0.25;
            }
        });
        return out;
    }
    let xf = in_w as f32 / out_w as f32;
    let yf = in_h as f32 / out_h as f32;
    let blur_size = sigma * ((xf * yf - 1.0) / 3.0).sqrt();
    let gaussian = if out_w < in_w || out_h < in_h { gauss_blur(input, in_w, in_h, blur_size) } else { input.to_vec() };
    let mut out = vec![0.0f32; out_w * out_h];
    crate::parx::chunks_mut_enum(&mut out[..], out_w, |j, row_out| {
        if j >= out_h {
            return;
        }
        for (i, o) in row_out[..out_w].iter_mut().enumerate() {
            *o = bilinear(&gaussian, in_w, in_h, xf * i as f32, yf * j as f32);
        }
    });
    out
}

/// `cubic` of `core/arithm.c`, the bicubic interpolation kernel the magnification uses.
fn cubic(p: [[f32; 4]; 4], x: f32, y: f32) -> f32 {
    let mut v = [0.0f32; 4];
    for (row, value) in v.iter_mut().enumerate() {
        let p0 = p[row][0];
        let p1 = p[row][1];
        let p2 = p[row][2];
        let p3 = p[row][3];
        *value = p1 + 0.5 * y * (p2 - p0 + y * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + y * (3.0 * (p1 - p2) + p3 - p0)));
    }
    v[1] + 0.5 * x * (v[2] - v[0] + x * (2.0 * v[0] - 5.0 * v[1] + 4.0 * v[2] - v[3] + x * (3.0 * (v[1] - v[2]) + v[3] - v[0])))
}

/// `magnify` of `core/arithm.c`: the plane resampled by a factor with the bicubic kernel above.
pub fn magnify(output: &mut [f32], input: &[f32], out_w: usize, out_h: usize, in_w: usize, in_h: usize, factor: f32) {
    let sample = |i: i64, j: i64| -> f32 {
        let i = i.clamp(0, in_w as i64 - 1) as usize;
        let j = j.clamp(0, in_h as i64 - 1) as usize;
        input[j * in_w + i]
    };
    crate::parx::chunks_mut_enum(&mut output[..], out_w, |j, row_out| {
        if j >= out_h {
            return;
        }
        for i in 0..out_w {
            let x = i as f32 / factor - 1.0;
            let y = j as f32 / factor - 1.0;
            let ix = x.floor() as i64;
            let iy = y.floor() as i64;
            let mut block = [[0.0f32; 4]; 4];
            for (jj, row) in block.iter_mut().enumerate() {
                for (ii, value) in row.iter_mut().enumerate() {
                    *value = sample(ix + ii as i64, iy + jj as i64);
                }
            }
            row_out[i] = cubic(block, x - ix as f32, y - iy as f32);
        }
    });
}

/// Writes `plane` over the layer `l` of an image that keeps the layers of a sample side by side.
fn lay_layer(out: &mut Img, plane: &[f32], l: usize) {
    let depth = out.depth;
    crate::parx::chunks_exact_mut_enum(&mut out.data[..], depth, |i, sample| sample[l] = plane[i]);
}

/// `utils::blur`: the Gaussian of [`gauss_blur`] on a plane.
fn blur(input: &Img, sigma: f32) -> Img {
    let mut out = Img::new(input.width, input.height, input.depth);
    for l in 0..input.depth {
        let plane: Vec<f32> = crate::parx::collect_range(input.width * input.height, |i| input.data[i * input.depth + l]);
        let blurred = gauss_blur(&plane, input.width, input.height, sigma);
        lay_layer(&mut out, &blurred, l);
    }
    out
}

/// `utils::upsample`: the plane magnified to the size of the next scale.
fn upsample(input: &Img, factor: f32, target_w: usize, target_h: usize) -> Img {
    let mut out = Img::new(target_w, target_h, input.depth);
    for l in 0..input.depth {
        let plane: Vec<f32> = crate::parx::collect_range(input.width * input.height, |i| input.data[i * input.depth + l]);
        let mut magnified = vec![0.0f32; target_w * target_h];
        magnify(&mut magnified, &plane, target_w, target_h, input.width, input.height, factor);
        lay_layer(&mut out, &magnified, l);
    }
    out
}

/// `gaussian_downsample` of `estimate_kernel.hpp`: the Gaussian shrink of every channel.
fn gaussian_downsample(input: &Img, factor: f32, sigma: f32) -> Img {
    if factor == 1.0 {
        return input.clone();
    }
    let out_w = (input.width as f32 / factor).ceil() as usize;
    let out_h = (input.height as f32 / factor).ceil() as usize;
    let mut out = Img::new(out_w, out_h, input.depth);
    for l in 0..input.depth {
        let plane: Vec<f32> = crate::parx::collect_range(input.width * input.height, |i| input.data[i * input.depth + l]);
        let shrunk = shrink(&plane, out_w, out_h, input.width, input.height, factor, sigma);
        lay_layer(&mut out, &shrunk, l);
    }
    out
}

/// The options of the l0 estimator, one field for one member of `estk_data` of the reference,
/// with the values `reset_conv_args` gives them.
#[derive(Clone, Debug, PartialEq)]
pub struct BlindL0Options {
    /// `args->ks`: the side of the kernel, odd.
    pub kernel_size: usize,
    /// `args->lambda`: the weight of the l0 prior on the gradients of the sharp image.
    pub lambda: f32,
    /// `args->lambda_ratio`: how fast lambda decays at every outer iteration.
    pub lambda_ratio: f32,
    /// `args->lambda_min`: the floor of lambda.
    pub lambda_min: f32,
    /// `args->gamma`: the Tikhonov weight of the kernel estimation.
    pub gamma: f32,
    /// `args->iterations`: the outer iterations.
    pub iterations: usize,
    /// `args->multiscale`: whether the estimation walks the scales.
    pub multiscale: bool,
    /// `args->scalefactor`: the ratio between two scales.
    pub scalefactor: f32,
    /// `args->kernel_threshold_max`: values below this fraction of the maximum are dropped.
    pub kernel_threshold_max: f32,
    /// `args->remove_isolated`: whether the faint connected components are dropped.
    pub remove_isolated: bool,
    /// `args->better_kernel`: whether the iterative kernel estimation is used.
    pub better_kernel: bool,
    /// `args->upscaleblur`: the blur applied after a scale is upsampled.
    pub upscale_blur: f32,
    /// `args->downscaleblur`: the blur of the Gaussian shrink.
    pub downscale_blur: f32,
    /// `args->k_l1`: the l1 weight of the iterative kernel estimation.
    pub k_l1: f32,
}

impl Default for BlindL0Options {
    fn default() -> Self {
        Self {
            kernel_size: DEFAULT_KERNEL_SIZE,
            lambda: 1.0 / 3000.0,
            lambda_ratio: 1.0 / 1.1,
            lambda_min: 1e-3,
            gamma: 20.0,
            iterations: 3,
            multiscale: false,
            scalefactor: 0.5,
            kernel_threshold_max: 0.0,
            remove_isolated: false,
            better_kernel: true,
            upscale_blur: 0.0,
            downscale_blur: 1.6,
            k_l1: 0.5,
        }
    }
}

/// What the estimator reports about a run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlindReport {
    /// The side of the kernel that came back, which the reference keeps in `opts.ks`.
    pub kernel_size: usize,
    /// The lines the reference writes on the console while it runs.
    pub messages: Vec<String>,
}

/// The l0 sharp-image predictor of Algorithm 2 (`L0ImagePredictor`): the l0 gradient prior is
/// split into a field `g` that is hard thresholded and an image `u` that is solved in the
/// Fourier domain, `beta` growing until the split becomes the prior again.
struct L0ImagePredictor<'a> {
    plane: &'a RealPlane,
    fourier_v: &'a AlignedBuf,
    dtd: &'a [f32],
    width: usize,
    height: usize,
}

/// The transfers of the two forward differences and `|F(dx)|^2 + |F(dy)|^2`.
fn dtd(plane: &RealPlane) -> Vec<f32> {
    let mut dx = Img::new(3, 3, 1);
    dx.set(1, 1, 0, -1.0);
    dx.set(2, 1, 0, 1.0);
    let mut dy = Img::new(3, 3, 1);
    dy.set(1, 1, 0, -1.0);
    dy.set(1, 2, 0, 1.0);
    let dx_otf = psf2otf(plane, &dx);
    let dy_otf = psf2otf(plane, &dy);
    crate::parx::collect_range(dx_otf.len(), |i| norm(dx_otf[i]) + norm(dy_otf[i]))
}

/// The divergence of the forward differences of a plane that wraps around, those whose square is below
/// `threshold` taken as zero.
fn sparse_divergence(u: &[f32], w: usize, h: usize, threshold: f32, divergence: &mut [f32]) {
    const ROWS: usize = 16;
    let differences = |y: usize, gx: &mut [f32], gy: &mut [f32]| {
        let below = if y + 1 < h { y + 1 } else { 0 };
        let (row, next) = (&u[y * w..][..w], &u[below * w..][..w]);
        let right = row[1..].iter().chain(&row[..1]);
        for ((((gx, gy), cur), right), next) in gx.iter_mut().zip(gy).zip(row).zip(right).zip(next) {
            let (a, b) = (right - cur, next - cur);
            (*gx, *gy) = if a * a + b * b < threshold { (0.0, 0.0) } else { (a, b) };
        }
    };
    let lines = || [vec![0.0f32; w], vec![0.0f32; w], vec![0.0f32; w]];
    crate::parx::chunks_mut_enum_init(divergence, ROWS * w, lines, |part, rows, [gx, gy, above]| {
        let first = part * ROWS;
        differences(if first == 0 { h - 1 } else { first - 1 }, gx, above);
        for (y, row) in rows.chunks_exact_mut(w).enumerate() {
            differences(first + y, gx, gy);
            row[0] = gx[0] - gx[w - 1] + gy[0] - above[0];
            for (x, v) in row.iter_mut().enumerate().skip(1) {
                *v = gx[x] - gx[x - 1] + gy[x] - above[x];
            }
            std::mem::swap(gy, above);
        }
    });
}

impl L0ImagePredictor<'_> {
    /// One solve of the sharp image for a fixed kernel.
    fn solve(&self, u: &mut Img, kernel: &Img, lambda: f32, beta_init: f32, beta_rate: f32, beta_max: f32) {
        let (w, h) = (self.width, self.height);
        let n = w * h;
        let k_otf = psf2otf(self.plane, kernel);
        let ktf: Vec<C32> = crate::parx::collect_range(k_otf.len(), |i| cmul(conj(k_otf[i]), self.fourier_v[i]));
        let ktk: Vec<f32> = crate::parx::map_collect(&k_otf[..], |&c| norm(c));
        drop(k_otf);
        let mut divergence = vec![0.0f32; n];
        let mut work = self.plane.work();
        u.resize(w, h, 1);
        let mut beta = beta_init;
        while beta < beta_max {
            // `pow(g, 2)` with a constant exponent: the compiler makes it a product
            let threshold = lambda / beta;
            if w > 0 && h > 0 {
                sparse_divergence(&u.data, w, h, threshold, &mut divergence);
            }
            self.plane.filter(&divergence, &mut u.data, &mut work, |at, column| {
                let of = (self.plane.column(&ktf, at), self.plane.column(&ktk, at), self.plane.column(self.dtd, at));
                for (((v, ktf), ktk), dtd) in column.iter_mut().zip(of.0).zip(of.1).zip(of.2) {
                    let denom = ktk + beta * dtd;
                    *v = C32::new((ktf.re - beta * v.re) / denom, (ktf.im - beta * v.im) / denom);
                }
            });
            beta *= beta_rate;
        }
    }
}

/// The rows of an inverse transform the kernel is cropped from, once its origin is moved to the middle.
fn crop_rows(k: &Img, h: usize) -> Vec<usize> {
    let other = h - h.div_ceil(2);
    (0..k.height).map(|y| h / 2 - k.height / 2 + y).map(|y| if y < other { y + h.div_ceil(2) } else { y - other }).collect()
}

/// The kernel cropped from those rows, every sample by `of`.
fn crop_otf(k: &mut Img, solved: &[f32], w: usize, of: impl Fn(f32) -> f32) {
    let half = w.div_ceil(2);
    let (other, left) = (w - half, w / 2 - k.width / 2);
    for (y, row) in solved.chunks_exact(w).enumerate() {
        for x in 0..k.width {
            let at = left + x;
            k.set(x, y, 0, of(row[if at < other { at + half } else { at - other }]));
        }
    }
}

fn gradients(u: &Img) -> (Img, Img) {
    let mut gx = Img::new(u.width, u.height, 1);
    let mut gy = Img::new(u.width, u.height, 1);
    gx.gradientx(u);
    gy.gradienty(u);
    (gx, gy)
}

/// Algorithm 3 (`FourierKernelEstimator`): the kernel that best explains the ratio of the
/// gradients of the guess and of the blurry image, solved in the Fourier domain.
struct FourierKernelEstimator<'a> {
    plane: &'a RealPlane,
    kernel_size: usize,
    fourier_gvx: AlignedBuf,
    fourier_gvy: AlignedBuf,
}

impl<'a> FourierKernelEstimator<'a> {
    fn new(plane: &'a RealPlane, v: &Img, kernel_size: usize) -> Self {
        let (gx, gy) = gradients(v);
        Self { plane, kernel_size, fourier_gvx: plane.spectrum(&gx.data), fourier_gvy: plane.spectrum(&gy.data) }
    }

    fn solve(&self, k: &mut Img, u: &Img, opts: &BlindL0Options) {
        k.resize(self.kernel_size, self.kernel_size, 1);
        let (gux, guy) = gradients(u);
        let fy = self.plane.spectrum(&guy.data);
        let mut solved = vec![0.0f32; u.data.len()];
        self.plane.filter(&gux.data, &mut solved, &mut self.plane.work(), |at, column| {
            let of = (self.plane.column(&fy, at), self.plane.column(&self.fourier_gvx, at), self.plane.column(&self.fourier_gvy, at));
            for (((v, fy), gvx), gvy) in column.iter_mut().zip(of.0).zip(of.1).zip(of.2) {
                let (a, b) = (cmul(conj(*v), *gvx), cmul(conj(*fy), *gvy));
                let denom = norm(*v) + norm(*fy) + opts.gamma;
                *v = C32::new((a.re + b.re) / denom, (a.im + b.im) / denom);
            }
        });
        let rows: Vec<f32> = crop_rows(k, u.height).iter().flat_map(|y| &solved[y * u.width..][..u.width]).copied().collect();
        crop_otf(k, &rows, u.width, |v| v);
        crate::parx::each_mut(&mut k.data[..], |v| *v = max0(*v));
        if opts.kernel_threshold_max > 0.0 {
            let th = k.max() * opts.kernel_threshold_max;
            crate::parx::each_mut(&mut k.data[..], |v| {
                if *v < th {
                    *v = 0.0;
                }
            });
        }
        if opts.remove_isolated {
            remove_isolated_cc(k);
        }
        center_kernel(k);
        let sum = k.sum();
        if sum > 0.0 {
            crate::parx::each_mut(&mut k.data[..], |v| *v /= sum);
        }
    }
}

/// Algorithm 3 with the l1 proximal step (`IterativeFourierKernelEstimator`), the one the
/// default `better_kernel` selects; `use_filters` is always false, so the transform of `u`
/// alone is solved against the one of `v`.
struct IterativeFourierKernelEstimator<'a> {
    plane: &'a RealPlane,
    kernel_size: usize,
    dtd: &'a [f32],
    fourier_v: &'a AlignedBuf,
}

impl IterativeFourierKernelEstimator<'_> {
    fn solve(&self, k: &mut Img, u: &Img, opts: &BlindL0Options) {
        if k.width != self.kernel_size || k.height != self.kernel_size {
            k.resize(self.kernel_size, self.kernel_size, 1);
        }
        k.set_value((1.0f64 / (opts.kernel_size * opts.kernel_size) as f64) as f32);
        let fu = self.plane.spectrum(&u.data);
        let (w, h) = (u.width, u.height);
        let fu_fv: Vec<C32> = crate::parx::collect_range(fu.len(), |i| cmul(conj(fu[i]), self.fourier_v[i]));
        let fu_norm: Vec<f32> = crate::parx::map_collect(&fu[..], |&c| norm(c));
        let dtd_gamma: Vec<f32> = crate::parx::map_collect(self.dtd, |&d| d * opts.gamma);
        drop(fu);
        let to = crop_rows(k, h);
        let mut solved = vec![0.0f32; w * to.len()];
        let mut gamma = 1.0f32;
        while gamma < 1e3 {
            let (rows, from) = self.plane.kernel_rows((k.width, k.height), |x, y| k.at(x, y, 0));
            self.plane.filter_rows(&rows, &from, &mut solved, &to, |at, column| {
                let of = (self.plane.column(&fu_fv, at), self.plane.column(&fu_norm, at), self.plane.column(&dtd_gamma, at));
                for (((v, a), fu_norm), dtd_gamma) in column.iter_mut().zip(of.0).zip(of.1).zip(of.2) {
                    let denum = (fu_norm + gamma) + dtd_gamma;
                    *v = C32::new((a.re + gamma * v.re) / denum, (a.im + gamma * v.im) / denum);
                }
            });
            let l1 = opts.k_l1 / gamma;
            crop_otf(k, &solved, w, |v| max0(v - l1));
            gamma *= 2.0;
        }
        if opts.kernel_threshold_max > 0.0 {
            let th = k.max() * opts.kernel_threshold_max;
            crate::parx::each_mut(&mut k.data[..], |v| {
                if *v < th {
                    *v = 0.0;
                }
            });
        }
        if opts.remove_isolated {
            remove_isolated_cc(k);
        }
        center_kernel(k);
        let sum = k.sum();
        if f64::from(sum) > 1e-6 {
            crate::parx::each_mut(&mut k.data[..], |v| *v /= sum);
        } else {
            // a kernel that lost every sample becomes a delta in its centre
            k.set_value(0.0);
            k.set(k.width / 2, k.height / 2, 0, 1.0);
        }
    }
}

/// `edgetaper(out, in, kernel)` with its default single iteration, on a one channel plane.
pub(crate) fn edgetaper(input: &Img, kernel: &Img) -> Img {
    let mut out = input.clone();
    crate::deconvolution::edgetaper(&mut out.data, input.width, input.height, &kernel.data, kernel.width, 1);
    out
}

/// `fft::get_optimal_size_down`: the largest size under `size` that is built only from the
/// factors 2, 3, 5, 7, 11 and 13, which are the ones FFTW walks fast.
fn optimal_size_down(size: usize) -> usize {
    fn is_optimal(mut n: usize) -> bool {
        if n < 2 {
            return false;
        }
        for factor in [2, 3, 5, 7, 11, 13] {
            while n.is_multiple_of(factor) {
                n /= factor;
            }
        }
        n == 1
    }
    (1..=size).rev().find(|&n| is_optimal(n)).unwrap_or(size)
}

/// `preprocess_image`: the grey average of the channels, normalised between zero and one,
/// cropped to the size the transforms like and edge tapered.
fn preprocess_image(input: &Img, kernel_size: usize) -> Result<(Img, Vec<String>)> {
    let mut messages = Vec::new();
    let mut v = Img::new(input.width, input.height, 1);
    crate::parx::each_mut_enum(&mut v.data[..], |i, mean| {
        let mut sum = 0.0f32;
        for d in 0..input.depth {
            sum += input.data[i * input.depth + d];
        }
        *mean = sum / input.depth as f32;
    });
    let min = v.min();
    crate::parx::each_mut(&mut (v.data)[..], |value| {
        *value -= min;
    });
    let max = v.max();
    if max == 0.0 {
        messages.push("Error: zero input maximum".to_string());
        return Ok((v, messages));
    }
    crate::parx::each_mut(&mut (v.data)[..], |value| {
        *value /= max;
    });
    let copy = v.clone();
    let new_w = optimal_size_down(v.width);
    let new_h = optimal_size_down(v.height);
    let offset_x = (v.width - new_w) / 2;
    let offset_y = (v.height - new_h) / 2;
    let mut cropped = Img::new(new_w, new_h, 1);
    crate::parx::chunks_mut_enum(&mut cropped.data[..], new_w, |y, row| {
        row.iter_mut().enumerate().for_each(|(x, v)| *v = copy.at(x + offset_x, y + offset_y, 0));
    });
    if copy.width != new_w || copy.height != new_h {
        messages.push(format!("Blurry image cropped from {}x{} to {}x{}.", copy.width, copy.height, new_w, new_h));
    }
    v = cropped;
    if std::env::var_os("NOEDGETAPER").is_none() {
        let mut k = Img::new(kernel_size, kernel_size, 1);
        k.set_value((1.0f64 / (kernel_size * kernel_size) as f64) as f32);
        v = edgetaper(&v, &k);
    }
    Ok((v, messages))
}

/// The inner loop of Algorithm 1: the sharp image and the kernel are estimated in turn, lambda
/// decaying at every outer iteration.
fn l0_kernel_estimation(v: &Img, initial_u: &Img, opts: &mut BlindL0Options, messages: &mut Vec<String>) -> (Img, Img) {
    let (w, h) = (v.width, v.height);
    let plane = RealPlane::new(w, h);
    let fourier_v = plane.spectrum(&v.data);
    let dtd = dtd(&plane);
    let predictor = L0ImagePredictor { plane: &plane, fourier_v: &fourier_v, dtd: &dtd, width: w, height: h };
    let iterative = IterativeFourierKernelEstimator { plane: &plane, kernel_size: opts.kernel_size, dtd: &dtd, fourier_v: &fourier_v };
    let direct = (!opts.better_kernel).then(|| FourierKernelEstimator::new(&plane, v, opts.kernel_size));
    let estimate = |k: &mut Img, u: &Img, opts: &BlindL0Options| match &direct {
        Some(estimator) => estimator.solve(k, u, opts),
        None => iterative.solve(k, u, opts),
    };
    let mut u = initial_u.clone();
    // The reference makes sure lambda is not below its floor before the first solve.
    opts.lambda = if opts.lambda < opts.lambda_min { opts.lambda_min } else { opts.lambda };
    let mut k = Img::new(opts.kernel_size, opts.kernel_size, 1);
    estimate(&mut k, &u, opts);
    for i in 0..opts.iterations {
        messages.push(format!("Iteration {}/{}: lambda={:.6}", i + 1, opts.iterations, opts.lambda));
        let beta_init = 2.0 * opts.lambda;
        let beta_rate = 2.0;
        u = v.clone();
        predictor.solve(&mut u, &k, opts.lambda, beta_init, beta_rate, 1e5);
        estimate(&mut k, &u, opts);
        let next = opts.lambda * opts.lambda_ratio;
        opts.lambda = if next < opts.lambda_min { opts.lambda_min } else { next };
    }
    (k, u)
}

/// Algorithm 1 over the scales: the blurry image is shrunk until the kernel no longer fits, then
/// the estimation climbs back to the finest scale, the sharp image of a scale seeding the next.
fn multiscale_l0_kernel_estimation(v: &Img, opts: &mut BlindL0Options, messages: &mut Vec<String>) -> (Img, Img) {
    messages.push("Multiscale kernel estimation...".to_string());
    let mut scales: Vec<Img> = Vec::new();
    let mut kernel_sizes: Vec<usize> = Vec::new();
    let mut kernel_size = opts.kernel_size;
    let mut current = v.clone();
    loop {
        scales.push(current.clone());
        kernel_sizes.push(kernel_size);
        current = gaussian_downsample(&current, 1.0 / opts.scalefactor, opts.downscale_blur);
        let scaled = (kernel_size as f32 * opts.scalefactor) as usize;
        kernel_size = scaled + (scaled + 1) % 2;
        if !(current.width > 1 && current.height > 1 && kernel_size >= 3) {
            break;
        }
    }
    let count = scales.len();
    let mut u = scales[count - 1].clone();
    let mut k = Img::new(kernel_sizes[count - 1], kernel_sizes[count - 1], 1);
    for s in (0..count).rev() {
        let scale = &scales[s];
        messages.push(format!("Estimation at scale {}x{}, kernel size={}", scale.width, scale.height, kernel_sizes[s]));
        opts.kernel_size = kernel_sizes[s];
        let (estimated, sharp) = l0_kernel_estimation(scale, &u, opts, messages);
        k = estimated;
        u = sharp;
        if s > 0 {
            let next = &scales[s - 1];
            u = upsample(&u, 1.0 / opts.scalefactor, next.width, next.height);
            if opts.upscale_blur > 0.0 {
                u = blur(&u, opts.upscale_blur);
            }
        }
    }
    (k, u)
}

/// the engine's l0 blind PSF estimation (`makepsf blind -l0`, and the estimator `rl`, `sb` and
/// `wiener` fall back on when no PSF is loaded).
///
/// `planes` holds the channel planes of the frame one after the other, as
/// [`astrot_core::Image`] does. The kernel comes back normalised to unit sum at the side the
/// options asked for, together with the messages the reference prints while it works.
pub fn estimate_kernel_l0(
    planes: &[f32],
    width: usize,
    height: usize,
    channels: usize,
    opts: &BlindL0Options,
) -> Result<(Vec<f32>, BlindReport)> {
    if width == 0 || height == 0 || channels == 0 {
        return Err(Error::param("blind_psf", "the image is empty"));
    }
    if planes.len() != width * height * channels {
        return Err(Error::param("blind_psf", "the planes do not match the image size"));
    }
    if opts.kernel_size < 3 || opts.kernel_size.is_multiple_of(2) {
        return Err(Error::param("blind_psf", "the kernel size must be odd and at least 3"));
    }
    if opts.kernel_size > width.min(height) {
        return Err(Error::param("blind_psf", "the kernel is larger than the image"));
    }
    // `img_t<float> v(rx, ry, nchans, fdata)`: the planes of the frame handed over as they are,
    // although `img_t` reads its channels interleaved (so a colour frame is mixed as the
    // reference mixes it)
    let interleaved = Img { width, height, depth: channels, data: planes.to_vec() };
    let (prepared, mut messages) = preprocess_image(&interleaved, opts.kernel_size)?;
    if prepared.max() == 0.0 {
        let mut report = BlindReport { kernel_size: opts.kernel_size, messages };
        report.messages.push("the image is flat: the kernel estimation has nothing to work on".to_string());
        let kernel = vec![0.0; opts.kernel_size * opts.kernel_size];
        return Ok((kernel, report));
    }
    let mut options = opts.clone();
    let (kernel, _sharp) = if options.multiscale {
        multiscale_l0_kernel_estimation(&prepared, &mut options, &mut messages)
    } else {
        l0_kernel_estimation(&prepared, &prepared, &mut options, &mut messages)
    };
    Ok((kernel.data, BlindReport { kernel_size: kernel.width, messages }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn star_field(width: usize, height: usize) -> Vec<f32> {
        let mut data = vec![0.02f32; width * height];
        for (cx, cy) in [(30.0f32, 34.0), (78.0, 26.0), (52.0, 66.0), (96.0, 88.0), (24.0, 92.0)] {
            for y in 0..height {
                for x in 0..width {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    data[y * width + x] += 0.85 * (-(dx * dx + dy * dy) / (2.0 * 1.1 * 1.1)).exp();
                }
            }
        }
        for (i, v) in data.iter_mut().enumerate() {
            // a deterministic pattern so that the gradients are not all aligned
            let noise = ((i * 2654435761) % 1000) as f32 / 1000.0;
            *v += 0.01 * noise;
        }
        data
    }

    fn gaussian_kernel(size: usize, sigma: f32) -> Vec<f32> {
        let c = (size as f32 - 1.0) / 2.0;
        let mut k: Vec<f32> = (0..size * size)
            .map(|i| {
                let (x, y) = ((i % size) as f32, (i / size) as f32);
                (-((x - c).powi(2) + (y - c).powi(2)) / (2.0 * sigma * sigma)).exp()
            })
            .collect();
        let sum: f32 = k.iter().sum();
        for v in k.iter_mut() {
            *v /= sum;
        }
        k
    }

    fn convolve_circular(image: &[f32], w: usize, h: usize, kernel: &[f32], ks: usize) -> Vec<f32> {
        let c = (ks / 2) as i64;
        let mut out = vec![0.0f32; w * h];
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let mut sum = 0.0f32;
                for ky in 0..ks as i64 {
                    for kx in 0..ks as i64 {
                        let sx = (x + kx - c).rem_euclid(w as i64) as usize;
                        let sy = (y + ky - c).rem_euclid(h as i64) as usize;
                        sum += kernel[(ky * ks as i64 + kx) as usize] * image[sy * w + sx];
                    }
                }
                out[y as usize * w + x as usize] = sum;
            }
        }
        out
    }

    #[test]
    fn the_planes_are_read_channel_first() {
        let mut img = Img::new(3, 2, 2);
        img.set(1, 1, 1, 5.0);
        assert_eq!(img.data[9], 5.0);
        assert_eq!(img.at(1, 1, 1), 5.0);
        assert_eq!(img.at(1, 1, 0), 0.0);
    }

    #[test]
    fn a_kernel_close_packed_on_the_origin_has_a_flat_transform() {
        // A delta at the centre of a 3x3 kernel lands on (0, 0) once close-packed, so its
        // transform is one everywhere: the property psf2otf relies on.
        let mut delta = Img::new(3, 3, 1);
        delta.set(1, 1, 0, 1.0);
        let plane = RealPlane::new(16, 12);
        let otf = psf2otf(&plane, &delta);
        for v in (0..plane.columns()).flat_map(|x| plane.column(&otf, x)) {
            assert!((v.re - 1.0).abs() < 1e-9 && v.im.abs() < 1e-9, "{v:?}");
        }
    }

    #[test]
    fn the_circular_divergence_is_the_adjoint_of_the_gradient() {
        // <grad u, g> = -<u, div g> for the circular operators: the identity the split of the
        // l0 prior relies on when it moves the term between the two subproblems.
        let mut u = Img::new(8, 6, 1);
        for (i, v) in u.data.iter_mut().enumerate() {
            *v = (i as f32 * 0.37).sin();
        }
        let mut gx = Img::new(8, 6, 1);
        let mut gy = Img::new(8, 6, 1);
        for (i, v) in gx.data.iter_mut().enumerate() {
            *v = (i as f32 * 0.11).cos();
        }
        for (i, v) in gy.data.iter_mut().enumerate() {
            *v = (i as f32 * 0.07).sin();
        }
        let (ux, uy) = circular_gradients(&u);
        let left: f32 =
            ux.data.iter().zip(&gx.data).map(|(a, b)| a * b).sum::<f32>() + uy.data.iter().zip(&gy.data).map(|(a, b)| a * b).sum::<f32>();
        let divergence = circular_divergence(&gx, &gy);
        let right: f32 = -u.data.iter().zip(&divergence.data).map(|(a, b)| a * b).sum::<f32>();
        assert!((left - right).abs() < 1e-4, "{left} vs {right}");
    }

    #[test]
    fn a_kernel_shifted_off_centre_is_brought_back() {
        let mut k = Img::new(9, 9, 1);
        k.set(6, 3, 0, 1.0);
        center_kernel(&mut k);
        assert_eq!(k.at(4, 4, 0), 1.0);
        assert_eq!(k.sum(), 1.0);
    }

    #[test]
    fn the_specks_are_removed_and_the_components_kept() {
        let mut k = Img::new(11, 11, 1);
        for y in 3..8 {
            for x in 3..8 {
                k.set(x, y, 0, 1.0);
            }
        }
        k.set(0, 0, 0, 0.02);
        k.set(10, 10, 0, 0.01);
        remove_isolated_cc(&mut k);
        // The normalisation happens before the components are dropped, so the block keeps
        // 25/25.03 of the total: the specks are gone and what is left is under one.
        let kept: f32 = k.data.iter().sum();
        assert!((kept - 25.0 / 25.03).abs() < 1e-4, "the block keeps its share, got {kept}");
        assert_eq!(k.at(0, 0, 0), 0.0);
        assert_eq!(k.at(10, 10, 0), 0.0);
        assert!(k.at(5, 5, 0) > 0.0);
    }

    #[test]
    fn the_optimal_size_follows_the_reference_table() {
        // 1024 is optimal, 1000 = 8*125 is too, 999 = 27*37 is not: the previous factorable
        // size is 996? no, 990 = 2*3^2*5*11 is; the loop returns 990 for 999.
        assert_eq!(optimal_size_down(1024), 1024);
        assert_eq!(optimal_size_down(1000), 1000);
        assert_eq!(optimal_size_down(999), 990);
        assert!(optimal_size_down(97) <= 97);
    }

    #[test]
    fn the_preprocessing_normalises_the_frame() {
        let w = 64;
        let h = 48;
        let mut planes = vec![0.0f32; w * h];
        for (i, v) in planes.iter_mut().enumerate() {
            *v = 0.3 + (i as f32 * 0.01).sin();
        }
        let image = Img::new(w, h, 1);
        let mut interleaved = image;
        interleaved.data.copy_from_slice(&planes);
        let (prepared, messages) = preprocess_image(&interleaved, 15).unwrap_or_else(|e| panic!("{e}"));
        // The edge taper blends the borders with a blurred copy, so the extremes of the
        // normalised frame stay inside [0, 1] without necessarily touching them any more.
        assert!(prepared.min() >= -1e-6, "min {}", prepared.min());
        assert!(prepared.max() <= 1.0 + 1e-6, "max {}", prepared.max());
        assert!(prepared.max() - prepared.min() > 0.9, "the frame keeps its range");
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn a_black_frame_is_reported_and_not_estimated() {
        // `img_t::min` and `max` fold from zero: only a black frame has a zero maximum
        let w = 32;
        let h = 32;
        let planes = vec![0.0f32; w * h];
        let (kernel, report) = estimate_kernel_l0(&planes, w, h, 1, &BlindL0Options::default()).unwrap();
        assert_eq!(kernel.len(), 15 * 15);
        assert!(kernel.iter().all(|&v| v == 0.0));
        assert!(report.messages.iter().any(|m| m.contains("zero input maximum")), "{:?}", report.messages);
    }

    #[test]
    fn an_even_kernel_is_refused() {
        let planes = vec![0.5f32; 32 * 32];
        let opts = BlindL0Options { kernel_size: 16, ..BlindL0Options::default() };
        let err = estimate_kernel_l0(&planes, 32, 32, 1, &opts).unwrap_err();
        assert!(err.to_string().contains("odd"), "{err}");
    }

    #[test]
    fn the_estimator_recovers_a_gaussian_kernel() {
        let (w, h) = (96usize, 96usize);
        let sharp = star_field(w, h);
        let truth = gaussian_kernel(11, 1.6);
        let blurry = convolve_circular(&sharp, w, h, &truth, 11);
        let opts = BlindL0Options { kernel_size: 11, iterations: 3, ..BlindL0Options::default() };
        let (kernel, report) = estimate_kernel_l0(&blurry, w, h, 1, &opts).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(kernel.len(), 11 * 11);
        let sum: f32 = kernel.iter().sum();
        assert!((sum - 1.0).abs() < 1e-4, "the kernel is normalised, sum {sum}");
        assert!(kernel.iter().all(|&v| v >= 0.0));
        // the estimated kernel peaks in the middle and holds most of its weight there
        let peak = kernel.iter().cloned().fold(0.0f32, f32::max);
        let peak_index = kernel.iter().position(|&v| v == peak).unwrap();
        let (px, py) = ((peak_index % 11) as i32, (peak_index / 11) as i32);
        assert!((px - 5).abs() <= 1 && (py - 5).abs() <= 1, "peak at {px},{py}");
        // its spread is in the neighbourhood of the one of the kernel the frame was blurred with
        let centroid = |k: &[f32]| {
            let mut sx = 0.0f32;
            let mut sy = 0.0f32;
            for (i, &v) in k.iter().enumerate() {
                sx += v * (i % 11) as f32;
                sy += v * (i / 11) as f32;
            }
            (sx, sy)
        };
        let (mut sx, mut sy) = centroid(&kernel);
        let total: f32 = kernel.iter().sum();
        sx /= total;
        sy /= total;
        let variance: f32 = kernel
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let dx = (i % 11) as f32 - sx;
                let dy = (i / 11) as f32 - sy;
                v * (dx * dx + dy * dy)
            })
            .sum::<f32>()
            / total;
        let sigma = (variance / 2.0).sqrt();
        assert!(sigma > 0.5 && sigma < 4.0, "the estimated sigma is {sigma}");
        assert!(report.messages.iter().any(|m| m.starts_with("Iteration 3/3")), "{:?}", report.messages);
    }

    #[test]
    fn the_multiscale_estimation_walks_the_scales() {
        let (w, h) = (64usize, 64usize);
        let sharp = star_field(w, h);
        let truth = gaussian_kernel(9, 1.4);
        let blurry = convolve_circular(&sharp, w, h, &truth, 9);
        let opts = BlindL0Options { kernel_size: 9, iterations: 1, multiscale: true, ..BlindL0Options::default() };
        let (kernel, report) = estimate_kernel_l0(&blurry, w, h, 1, &opts).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(kernel.len(), 9 * 9);
        assert!((kernel.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        let scales = report.messages.iter().filter(|m| m.starts_with("Estimation at scale")).count();
        assert!(scales >= 2, "the estimation walks at least two scales: {:?}", report.messages);
        assert!(report.messages.iter().any(|m| m == "Multiscale kernel estimation..."));
    }

    #[test]
    fn the_gaussian_shrink_halves_the_plane() {
        let w = 32;
        let h = 24;
        let plane: Vec<f32> = (0..w * h).map(|i| (i as f32 * 0.1).sin()).collect();
        let shrunk = shrink(&plane, 16, 12, w, h, 2.0, 1.6);
        assert_eq!(shrunk.len(), 16 * 12);
        assert!(shrunk.iter().all(|v| v.is_finite()));
        let mean_in: f32 = plane.iter().sum::<f32>() / plane.len() as f32;
        let mean_out: f32 = shrunk.iter().sum::<f32>() / shrunk.len() as f32;
        assert!((mean_in - mean_out).abs() < 0.15, "{mean_in} vs {mean_out}");
    }

    #[test]
    fn the_magnification_interpolates_the_plane() {
        let mut plane = vec![0.0f32; 8 * 8];
        plane[3 * 8 + 3] = 1.0;
        let mut out = vec![0.0f32; 16 * 16];
        magnify(&mut out, &plane, 16, 16, 8, 8, 2.0);
        let peak = out.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak > 0.2, "the spot survives the magnification, peak {peak}");
        assert!(out.iter().all(|v| v.is_finite()));
    }
}
