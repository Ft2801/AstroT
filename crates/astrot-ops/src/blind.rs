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
// The kernel estimator is the l0 descent method of Jeremy Anger, Gabriele
// Facciolo and Mauricio Delbracio, "Efficient Blind Deblurring under High Noise
// Levels", as distributed with the engine (filters/deconvolution/estimate_kernel.hpp
// and the helpers of utils.hpp, fft.hpp and edgetaper.hpp) under the MIT licence.
// The C++ sources carry: Copyright (c) 2018 Jeremy Anger, Gabriele Facciolo,
// Mauricio Delbracio.  Ported to Rust and modified for AstroT in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};

use crate::fft::{self, Complex};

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

    /// `img_t::max`.
    pub fn max(&self) -> f32 {
        self.data.iter().copied().fold(f32::NEG_INFINITY, f32::max)
    }

    /// `img_t::min`.
    pub fn min(&self) -> f32 {
        self.data.iter().copied().fold(f32::INFINITY, f32::min)
    }

    /// `img_t::sum`.
    pub fn sum(&self) -> f32 {
        self.data.iter().copied().sum()
    }

    /// `img_t::padcirc`: the kernel is written into the plane as if its centre sat on the
    /// origin, so the quadrants that would fall outside wrap around into the far corners.
    pub fn padcirc(&mut self, kernel: &Img) {
        self.set_value(0.0);
        let half_w = kernel.width / 2;
        let half_h = kernel.height / 2;
        for d in 0..self.depth {
            let source = if kernel.depth == self.depth { d } else { 0 };
            for y in 0..half_h {
                for x in 0..half_w {
                    self.set(self.width - half_w + x, self.height - half_h + y, d, kernel.at(x, y, source));
                }
            }
            for y in 0..half_h {
                for x in half_w..kernel.width {
                    self.set(x - half_w, self.height - half_h + y, d, kernel.at(x, y, source));
                }
            }
            for y in half_h..kernel.height {
                for x in 0..half_w {
                    self.set(self.width - half_w + x, y - half_h, d, kernel.at(x, y, source));
                }
            }
            for y in half_h..kernel.height {
                for x in half_w..kernel.width {
                    self.set(x - half_w, y - half_h, d, kernel.at(x, y, source));
                }
            }
        }
    }

    /// `img_t::gradientx`: the forward difference along the rows, zero on the last column.
    pub fn gradientx(&mut self, u: &Img) {
        for l in 0..self.depth {
            for y in 0..self.height {
                for x in 0..self.width.saturating_sub(1) {
                    self.set(x, y, l, u.at(x + 1, y, l) - u.at(x, y, l));
                }
                if self.width > 0 {
                    self.set(self.width - 1, y, l, 0.0);
                }
            }
        }
    }

    /// `img_t::gradienty`: the forward difference along the columns, zero on the last row.
    pub fn gradienty(&mut self, u: &Img) {
        for l in 0..self.depth {
            for y in 0..self.height {
                for x in 0..self.width {
                    let v = if y < self.height.saturating_sub(1) { u.at(x, y + 1, l) - u.at(x, y, l) } else { 0.0 };
                    self.set(x, y, l, v);
                }
            }
        }
    }
}

/// A complex plane, the `img_t<std::complex<T>>` of the reference.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CImg {
    pub width: usize,
    pub height: usize,
    pub depth: usize,
    pub data: Vec<Complex>,
}

impl CImg {
    /// A complex plane of the given size, zero everywhere.
    pub fn new(width: usize, height: usize, depth: usize) -> Self {
        Self { width, height, depth, data: vec![Complex::default(); width * height * depth] }
    }
}

/// The forward transform of one channel plane, with no scaling: the `fft::c2c` of the
/// reference, which is what `fft::r2c` also walks once the real plane has been made complex.
fn forward(img: &Img) -> CImg {
    let mut out = CImg::new(img.width, img.height, img.depth);
    let n = img.width * img.height;
    for l in 0..img.depth {
        let mut plane: Vec<Complex> = crate::parx::collect_range(n, |i| Complex::new(f64::from(img.data[i * img.depth + l]), 0.0));
        fft::fft2(&mut plane, img.width, img.height);
        for (i, v) in plane.into_iter().enumerate() {
            out.data[i * img.depth + l] = v;
        }
    }
    out
}

/// The inverse transform of one channel plane of a complex image, divided by its number of
/// samples: the `ifft::c2c` of the reference.
fn backward(freq: &CImg) -> CImg {
    let mut out = freq.clone();
    let n = freq.width * freq.height;
    for l in 0..freq.depth {
        let mut plane: Vec<Complex> = crate::parx::collect_range(n, |i| freq.data[i * freq.depth + l]);
        fft::ifft2(&mut plane, freq.width, freq.height);
        for (i, v) in plane.into_iter().enumerate() {
            out.data[i * freq.depth + l] = v;
        }
    }
    out
}

/// The real part of the inverse transform: the `ifft::c2r` of the reference.
fn backward_real(freq: &CImg) -> Img {
    let done = backward(freq);
    let mut out = Img::new(done.width, done.height, done.depth);
    crate::parx::each_mut_zip(&mut (out.data)[..], &(done.data)[..], |dst, src| {
        *dst = src.re as f32;
    });
    out
}

/// `fft::psf2otf`: the kernel close-packed into a plane of the requested size and transformed.
pub(crate) fn psf2otf(kernel: &Img, width: usize, height: usize) -> CImg {
    let mut plane = Img::new(width, height, 1);
    plane.padcirc(kernel);
    forward(&plane)
}

/// `fft::shift`: the quadrants are swapped so the origin of the transform lands in the middle.
fn shift(input: &Img) -> Img {
    let mut out = Img::new(input.width, input.height, input.depth);
    let half_w = input.width.div_ceil(2);
    let half_h = input.height.div_ceil(2);
    let other_w = input.width - half_w;
    let other_h = input.height - half_h;
    for l in 0..input.depth {
        for y in 0..half_h {
            for x in 0..other_w {
                out.set(x, y + other_h, l, input.at(x + half_w, y, l));
            }
        }
        for y in 0..half_h {
            for x in 0..half_w {
                out.set(x + other_w, y + other_h, l, input.at(x, y, l));
            }
        }
        for y in 0..other_h {
            for x in 0..other_w {
                out.set(x, y, l, input.at(x + half_w, y + half_h, l));
            }
        }
        for y in 0..other_h {
            for x in 0..half_w {
                out.set(x + other_w, y, l, input.at(x, y + half_h, l));
            }
        }
    }
    out
}

/// `utils::circular_gradients`: the forward differences of a plane that wraps around.
fn circular_gradients(input: &Img) -> (Img, Img) {
    let mut gx = Img::new(input.width, input.height, input.depth);
    let mut gy = Img::new(input.width, input.height, input.depth);
    for l in 0..input.depth {
        for y in 0..input.height {
            for x in 0..input.width {
                gx.set(x, y, l, input.at((x + 1) % input.width, y, l) - input.at(x, y, l));
                gy.set(x, y, l, input.at(x, (y + 1) % input.height, l) - input.at(x, y, l));
            }
        }
    }
    (gx, gy)
}

/// `utils::circular_divergence`: the adjoint of [`circular_gradients`].
fn circular_divergence(gx: &Img, gy: &Img) -> Img {
    let mut out = Img::new(gx.width, gx.height, gx.depth);
    for l in 0..gx.depth {
        for y in 0..gx.height {
            for x in 0..gx.width {
                let prev_x = (x + gx.width - 1) % gx.width;
                let prev_y = (y + gx.height - 1) % gx.height;
                let v = gx.at(x, y, l) - gx.at(prev_x, y, l) + gy.at(x, y, l) - gy.at(x, prev_y, l);
                out.set(x, y, l, v);
            }
        }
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
    let mut dx = 0.0f64;
    let mut dy = 0.0f64;
    for y in 0..kernel.height {
        for x in 0..kernel.width {
            dx += f64::from(kernel.at(x, y, 0)) * x as f64;
            dy += f64::from(kernel.at(x, y, 0)) * y as f64;
        }
    }
    let shift_x = (dx / f64::from(sum)).round() as i64;
    let shift_y = (dy / f64::from(sum)).round() as i64;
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
    let mut sum = 0.0f64;
    crate::parx::simd(|| {
        for j in 0..height {
            for i in 0..width {
                let dx = if i < width / 2 { i as f64 } else { i as f64 - width as f64 };
                let dy = if j < height / 2 { j as f64 } else { j as f64 - height as f64 };
                let r = (dx * dx + dy * dy).sqrt();
                let v = alpha * (-r * r * inverse_sigma_squared).exp();
                kernel[j * width + i] = v;
                sum += v;
            }
        }
    });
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
    crate::parx::chunks_mut_enum(&mut (out)[..], out_w, |j, row_out| {
        if j >= out_h {
            return;
        }
        crate::parx::each_mut_enum(&mut row_out[..out_w], |i, o| {
            *o = bilinear(&gaussian, in_w, in_h, xf * i as f32, yf * j as f32);
        });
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
    crate::parx::chunks_mut_enum(&mut (output)[..], out_w, |j, row_out| {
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
                crate::parx::each_mut_enum(&mut (row)[..], |ii, value| {
                    *value = sample(ix + ii as i64, iy + jj as i64);
                });
            }
            row_out[i] = cubic(block, x - ix as f32, y - iy as f32);
        }
    });
}

/// `utils::blur`: the Gaussian of [`gauss_blur`] on a plane.
fn blur(input: &Img, sigma: f32) -> Img {
    let mut out = Img::new(input.width, input.height, input.depth);
    for l in 0..input.depth {
        let plane: Vec<f32> = crate::parx::collect_range(input.width * input.height, |i| input.data[i * input.depth + l]);
        let blurred = gauss_blur(&plane, input.width, input.height, sigma);
        for (i, v) in blurred.into_iter().enumerate() {
            out.data[i * input.depth + l] = v;
        }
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
        for (i, v) in magnified.into_iter().enumerate() {
            out.data[i * input.depth + l] = v;
        }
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
        for (i, v) in shrunk.into_iter().enumerate() {
            out.data[i * input.depth + l] = v;
        }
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
struct L0ImagePredictor {
    fourier_v: CImg,
    dtd: Img,
    width: usize,
    height: usize,
}

impl L0ImagePredictor {
    /// Precomputes the transform of the blurry image and `|F(dx)|^2 + |F(dy)|^2`.
    fn new(v: &Img) -> Self {
        let fourier_v = forward(v);
        let mut dx = Img::new(3, 3, 1);
        dx.set(1, 1, 0, -1.0);
        dx.set(2, 1, 0, 1.0);
        let mut dy = Img::new(3, 3, 1);
        dy.set(1, 1, 0, -1.0);
        dy.set(1, 2, 0, 1.0);
        let dx_otf = psf2otf(&dx, v.width, v.height);
        let dy_otf = psf2otf(&dy, v.width, v.height);
        let mut dtd = Img::new(v.width, v.height, 1);
        for i in 0..dtd.data.len() {
            dtd.data[i] = (dx_otf.data[i].norm_sq() + dy_otf.data[i].norm_sq()) as f32;
        }
        Self { fourier_v, dtd, width: v.width, height: v.height }
    }

    /// One solve of the sharp image for a fixed kernel.
    fn solve(&self, u: &mut Img, kernel: &Img, lambda: f32, beta_init: f32, beta_rate: f32, beta_max: f32) {
        let k_otf = psf2otf(kernel, self.width, self.height);
        let mut ktf = CImg::new(self.width, self.height, 1);
        let mut ktk = Img::new(self.width, self.height, 1);
        for i in 0..ktf.data.len() {
            ktf.data[i] = k_otf.data[i].conj() * self.fourier_v.data[i];
            ktk.data[i] = k_otf.data[i].norm_sq() as f32;
        }
        let mut beta = beta_init;
        while beta < beta_max {
            let (mut gx, mut gy) = circular_gradients(u);
            for i in 0..gx.data.len() {
                let n = gx.data[i] * gx.data[i] + gy.data[i] * gy.data[i];
                if n < lambda / beta {
                    gx.data[i] = 0.0;
                    gy.data[i] = 0.0;
                }
            }
            let divergence = circular_divergence(&gx, &gy);
            let adjoint = forward(&divergence);
            let mut solved = CImg::new(self.width, self.height, 1);
            for i in 0..solved.data.len() {
                let numerator = ktf.data[i] - adjoint.data[i] * f64::from(beta);
                let denominator = f64::from(ktk.data[i]) + f64::from(beta) * f64::from(self.dtd.data[i]);
                solved.data[i] = numerator * (1.0 / denominator);
            }
            *u = backward_real(&solved);
            beta *= beta_rate;
        }
    }
}

/// Algorithm 3 (`FourierKernelEstimator`): the kernel that best explains the ratio of the
/// gradients of the guess and of the blurry image, solved in the Fourier domain.
struct FourierKernelEstimator {
    kernel_size: usize,
    fourier_gvx: CImg,
    fourier_gvy: CImg,
}

impl FourierKernelEstimator {
    fn new(v: &Img, kernel_size: usize) -> Self {
        let mut gx = Img::new(v.width, v.height, 1);
        let mut gy = Img::new(v.width, v.height, 1);
        gx.gradientx(v);
        gy.gradienty(v);
        Self { kernel_size, fourier_gvx: forward(&gx), fourier_gvy: forward(&gy) }
    }

    fn solve(&self, k: &mut Img, u: &Img, opts: &BlindL0Options) {
        k.resize(self.kernel_size, self.kernel_size, 1);
        let mut gux = Img::new(u.width, u.height, 1);
        let mut guy = Img::new(u.width, u.height, 1);
        gux.gradientx(u);
        guy.gradienty(u);
        let fourier_gux = forward(&gux);
        let fourier_guy = forward(&guy);
        let mut solved = CImg::new(u.width, u.height, 1);
        for i in 0..solved.data.len() {
            let numerator = fourier_gux.data[i].conj() * self.fourier_gvx.data[i] + fourier_guy.data[i].conj() * self.fourier_gvy.data[i];
            let denominator = fourier_gux.data[i].norm_sq() + fourier_guy.data[i].norm_sq() + f64::from(opts.gamma);
            solved.data[i] = numerator * (1.0 / denominator);
        }
        let otf = shift(&backward_real(&solved));
        let left = otf.width / 2 - k.width / 2;
        let top = otf.height / 2 - k.height / 2;
        for y in 0..k.height {
            for x in 0..k.width {
                k.set(x, y, 0, otf.at(left + x, top + y, 0));
            }
        }
        self.finish(k, opts);
    }

    /// The tail both kernel estimators share: positivity, the threshold, the components, the
    /// centring and the normalisation.
    fn finish(&self, k: &mut Img, opts: &BlindL0Options) {
        crate::parx::each_mut(&mut (k.data)[..], |v| {
            *v = v.max(0.0);
        });
        if opts.kernel_threshold_max > 0.0 {
            let threshold = k.max() * opts.kernel_threshold_max;
            crate::parx::each_mut(&mut (k.data)[..], |v| {
                if *v < threshold {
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
            crate::parx::each_mut(&mut (k.data)[..], |v| {
                *v /= sum;
            });
        }
    }
}

/// Algorithm 3 with the l1 proximal step (`IterativeFourierKernelEstimator`), the one the
/// default `better_kernel` selects.
struct IterativeFourierKernelEstimator {
    kernel_size: usize,
    dtd: Img,
    fourier_v: CImg,
}

impl IterativeFourierKernelEstimator {
    fn new(v: &Img, kernel_size: usize) -> Self {
        let mut dx = Img::new(3, 3, 1);
        dx.set(1, 1, 0, -1.0);
        dx.set(2, 1, 0, 1.0);
        let mut dy = Img::new(3, 3, 1);
        dy.set(1, 1, 0, -1.0);
        dy.set(1, 2, 0, 1.0);
        let dx_otf = psf2otf(&dx, v.width, v.height);
        let dy_otf = psf2otf(&dy, v.width, v.height);
        let mut dtd = Img::new(v.width, v.height, 1);
        for i in 0..dtd.data.len() {
            dtd.data[i] = (dx_otf.data[i].norm_sq() + dy_otf.data[i].norm_sq()) as f32;
        }
        // The gradients of `v` are not read by `solve`, which uses the transform of `u` alone (see
        // the note there), so the estimator keeps only what it reads.
        Self { kernel_size, dtd, fourier_v: forward(v) }
    }

    fn solve(&self, k: &mut Img, u: &Img, opts: &BlindL0Options) {
        if k.width != self.kernel_size || k.height != self.kernel_size {
            k.resize(self.kernel_size, self.kernel_size, 1);
        }
        k.set_value(1.0 / (opts.kernel_size * opts.kernel_size) as f32);
        let mut gux = Img::new(u.width, u.height, 1);
        let mut guy = Img::new(u.width, u.height, 1);
        gux.gradientx(u);
        guy.gradienty(u);
        let fourier_u = forward(u);
        // The reference builds the transforms of the gradients of `u` too, but with
        // `use_filters` always false (`estimate_kernel.cpp`) it then solves with the transform
        // of `u` alone; they are kept here so the two branches stay visible.
        let _fourier_gux = forward(&gux);
        let _fourier_guy = forward(&guy);
        let mut gamma = 1.0f64;
        while gamma < 1e3 {
            let k_otf = psf2otf(k, u.width, u.height);
            let mut solved = CImg::new(u.width, u.height, 1);
            for i in 0..solved.data.len() {
                let numerator = fourier_u.data[i].conj() * self.fourier_v.data[i] + k_otf.data[i] * gamma;
                let denominator = fourier_u.data[i].norm_sq() + gamma + f64::from(self.dtd.data[i]) * f64::from(opts.gamma);
                solved.data[i] = numerator * (1.0 / denominator);
            }
            let otf = shift(&backward_real(&solved));
            let left = otf.width / 2 - k.width / 2;
            let top = otf.height / 2 - k.height / 2;
            for y in 0..k.height {
                for x in 0..k.width {
                    k.set(x, y, 0, otf.at(left + x, top + y, 0));
                }
            }
            crate::parx::each_mut(&mut (k.data)[..], |v| {
                *v = (v.max(0.0) - (opts.k_l1 / gamma as f32)).max(0.0);
            });
            gamma *= 2.0;
        }
        if opts.kernel_threshold_max > 0.0 {
            let threshold = k.max() * opts.kernel_threshold_max;
            crate::parx::each_mut(&mut (k.data)[..], |v| {
                if *v < threshold {
                    *v = 0.0;
                }
            });
        }
        if opts.remove_isolated {
            remove_isolated_cc(k);
        }
        center_kernel(k);
        let sum = k.sum();
        if sum > 1e-6 {
            crate::parx::each_mut(&mut (k.data)[..], |v| {
                *v /= sum;
            });
        } else {
            // The reference resets a kernel that lost every sample to a delta in its centre.
            k.set_value(0.0);
            k.set(k.width / 2, k.height / 2, 0, 1.0);
        }
    }
}

/// `edgetaper` of `edgetaper.hpp`: the borders are blended with the image convolved with the
/// kernel, the window being a Tukey one as wide as the kernel.
pub(crate) fn edgetaper(input: &Img, kernel: &Img) -> Img {
    let (w, h) = (input.width, input.height);
    let mut weights = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (weights)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let wy = if y < kernel.height {
                (std::f64::consts::PI * y as f64 / (kernel.height as f64 * 2.0 - 1.0)).sin().powi(2) as f32
            } else if y > h - kernel.height {
                (std::f64::consts::PI * (h as f64 - 1.0 - y as f64) / (kernel.height as f64 * 2.0 - 1.0)).sin().powi(2) as f32
            } else {
                1.0
            };
            let wx = if x < kernel.width {
                (std::f64::consts::PI * x as f64 / (kernel.width as f64 * 2.0 - 1.0)).sin().powi(2) as f32
            } else if x > w - kernel.width {
                (std::f64::consts::PI * (w as f64 - 1.0 - x as f64) / (kernel.width as f64 * 2.0 - 1.0)).sin().powi(2) as f32
            } else {
                1.0
            };
            row_out[x] = wx * wy;
        }
    });
    let kernel_ft = psf2otf(kernel, w, h);
    let mut out = input.clone();
    let fourier_out = forward(&out);
    let mut product = CImg::new(w, h, 1);
    for i in 0..product.data.len() {
        product.data[i] = fourier_out.data[i] * kernel_ft.data[i];
    }
    let blurred = backward_real(&product);
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                let weight = weights[y * w + x];
                for l in 0..out.depth {
                    out.set(x, y, l, weight * out.at(x, y, l) + (1.0 - weight) * blurred.at(x, y, l));
                }
            }
        }
    });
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
            while n % factor == 0 {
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
    for i in 0..input.width * input.height {
        let mut sum = 0.0f32;
        for d in 0..input.depth {
            sum += input.data[i * input.depth + d];
        }
        v.data[i] = sum / input.depth as f32;
    }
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
    for y in 0..new_h {
        for x in 0..new_w {
            cropped.set(x, y, 0, copy.at(x + offset_x, y + offset_y, 0));
        }
    }
    if copy.width != new_w || copy.height != new_h {
        messages.push(format!("Blurry image cropped from {}x{} to {}x{}.", copy.width, copy.height, new_w, new_h));
    }
    v = cropped;
    if std::env::var_os("NOEDGETAPER").is_none() {
        let mut k = Img::new(kernel_size, kernel_size, 1);
        k.set_value(1.0 / (kernel_size * kernel_size) as f32);
        v = edgetaper(&v, &k);
    }
    Ok((v, messages))
}

/// The inner loop of Algorithm 1: the sharp image and the kernel are estimated in turn, lambda
/// decaying at every outer iteration.
fn l0_kernel_estimation(v: &Img, initial_u: &Img, opts: &mut BlindL0Options, messages: &mut Vec<String>) -> (Img, Img) {
    let predictor = L0ImagePredictor::new(v);
    let mut u = initial_u.clone();
    // The reference makes sure lambda is not below its floor before the first solve.
    opts.lambda = opts.lambda.max(opts.lambda_min);
    let mut k = Img::new(opts.kernel_size, opts.kernel_size, 1);
    {
        let estimator = if opts.better_kernel { None } else { Some(FourierKernelEstimator::new(v, opts.kernel_size)) };
        match estimator {
            Some(estimator) => estimator.solve(&mut k, &u, opts),
            None => {
                let estimator = IterativeFourierKernelEstimator::new(v, opts.kernel_size);
                estimator.solve(&mut k, &u, opts);
            }
        }
    }
    let iterative = opts.better_kernel.then(|| IterativeFourierKernelEstimator::new(v, opts.kernel_size));
    for i in 0..opts.iterations {
        messages.push(format!("Iteration {}/{}: lambda={:.6}", i + 1, opts.iterations, opts.lambda));
        let beta_init = 2.0 * opts.lambda;
        let beta_rate = 2.0;
        u = v.clone();
        predictor.solve(&mut u, &k, opts.lambda, beta_init, beta_rate, 1e5);
        match iterative.as_ref() {
            Some(estimator) => estimator.solve(&mut k, &u, opts),
            None => FourierKernelEstimator::new(v, opts.kernel_size).solve(&mut k, &u, opts),
        }
        opts.lambda = (opts.lambda * opts.lambda_ratio).max(opts.lambda_min);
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
    if opts.kernel_size < 3 || opts.kernel_size % 2 == 0 {
        return Err(Error::param("blind_psf", "the kernel size must be odd and at least 3"));
    }
    if opts.kernel_size > width.min(height) {
        return Err(Error::param("blind_psf", "the kernel is larger than the image"));
    }
    let mut interleaved = Img::new(width, height, channels);
    for (i, plane) in planes.chunks_exact(width * height).enumerate() {
        for (j, &v) in plane.iter().enumerate() {
            interleaved.data[j * channels + i] = v;
        }
    }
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
        let otf = psf2otf(&delta, 16, 12);
        for v in &otf.data {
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
    fn a_flat_frame_is_reported_and_not_estimated() {
        let w = 32;
        let h = 32;
        let planes = vec![0.25f32; w * h];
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
