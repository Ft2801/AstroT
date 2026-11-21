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
// The Split Bregman solver is the IPOL algorithm "Efficient Blind Deblurring
// under High Noise Levels" by Jeremy Anger, Mauricio Delbracio and Gabriele
// Facciolo, as distributed with the engine under the GNU Affero General Public
// License version 3.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};

use crate::fft::{self, Complex};

/// Which regularisation the iterative deconvolution uses (`regtype_t` of the engine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RegType {
    /// Total variation weight, additive gradient descent form (`REG_TV_GRAD`, the default).
    #[default]
    TvGrad,
    /// Frobenius norm of the Hessian weight, additive gradient descent (`REG_FH_GRAD`).
    FhGrad,
    /// No regularisation, additive gradient descent (`REG_NONE_GRAD`).
    NoneGrad,
    /// Total variation, multiplicative form (`REG_TV_MULT`).
    TvMult,
    /// Frobenius norm of the Hessian, multiplicative (`REG_FH_MULT`).
    FhMult,
    /// No regularisation, multiplicative Richardson-Lucy (`REG_NONE_MULT`).
    NoneMult,
}

impl RegType {
    /// The multiplicative variant of this regularisation, as `-mul` selects it.
    pub fn multiplicative(self) -> Self {
        match self {
            Self::TvGrad | Self::TvMult => Self::TvMult,
            Self::FhGrad | Self::FhMult => Self::FhMult,
            Self::NoneGrad | Self::NoneMult => Self::NoneMult,
        }
    }

    fn uses_tv(self) -> bool {
        matches!(self, Self::TvGrad | Self::TvMult)
    }

    fn uses_fh(self) -> bool {
        matches!(self, Self::FhGrad | Self::FhMult)
    }
}

/// Parameters of the engine's `rl` and `sb`, with the defaults of `reset_conv_args`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IterativeOptions {
    /// The `-alpha=` value as typed by the user (the engine default 3000).
    pub alpha: f64,
    /// The `-iters=` value (default 10).
    pub max_iter: usize,
    /// Regularisation after `-tv`, `-fh` and `-mul` (`REG_NONE_GRAD` when nothing is given, as
    /// `parse_deconvolve` sets it).
    pub regtype: RegType,
    /// The `-gdstep=` value, used by the additive forms only (default 0.0003).
    pub stepsize: f64,
    /// The `-stop=` value, when given: the solver halts early once the mean relative change
    /// of the estimate falls below it.
    pub stop: Option<f64>,
    /// Kernel size from which the Fourier form is used (`fftw_conv_fft_cutoff`, 15).
    pub fft_cutoff: usize,
    /// `/core/max_slice_size`, the largest slice the reference will plan (default 32769, which
    /// disables the clamp because the largest good size is 8192).
    pub max_slice_size: usize,
}

impl Default for IterativeOptions {
    fn default() -> Self {
        Self {
            alpha: 3000.0,
            max_iter: 10,
            regtype: RegType::NoneGrad,
            stepsize: 0.0003,
            stop: None,
            fft_cutoff: 15,
            max_slice_size: 32769,
        }
    }
}

// -----------------------------------------------------------------------------
// Transform helpers
// -----------------------------------------------------------------------------

/// `padcirc`: place the kernel with its centre at the origin of a `width` x `height` plane and
/// take the forward transform.
fn kernel_spectrum(kernel: &[f64], size: usize, width: usize, height: usize) -> Vec<Complex> {
    let mut spectrum = vec![Complex::default(); width * height];
    let half = size / 2;
    for y in 0..size {
        for x in 0..size {
            let dx = (x + width - half) % width;
            let dy = (y + height - half) % height;
            spectrum[dy * width + dx].re = kernel[y * size + x];
        }
    }
    fft::fft2(&mut spectrum, width, height);
    spectrum
}

/// Circular convolution of a real plane with a transfer function, with the normalisation of
/// `img_t::ifft` (the inverse transform divides by the sample count).
fn circular_convolve(image: &[f64], transfer: &[Complex], width: usize, height: usize) -> Vec<f64> {
    let mut spectrum: Vec<Complex> = crate::parx::map_collect(image, |&v| Complex::new(v, 0.0));
    fft::fft2(&mut spectrum, width, height);
    crate::parx::each_mut_zip(&mut (spectrum)[..], transfer, |sample, &filter| {
        *sample = *sample * filter;
    });
    fft::ifft2(&mut spectrum, width, height);
    spectrum.into_iter().map(|v| v.re).collect()
}

// -----------------------------------------------------------------------------
// Driver geometry of `image.hpp` and `utils.hpp`
// -----------------------------------------------------------------------------

/// `utils::add_padding`: mirror the samples around the first and last row and column, without
/// repeating the edge (`f(x, y) = f(x, 2 hh - y)` on the top and `f(x, h - 1 - y) =
/// f(x, h - 1 - 2 hh + y)` on the bottom, and the same on the columns).
fn reflected_padding(image: &[f64], width: usize, height: usize, pad_x: usize, pad_y: usize) -> Vec<f64> {
    fn mirror(index: isize, length: usize) -> usize {
        if length <= 1 {
            return 0;
        }
        let period = 2 * (length as isize - 1);
        let folded = index.rem_euclid(period);
        if folded < length as isize { folded as usize } else { (period - folded) as usize }
    }
    let padded_width = width + 2 * pad_x;
    let padded_height = height + 2 * pad_y;
    let mut padded = vec![0.0; padded_width * padded_height];
    crate::parx::chunks_mut_enum(&mut (padded)[..], padded_width, |y, row_out| {
        if y >= padded_height {
            return;
        }
        let source_y = mirror(y as isize - pad_y as isize, height);
        for x in 0..padded_width {
            let source_x = mirror(x as isize - pad_x as isize, width);
            row_out[x] = image[source_y * width + source_x];
        }
    });
    padded
}

/// The weights of `edgetaper`, the squared sine window of half width `kernel_size`:
/// `sin(i pi / (2 k - 1))^2` on the first and last `k` samples of each axis.
fn taper_weights(width: usize, height: usize, kernel_size: usize) -> Vec<f64> {
    let period = (2 * kernel_size).saturating_sub(1) as f64;
    let axis = |index: usize, length: usize| {
        if index < kernel_size {
            (index as f64 * std::f64::consts::PI / period).sin().powi(2)
        } else if index > length.saturating_sub(kernel_size) {
            ((length - 1 - index) as f64 * std::f64::consts::PI / period).sin().powi(2)
        } else {
            1.0
        }
    };
    (0..height).flat_map(|y| (0..width).map(move |x| axis(x, width) * axis(y, height))).collect()
}

/// `edgetaper(slice, slice, K, 3)`: blend the plane with its circular convolution by the
/// kernel near the frame borders.
fn edge_taper(image: &mut [f64], width: usize, height: usize, kernel: &[f64], kernel_size: usize, iterations: usize) {
    let transfer = kernel_spectrum(kernel, kernel_size, width, height);
    let weights = taper_weights(width, height, kernel_size);
    for _ in 0..iterations {
        let blurred = circular_convolve(image, &transfer, width, height);
        for ((sample, &blurred), &weight) in image.iter_mut().zip(&blurred).zip(&weights) {
            *sample = weight * *sample + (1.0 - weight) * blurred;
        }
    }
}

const GOOD_SIZES: [usize; 24] = [
    256, 320, 384, 400, 512, 640, 768, 800, 1024, 1280, 1536, 1600, 1920, 2048, 2560, 3072, 3200, 3840, 4096, 5120, 6144, 6400, 7680, 8192,
];

/// `img_t::calculate_slice_memory`: `copies` float planes of a slice padded by `overlap` on
/// every side.
fn slice_memory_bytes(width: usize, height: usize, overlap: usize, copies: u64) -> u64 {
    let padded = width.saturating_add(2 * overlap).saturating_mul(height.saturating_add(2 * overlap));
    (padded as u64).saturating_mul(copies).saturating_mul(std::mem::size_of::<f32>() as u64)
}

/// `img_t::smallest_number_of_slices`.
fn smallest_slice(mut width: usize, mut height: usize, overlap: usize, copies: u64, memory: u64) -> (usize, usize) {
    while slice_memory_bytes(width, height, overlap, copies) > memory && (width > 1 || height > 1) {
        if width > height {
            width = width.div_ceil(2);
        } else {
            height = height.div_ceil(2);
        }
    }
    (width, height)
}

/// `img_t::optimum_fftw3_speed`.
fn fastest_slice(width: usize, height: usize, overlap: usize, copies: u64, memory: u64) -> (usize, usize) {
    let mut best = (0, 0);
    let mut best_area = 0u64;
    for w in GOOD_SIZES {
        for h in GOOD_SIZES {
            if slice_memory_bytes(w, h, overlap, copies) <= memory {
                let area = (w as u64) * (h as u64);
                if area > best_area {
                    best = (w, h);
                    best_area = area;
                }
            }
        }
    }
    if best.0 == 0 { smallest_slice(width, height, overlap, copies, memory) } else { best }
}

fn next_good_size(size: usize) -> usize {
    GOOD_SIZES.into_iter().find(|&candidate| candidate >= size).unwrap_or(8192)
}

/// `img_t::best_compromise`, reduced to the non-overlapping core each axis.
///
/// `max_slice_size` is the `core/max_slice_size` preference of the reference (default 32769): when it
/// is inside the permitted 512..=32768 range the chosen slice is clamped to it before the image
/// bounds are applied, which is where the engine applies it.
fn slice_cores(width: usize, height: usize, overlap: usize, copies: u64, memory: u64, max_slice_size: usize) -> (usize, usize) {
    let smallest = smallest_slice(width, height, overlap, copies, memory);
    let fastest = fastest_slice(width, height, overlap, copies, memory);
    let smallest_area = (smallest.0 as f64) * (smallest.1 as f64);
    let fastest_area = (fastest.0 as f64) * (fastest.1 as f64);
    let mut best = if fastest_area < 0.8 * smallest_area {
        let mut candidate = smallest;
        let mut best_score = 0.0;
        for w in GOOD_SIZES {
            for h in GOOD_SIZES {
                if slice_memory_bytes(w, h, overlap, copies) <= memory {
                    let score = ((w * h) as f64 / smallest_area).min(1.0);
                    if score > best_score {
                        candidate = (w, h);
                        best_score = score;
                    }
                }
            }
        }
        candidate
    } else {
        fastest
    };
    if max_slice_size > 511 && max_slice_size < 32769 {
        best.0 = best.0.min(max_slice_size);
        best.1 = best.1.min(max_slice_size);
    }
    if best.0 > width || best.1 > height {
        let next = (next_good_size(width), next_good_size(height));
        best.0 = if next.0 as f32 / (width as f32) < 1.1 { next.0 } else { width };
        best.1 = if next.1 as f32 / (height as f32) < 1.1 { next.1 } else { height };
    }
    (best.0.saturating_sub(2 * overlap).max(1), best.1.saturating_sub(2 * overlap).max(1))
}

#[cfg(target_os = "linux")]
fn available_memory_bytes() -> Option<u64> {
    use std::fs;

    fn cgroup_limit() -> Option<u64> {
        let contents = fs::read_to_string("/proc/self/cgroup").ok()?;
        let mut candidates = Vec::new();
        for line in contents.lines() {
            let fields: Vec<&str> = line.splitn(3, ':').collect();
            let path = fields.get(2).copied().unwrap_or_default();
            if fields.get(1).is_some_and(|controllers| controllers.is_empty()) {
                candidates.push(format!("/sys/fs/cgroup{path}/memory.max"));
            }
            candidates.push(format!("/sys/fs/cgroup/memory{path}/memory.limit_in_bytes"));
        }
        candidates.push("/sys/fs/cgroup/memory.max".to_owned());
        candidates.push("/sys/fs/cgroup/memory/memory.limit_in_bytes".to_owned());
        candidates.into_iter().find_map(|file| {
            let value = fs::read_to_string(file).ok()?.trim().parse::<u64>().ok()?;
            (value > 0 && value < 0x7fff_ffff_ffff_0000).then_some(value)
        })
    }

    fn resident_bytes() -> u64 {
        fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|status| {
                status.lines().find_map(|line| {
                    let rest = line.strip_prefix("VmRSS:")?;
                    let kib = rest.split_whitespace().next()?.parse::<u64>().ok()?;
                    Some(kib.saturating_mul(1024))
                })
            })
            .unwrap_or(0)
    }

    if let Some(limit) = cgroup_limit() {
        return Some(limit.saturating_sub(resident_bytes()).max(1));
    }
    astrot_core::host::available_memory_bytes()
}

/// The memory the system reports as available (Windows and macOS have no control groups).
#[cfg(not(target_os = "linux"))]
fn available_memory_bytes() -> Option<u64> {
    astrot_core::host::available_memory_bytes()
}

/// `img_t::process_in_slices`: split a padded plane into tiles of the given core, extend each
/// tile by `overlap` samples taken from the neighbouring image content, run `process`, and
/// keep the core of each result.
fn process_in_slices(
    image: &[f64],
    width: usize,
    height: usize,
    overlap: usize,
    core: (usize, usize),
    mut process: impl FnMut(&mut Vec<f64>, usize, usize),
) -> Vec<f64> {
    let (core_width, core_height) = (core.0.max(1), core.1.max(1));
    let mut output = vec![0.0; width * height];
    let mut tile: Vec<f64> = Vec::new();
    let mut start_y = 0;
    while start_y < height {
        let end_y = (start_y + core_height).min(height);
        let actual_height = end_y - start_y;
        let pad_top = overlap.min(start_y);
        let pad_bottom = overlap.min(height - end_y);
        let mut start_x = 0;
        while start_x < width {
            let end_x = (start_x + core_width).min(width);
            let actual_width = end_x - start_x;
            let pad_left = overlap.min(start_x);
            let pad_right = overlap.min(width - end_x);
            let tile_width = actual_width + pad_left + pad_right;
            let tile_height = actual_height + pad_top + pad_bottom;
            tile.clear();
            tile.resize(tile_width * tile_height, 0.0);
            // The border sample of `process_in_slices`: a single reflection step, without
            // repeating the edge and without folding further.
            let mirror = |index: isize, length: usize| -> usize {
                if index < 0 {
                    (-index) as usize
                } else if index >= length as isize {
                    (2 * length as isize - index - 2) as usize
                } else {
                    index as usize
                }
            };
            crate::parx::chunks_mut_enum(&mut (tile)[..], tile_width, |y, row_out| {
                if y >= tile_height {
                    return;
                }
                let source_y = mirror((start_y + y) as isize - pad_top as isize, height);
                for x in 0..tile_width {
                    let source_x = mirror((start_x + x) as isize - pad_left as isize, width);
                    row_out[x] = image[source_y * width + source_x];
                }
            });
            process(&mut tile, tile_width, tile_height);
            for y in 0..actual_height {
                let source = (y + pad_top) * tile_width + pad_left;
                let target = (start_y + y) * width + start_x;
                output[target..target + actual_width].copy_from_slice(&tile[source..source + actual_width]);
            }
            start_x = end_x;
        }
        start_y = end_y;
    }
    output
}

// -----------------------------------------------------------------------------
// Regularisation and convolution helpers of `image.hpp`
// -----------------------------------------------------------------------------

fn gradient_x(u: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w.saturating_sub(1) {
            row_out[x] = u[y * w + x + 1] - u[y * w + x];
        }
    });
    out
}

fn gradient_y(u: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    for y in 0..h.saturating_sub(1) {
        for x in 0..w {
            out[y * w + x] = u[(y + 1) * w + x] - u[y * w + x];
        }
    }
    out
}

fn gradient_xx(u: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 1..w.saturating_sub(1) {
            row_out[x] = u[y * w + x + 1] - 2.0 * u[y * w + x] + u[y * w + x - 1];
        }
    });
    out
}

fn gradient_yy(u: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    for y in 1..h.saturating_sub(1) {
        for x in 0..w {
            out[y * w + x] = u[(y + 1) * w + x] - 2.0 * u[y * w + x] + u[(y - 1) * w + x];
        }
    }
    out
}

fn gradient_xy(u: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    for y in 0..h.saturating_sub(1) {
        for x in 0..w.saturating_sub(1) {
            out[y * w + x] = u[(y + 1) * w + x + 1] - u[(y + 1) * w + x] - u[y * w + x + 1] + u[y * w + x];
        }
    }
    out
}

/// `img_t::divergence(gx, gy)`: backward differences with the border formulas of the engine.
fn divergence(gx: &[f64], gy: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    if w < 2 || h < 2 {
        return out;
    }
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            out[y * w + x] = gx[y * w + x] - gx[y * w + x - 1] + gy[y * w + x] - gy[(y - 1) * w + x];
        }
    }
    out[0] = gx[0] + gy[0];
    out[w - 1] = -gx[w - 2] + gy[w - 1];
    out[(h - 1) * w] = gx[(h - 1) * w] - gy[(h - 2) * w];
    out[(h - 1) * w + w - 1] = -gx[(h - 1) * w + w - 2] - gy[(h - 2) * w + w - 1];
    for y in 1..h - 1 {
        out[y * w] = gx[y * w] + gy[y * w] - gy[(y - 1) * w];
        out[y * w + w - 1] = -gx[y * w + w - 2] + gy[y * w + w - 1] - gy[(y - 1) * w + w - 1];
    }
    for x in 1..w - 1 {
        out[x] = gx[x] - gx[x - 1] + gy[x];
        out[(h - 1) * w + x] = gx[(h - 1) * w + x] - gx[(h - 1) * w + x - 1] - gy[(h - 2) * w + x];
    }
    out
}

/// `img_t::sanitize`: replace NaN and zero samples with `1.e-9`.
fn sanitize(values: &mut [f64]) {
    for v in values {
        if v.is_nan() || *v == 0.0 {
            *v = 1.0e-9;
        }
    }
}

/// `img_t::conv2`: convolution with zero outside the frame, kernel origin at its centre.
fn convolve_same(image: &[f64], width: usize, height: usize, kernel: &[f64], kernel_size: usize) -> Vec<f64> {
    let centre = (kernel_size - 1) / 2;
    let mut out = vec![0.0; width * height];
    crate::parx::chunks_mut_enum(&mut (out)[..], width, |y, row_out| {
        if y >= height {
            return;
        }
        for x in 0..width {
            let mut value = 0.0;
            for m in 0..kernel_size {
                let column = x as isize + m as isize - centre as isize;
                if column < 0 || column >= width as isize {
                    continue;
                }
                for n in 0..kernel_size {
                    let row = y as isize + n as isize - centre as isize;
                    if row < 0 || row >= height as isize {
                        continue;
                    }
                    value += image[row as usize * width + column as usize] * kernel[n * kernel_size + m];
                }
            }
            row_out[x] = value;
        }
    });
    out
}

/// `img_t::flip`: the engine swaps `(x, y)` with `(w-1-x, h-1-y)` for `x < w / 2`, so the middle
/// column of an odd size stays in place. Reproduced as written.
fn flipped(kernel: &[f64], size: usize) -> Vec<f64> {
    let mut out = kernel.to_vec();
    for y in 0..size {
        for x in 0..size / 2 {
            out.swap(x + y * size, (size - 1 - x) + (size - 1 - y) * size);
        }
    }
    out
}

// -----------------------------------------------------------------------------
// Richardson-Lucy
// -----------------------------------------------------------------------------

/// `rl_deconvolve_fft` regularisation weight.
fn weight_fft(estimate: &[f64], w: usize, h: usize, regtype: RegType) -> Vec<f64> {
    if regtype.uses_tv() {
        let dx = gradient_x(estimate, w, h);
        let dy = gradient_y(estimate, w, h);
        let eps = f64::from(f32::EPSILON);
        let mag: Vec<f64> = dx.iter().zip(&dy).map(|(&a, &b)| a.hypot(b) + eps).collect();
        let gx: Vec<f64> = dx.iter().zip(&mag).map(|(&a, &m)| a / m).collect();
        let gy: Vec<f64> = dy.iter().zip(&mag).map(|(&a, &m)| a / m).collect();
        divergence(&gx, &gy, w, h)
    } else if regtype.uses_fh() {
        let gxx = gradient_xx(estimate, w, h);
        let gxy = gradient_xy(estimate, w, h);
        let gyy = gradient_yy(estimate, w, h);
        let mut weight: Vec<f64> =
            crate::parx::collect_range(w * h, |i| (gxx[i] * gxx[i] + 2.0 * gxy[i] * gxy[i] + gyy[i] * gyy[i]).sqrt());
        sanitize(&mut weight);
        weight
    } else {
        vec![0.0; w * h]
    }
}

/// `rl_deconvolve_naive` regularisation weight; the second value is the `gxy` buffer that
/// the engine reuses as the reference of the stopping criterion.
fn weight_naive(estimate: &[f64], w: usize, h: usize, regtype: RegType) -> (Vec<f64>, Vec<f64>) {
    if regtype.uses_tv() {
        let mut gx = gradient_x(estimate, w, h);
        let mut gy = gradient_y(estimate, w, h);
        sanitize(&mut gx);
        sanitize(&mut gy);
        let mag: Vec<f64> = gx.iter().zip(&gy).map(|(&a, &b)| a.hypot(b)).collect();
        let nx: Vec<f64> = gx.iter().zip(&mag).map(|(&a, &m)| a / m).collect();
        let ny: Vec<f64> = gy.iter().zip(&mag).map(|(&a, &m)| a / m).collect();
        (divergence(&nx, &ny, w, h), vec![0.0; w * h])
    } else if regtype.uses_fh() {
        let gxx = gradient_xx(estimate, w, h);
        let gxy = gradient_xy(estimate, w, h);
        let gyy = gradient_yy(estimate, w, h);
        let weight = (0..w * h)
            .map(|i| (gxx[i].max(1.0e-9).powi(2) + 2.0 * gxy[i].max(1.0e-9).powi(2) + gyy[i].max(1.0e-9).powi(2)).powf(0.5))
            .collect();
        (weight, gxy)
    } else {
        (vec![0.0; w * h], vec![0.0; w * h])
    }
}

/// The update shared by both forms: `est + dt (-1 + reallambda w + ratio)` for the additive
/// forms, `ratio est / (1 - reallambda w)` for the multiplicative ones.
fn update_estimate(estimate: &mut [f64], ratio: &[f64], weight: &[f64], regtype: RegType, reallambda: f64, stepsize: f64) {
    // Every sample is updated from its own values: the samples run on every core.
    crate::parx::each_mut_enum(estimate, |i, est| {
        let x = *est;
        *est = match regtype {
            RegType::NoneMult => ratio[i] * x,
            RegType::FhMult | RegType::TvMult => ratio[i] * x * (1.0 / (1.0 - reallambda * weight[i])),
            RegType::NoneGrad => x + stepsize * (-1.0 + ratio[i]),
            RegType::FhGrad | RegType::TvGrad => x + stepsize * (-1.0 + reallambda * weight[i] + ratio[i]),
        };
    });
}

fn stopping_value(estimate: &[f64], reference: &[f64], len: usize) -> f64 {
    let mut sum = 0.0;
    for i in 0..len {
        let denominator = reference[i].abs();
        let value = (estimate[i] - reference[i]).abs() / denominator;
        sum += if value.is_nan() { f64::INFINITY } else { value };
    }
    sum / len as f64
}

/// `rl_deconvolve_fft` on one tile.
#[allow(clippy::too_many_arguments)]
fn rl_fft_tile(
    image: &mut [f64],
    observed: &[f64],
    kernel: &[f64],
    kernel_size: usize,
    w: usize,
    h: usize,
    options: &IterativeOptions,
) -> Option<usize> {
    let transfer = kernel_spectrum(kernel, kernel_size, w, h);
    let flipped = flipped(kernel, kernel_size);
    let flipped_transfer = kernel_spectrum(&flipped, kernel_size, w, h);
    let reallambda = 1.0 / (2.0 * options.alpha);
    let mut estimate = observed.to_vec();
    for iteration in 0..options.max_iter {
        let weight = weight_fft(&estimate, w, h, options.regtype);
        let mut ratio = circular_convolve(&estimate, &transfer, w, h);
        sanitize(&mut ratio);
        crate::parx::each_mut_zip(&mut (ratio)[..], observed, |r, &f| {
            *r = f / *r;
        });
        let mut spectrum: Vec<Complex> = crate::parx::map_collect(&ratio[..], |&v| Complex::new(v, 0.0));
        fft::fft2(&mut spectrum, w, h);
        crate::parx::each_mut_zip(&mut (spectrum)[..], &(flipped_transfer)[..], |sample, &filter| {
            *sample = *sample * filter;
        });
        fft::ifft2(&mut spectrum, w, h);
        let ratio: Vec<f64> = crate::parx::map_collect(&spectrum[..], |v| v.re);
        let reference = estimate.clone();
        update_estimate(&mut estimate, &ratio, &weight, options.regtype, reallambda, options.stepsize);
        if let Some(stop) = options.stop {
            if stopping_value(&estimate, &reference, w * h) < stop {
                image.copy_from_slice(&estimate);
                return Some(iteration + 1);
            }
        }
    }
    image.copy_from_slice(&estimate);
    None
}

/// `rl_deconvolve_naive` on one tile.
///
/// The reference driver calls this solver with the same slice as both the image and the output,
/// so its `const img_t& f` and its `img_t& x` are one object: after the first update the
/// `f / (x (*) K)` of the ratio reads the running estimate rather than the observed slice. The
/// port reproduces that aliasing, which is visible from the second iteration on; the Fourier
/// form keeps a separate estimate and is not affected.
fn rl_naive_tile(
    image: &mut [f64],
    observed: &[f64],
    kernel: &[f64],
    kernel_size: usize,
    w: usize,
    h: usize,
    options: &IterativeOptions,
) -> Option<usize> {
    let flipped = flipped(kernel, kernel_size);
    let reallambda = 1.0 / (2.0 * options.alpha);
    let mut estimate = observed.to_vec();
    for iteration in 0..options.max_iter {
        let (weight, reference) = weight_naive(&estimate, w, h, options.regtype);
        let mut ratio = convolve_same(&estimate, w, h, kernel, kernel_size);
        crate::parx::each_mut_zip(&mut ratio[..], &estimate[..], |r, &sample| {
            *r = (sample / *r).max(1.0e-9);
        });
        ratio = convolve_same(&ratio, w, h, &flipped, kernel_size);
        update_estimate(&mut estimate, &ratio, &weight, options.regtype, reallambda, options.stepsize);
        if let Some(stop) = options.stop {
            if stopping_value(&estimate, &reference, w * h) < stop {
                image.copy_from_slice(&estimate);
                return Some(iteration + 1);
            }
        }
    }
    image.copy_from_slice(&estimate);
    None
}

// -----------------------------------------------------------------------------
// Split Bregman
// -----------------------------------------------------------------------------

/// `sb_deconvolve` on one tile.
#[allow(clippy::too_many_arguments)]
fn sb_tile(image: &mut [f64], observed: &[f64], kernel: &[f64], kernel_size: usize, w: usize, h: usize, alpha: f64, iters: usize) {
    let lambda = 2.0 * alpha;
    let mut beta = 1.0;
    let beta_factor = 2.0 * std::f64::consts::SQRT_2;
    let max_beta = 256.0;

    let transfer = kernel_spectrum(kernel, kernel_size, w, h);
    let mut observed_spectrum: Vec<Complex> = crate::parx::map_collect(observed, |&v| Complex::new(v, 0.0));
    fft::fft2(&mut observed_spectrum, w, h);
    // The 3x3 forward differences of `sb_deconvolve`: `dx(1, 1) = -1`, `dx(2, 1) = 1` and
    // `dy(1, 1) = -1`, `dy(1, 2) = 1`, padded circularly and transformed.
    let mut dx = vec![0.0; 9];
    dx[4] = -1.0;
    dx[5] = 1.0;
    let mut dy = vec![0.0; 9];
    dy[4] = -1.0;
    dy[7] = 1.0;
    let dx_spectrum = kernel_spectrum(&dx, 3, w, h);
    let dy_spectrum = kernel_spectrum(&dy, 3, w, h);
    dx.clear();
    dy.clear();
    let kf: Vec<Complex> = transfer.iter().zip(&observed_spectrum).map(|(&k, &f)| k.conj() * f).collect();
    let ksq: Vec<f64> = crate::parx::map_collect(&transfer[..], |k| k.norm_sq());
    let dxdysq: Vec<f64> = dx_spectrum.iter().zip(&dy_spectrum).map(|(a, b)| a.norm_sq() + b.norm_sq()).collect();

    let mut estimate = observed.to_vec();
    let mut wx = vec![0.0; w * h];
    let mut wy = vec![0.0; w * h];
    let mut work = vec![0.0; w * h];
    while beta < max_beta {
        let gamma = beta / lambda;
        let denom: Vec<f64> = ksq.iter().zip(&dxdysq).map(|(&a, &b)| a + gamma * b).collect();
        for _ in 0..iters {
            let gx = gradient_x(&estimate, w, h);
            let gy = gradient_y(&estimate, w, h);
            crate::parx::each_mut_enum2(&mut wx[..w * h], &mut wy[..w * h], |i, wx_at, wy_at| {
                let magnitude = gx[i].hypot(gy[i]);
                let factor = 1.0 - 1.0 / (beta * magnitude).max(1.0);
                (*wx_at) = gx[i] * factor;
                (*wy_at) = gy[i] * factor;
            });
            let adjoint = divergence(&wx, &wy, w, h);
            crate::parx::each_mut_zip(&mut (work)[..], &(adjoint)[..], |value, &a| {
                *value = -a;
            });
            let mut spectrum: Vec<Complex> = crate::parx::map_collect(&work[..], |&v| Complex::new(v, 0.0));
            fft::fft2(&mut spectrum, w, h);
            crate::parx::each_mut_enum(&mut spectrum[..w * h], |i, spectrum_at| {
                let numerator = kf[i] + (*spectrum_at) * gamma;
                let d = denom[i];
                (*spectrum_at) = Complex::new(numerator.re / d, numerator.im / d);
            });
            fft::ifft2(&mut spectrum, w, h);
            crate::parx::each_mut_zip(&mut (estimate)[..], &(spectrum)[..], |value, sample| {
                *value = sample.re;
            });
        }
        beta *= beta_factor;
    }
    image.copy_from_slice(&estimate);
}

// -----------------------------------------------------------------------------
// Wiener filter
// -----------------------------------------------------------------------------

fn wiener_tile(image: &[f64], width: usize, height: usize, kernel: &[f64], kernel_size: usize, sigma: f64) -> Vec<f64> {
    let transfer = kernel_spectrum(kernel, kernel_size, width, height);
    let weights = taper_weights(width, height, kernel_size);
    let mut tapered = image.to_vec();
    for _ in 0..3 {
        let blurred = circular_convolve(&tapered, &transfer, width, height);
        for ((sample, &blurred), &weight) in tapered.iter_mut().zip(&blurred).zip(&weights) {
            *sample = weight * *sample + (1.0 - weight) * blurred;
        }
    }
    let mut spectrum: Vec<Complex> = crate::parx::map_collect(&tapered[..], |&v| Complex::new(v, 0.0));
    fft::fft2(&mut spectrum, width, height);
    crate::parx::each_mut_zip(&mut (spectrum)[..], &(transfer)[..], |sample, &filter| {
        let denom = (filter.norm_sq() + sigma).max(1.0e-9);
        *sample =
            Complex::new((sample.re * filter.re + sample.im * filter.im) / denom, (sample.im * filter.re - sample.re * filter.im) / denom);
    });
    fft::ifft2(&mut spectrum, width, height);
    spectrum.into_iter().map(|v| v.re).collect()
}

// -----------------------------------------------------------------------------
// Public entry points
// -----------------------------------------------------------------------------

fn normalized_kernel(kernel: &[f32]) -> Result<Vec<f64>> {
    if kernel.iter().any(|v| !v.is_finite()) {
        return Err(Error::param("PSF", "the kernel must be finite"));
    }
    let sum: f64 = kernel.iter().map(|&v| f64::from(v)).sum();
    if !sum.is_finite() || sum == 0.0 {
        return Err(Error::param("PSF", "kernel sum must be finite and non-zero"));
    }
    Ok(crate::parx::map_collect(kernel, |&v| f64::from(v) / sum))
}

fn check_dimensions(image: &[f32], width: usize, height: usize, kernel: &[f32], kernel_size: usize) -> Result<()> {
    if width == 0 || height == 0 || image.len() != width * height {
        return Err(Error::param("image", "image dimensions do not match its plane"));
    }
    if kernel_size == 0 || kernel_size % 2 == 0 || kernel_size * kernel_size != kernel.len() {
        return Err(Error::param("PSF", "kernel must be a non-empty odd square"));
    }
    if image.iter().any(|v| !v.is_finite()) {
        return Err(Error::param("image", "the image plane contains non-finite samples"));
    }
    Ok(())
}

/// The common driver of the engine's deconvolution entry points: rescale, pad by `pad`, run
/// `solve` on slices of the padded plane and crop.
#[allow(clippy::too_many_arguments)]
fn driver(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    pad: usize,
    copies: u64,
    overlap: usize,
    max_slice_size: usize,
    mut solve: impl FnMut(&mut Vec<f64>, usize, usize, &[f64], usize) -> Option<usize>,
) -> Result<(Vec<f32>, Option<usize>)> {
    check_dimensions(image, width, height, kernel, kernel_size)?;
    let normalized = normalized_kernel(kernel)?;
    let maximum = image.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let scale_input = maximum != 1.0 && maximum != 0.0;
    let source: Vec<f64> = crate::parx::map_collect(image, |&v| f64::from(if scale_input { v / maximum } else { v }));
    let padded_width = width.checked_add(2 * pad).ok_or_else(|| Error::param("image", "padded width overflows"))?;
    let padded_height = height.checked_add(2 * pad).ok_or_else(|| Error::param("image", "padded height overflows"))?;
    let padded = reflected_padding(&source, width, height, pad, pad);
    let memory = available_memory_bytes().unwrap_or_else(|| slice_memory_bytes(padded_width, padded_height, overlap, copies));
    let core = slice_cores(padded_width, padded_height, overlap, copies, memory, max_slice_size);
    let mut halted: Option<usize> = None;
    let processed = process_in_slices(&padded, padded_width, padded_height, overlap, core, |tile, tile_width, tile_height| {
        if let Some(iteration) = solve(tile, tile_width, tile_height, &normalized, kernel_size) {
            halted.get_or_insert(iteration);
        }
    });
    let mut output = Vec::with_capacity(width * height);
    crate::parx::simd(|| {
        for y in 0..height {
            let row = (y + pad) * padded_width + pad;
            for x in 0..width {
                let value = processed[row + x] * if maximum != 1.0 { f64::from(maximum) } else { 1.0 };
                output.push(value as f32);
            }
        }
    });
    Ok((output, halted))
}

/// the engine `wiener`: the Fourier-domain Wiener filter of one float plane with an explicit PSF.
///
/// `sigma` is the additive noise power in `|H|^2 + sigma`; the command passes
/// `sigma = 1 / alpha` (`-alpha=`, default 500), and `-alpha=0` becomes an infinite `sigma`
/// whose result is an all-zero plane.
pub fn wiener_plane(image: &[f32], width: usize, height: usize, kernel: &[f32], kernel_size: usize, sigma: f64) -> Result<Vec<f32>> {
    if sigma.is_nan() || sigma < 0.0 {
        return Err(Error::param("alpha", "the noise parameter must be non-negative"));
    }
    if sigma.is_infinite() {
        check_dimensions(image, width, height, kernel, kernel_size)?;
        return Ok(vec![0.0; width * height]);
    }
    driver(
        image,
        width,
        height,
        kernel,
        kernel_size,
        kernel_size / 2,
        8,
        kernel_size / 2,
        32769,
        |tile, tile_width, tile_height, normalized, size| {
            let result = wiener_tile(tile, tile_width, tile_height, normalized, size, sigma);
            tile.copy_from_slice(&result);
            None
        },
    )
    .map(|(plane, _)| plane)
}

/// The convolution of a tile with the nearest sample reflected at its edge: the iteration of Van
/// Cittert reads the estimate beyond the frame, and a zero there pulls the border up every pass.
fn convolve_reflected(image: &[f64], width: usize, height: usize, kernel: &[f64], kernel_size: usize) -> Vec<f64> {
    let half = kernel_size as isize / 2;
    let mirror = |i: isize, n: isize| -> usize {
        let i = if i < 0 { -i } else { i };
        let i = if i >= n { 2 * (n - 1) - i } else { i };
        i.clamp(0, n - 1) as usize
    };
    let mut out = vec![0.0f64; width * height];
    crate::parx::chunks_mut_enum(&mut (out)[..], width, |y, row_out| {
        if y >= height {
            return;
        }
        for x in 0..width {
            let mut acc = 0.0f64;
            for ky in 0..kernel_size {
                let sy = mirror(y as isize + ky as isize - half, height as isize);
                for kx in 0..kernel_size {
                    let sx = mirror(x as isize + kx as isize - half, width as isize);
                    acc += kernel[ky * kernel_size + kx] * image[sy * width + sx];
                }
            }
            row_out[x] = acc;
        }
    });
    out
}

/// One Van Cittert pass over a tile: `f <- f + relaxation * (g - K * f)`, with the kernel the
/// caller gave. The correction is a correction of the blur that was actually applied, so the
/// iteration converges on the same PSF the frame carries.
fn vancittert_tile(
    image: &[f64],
    width: usize,
    height: usize,
    kernel: &[f64],
    kernel_size: usize,
    iterations: usize,
    relaxation: f64,
) -> Vec<f64> {
    let mut estimate = image.to_vec();
    let mut blurred = vec![0.0f64; width * height];
    for _ in 0..iterations {
        blurred.copy_from_slice(&convolve_reflected(&estimate, width, height, kernel, kernel_size));
        for ((value, &observed), &smeared) in estimate.iter_mut().zip(image).zip(&blurred) {
            *value += relaxation * (observed - smeared);
        }
    }
    estimate
}

/// Van Cittert restoration of one float plane with an explicit PSF: the classic iteration
/// `f <- f + relaxation * (g - K * f)`, run on the kernel the tool was given.
pub fn vancittert_plane(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    iterations: usize,
    relaxation: f64,
) -> Result<Vec<f32>> {
    if iterations == 0 {
        return Err(Error::param("iters", "the number of iterations must be at least 1"));
    }
    if !relaxation.is_finite() || relaxation <= 0.0 {
        return Err(Error::param("relax", "the relaxation must be greater than zero"));
    }
    driver(
        image,
        width,
        height,
        kernel,
        kernel_size,
        kernel_size / 2,
        4,
        kernel_size / 2,
        32769,
        |tile, tile_width, tile_height, normalized, size| {
            let result = vancittert_tile(tile, tile_width, tile_height, normalized, size, iterations, relaxation);
            tile.copy_from_slice(&result);
            None
        },
    )
    .map(|(plane, _)| plane)
}

/// the engine `rl`: Richardson-Lucy deconvolution of one float plane with an explicit PSF.
///
/// With a kernel smaller than `options.fft_cutoff` the naive convolution is used, otherwise
/// the Fourier form, matching the choice of `deconvolve()` in the reference.
pub fn rl_plane(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    options: &IterativeOptions,
) -> Result<Vec<f32>> {
    rl_plane_with_report(image, width, height, kernel, kernel_size, options).map(|(plane, _)| plane)
}

/// The same as [`rl_plane`], also returning the iteration at which the stopping criterion
/// halted the solver, if it did (1-based, as the reference logs it).
pub fn rl_plane_with_report(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    options: &IterativeOptions,
) -> Result<(Vec<f32>, Option<usize>)> {
    if !options.alpha.is_finite() || options.alpha < 0.0 {
        return Err(Error::param("alpha", "must be finite and non-negative"));
    }
    if options.max_iter == 0 {
        return Err(Error::param("iters", "must be at least 1"));
    }
    if let Some(stop) = options.stop {
        if !(0.0..=1.0).contains(&stop) {
            return Err(Error::param("stop", "must be between 0 and 1"));
        }
    }
    let maximum = image.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if maximum == 0.0 {
        return Err(Error::param("deconvolution", "the image is black, there is nothing to deconvolve, aborting"));
    }
    let use_fft = kernel_size >= options.fft_cutoff;
    let copies = if use_fft { if options.regtype.uses_tv() { 12 } else { 10 } } else { 7 };
    let pad = if use_fft { kernel_size / 2 } else { 2 * kernel_size };
    let (plane, halted) = driver(
        image,
        width,
        height,
        kernel,
        kernel_size,
        pad,
        copies,
        kernel_size / 2,
        options.max_slice_size,
        |tile, tile_width, tile_height, normalized, size| {
            edge_taper(tile, tile_width, tile_height, normalized, size, 3);
            let observed = tile.to_vec();
            if use_fft {
                rl_fft_tile(tile, &observed, normalized, size, tile_width, tile_height, options)
            } else {
                rl_naive_tile(tile, &observed, normalized, size, tile_width, tile_height, options)
            }
        },
    )?;
    Ok((plane, halted))
}

/// the engine `sb`: Split Bregman deconvolution of one float plane with an explicit PSF.
pub fn sb_plane(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    options: &IterativeOptions,
) -> Result<Vec<f32>> {
    if !options.alpha.is_finite() || options.alpha <= 0.0 {
        return Err(Error::param("alpha", "must be finite and positive"));
    }
    if options.max_iter == 0 {
        return Err(Error::param("iters", "must be at least 1"));
    }
    let maximum = image.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if maximum == 0.0 {
        return Err(Error::param("deconvolution", "the image is black, there is nothing to deconvolve, aborting"));
    }
    driver(
        image,
        width,
        height,
        kernel,
        kernel_size,
        kernel_size / 2,
        16,
        kernel_size / 2,
        options.max_slice_size,
        |tile, tile_width, tile_height, normalized, size| {
            edge_taper(tile, tile_width, tile_height, normalized, size, 3);
            let observed = tile.to_vec();
            sb_tile(tile, &observed, normalized, size, tile_width, tile_height, options.alpha, options.max_iter);
            None
        },
    )
    .map(|(plane, _)| plane)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn delta_psf_keeps_the_plane_up_to_the_wiener_regularizer() {
        let image = [0.0f32, 0.25, 0.5, 1.0, 0.75, 0.125];
        let out = wiener_plane(&image, 3, 2, &[1.0], 1, 0.5).unwrap();
        for (actual, expected) in out.iter().zip(image) {
            assert!((*actual - expected / 1.5).abs() < 1.0e-6, "{actual} != {}", expected / 1.5);
        }
    }

    #[test]
    fn alpha_zero_limit_produces_a_zero_plane() {
        let out = wiener_plane(&[0.1, 0.2, 0.3, 0.4], 2, 2, &[1.0], 1, f64::INFINITY).unwrap();
        assert_eq!(out, [0.0; 4]);
    }

    #[test]
    fn slice_cores_follow_best_compromise_and_the_good_sizes() {
        let ample = u64::MAX;
        assert_eq!(slice_cores(206, 270, 7, 12, ample, 32769), (192, 256));
        assert_eq!(slice_cores(78, 54, 2, 7, ample, 32769), (74, 50));

        let memory_for_256 = slice_memory_bytes(256, 256, 7, 12);
        assert!(slice_cores(1000, 1000, 7, 12, memory_for_256, 32769).0 <= 256);
        // /core/max_slice_size clamps the planned slice, and the core subtracts the overlap.
        assert_eq!(slice_cores(1000, 1000, 7, 12, ample, 512), (498, 498));
        assert_eq!(slice_cores(1000, 1000, 7, 12, ample, 511), (1010, 1010), "outside the permitted range the preference is inert");
    }

    #[test]
    fn taper_window_reaches_zero_on_the_first_line_and_one_inside() {
        let weights = taper_weights(20, 20, 5);
        assert!((weights[0]).abs() < 1.0e-12);
        assert!((weights[10 * 20 + 10] - 1.0).abs() < 1.0e-12);
    }

    #[test]
    fn rejects_even_or_zero_sum_kernels() {
        assert!(wiener_plane(&[0.5; 4], 2, 2, &[1.0; 4], 2, 0.1).is_err());
        assert!(wiener_plane(&[0.5; 4], 2, 2, &[0.0], 1, 0.1).is_err());
    }

    #[test]
    fn richardson_lucy_sharpens_and_keeps_the_flux() {
        let (w, h) = (48usize, 40usize);
        let kernel = [0.0625f32, 0.125, 0.0625, 0.125, 0.25, 0.125, 0.0625, 0.125, 0.0625];
        let mut image = vec![0.02f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 - 23.5;
                let dy = y as f32 - 19.5;
                image[y * w + x] += 0.8 * (-(dx * dx + dy * dy) / 8.0).exp();
            }
        }
        let before: f64 = image.iter().map(|&v| f64::from(v)).sum();
        let options = IterativeOptions { max_iter: 10, regtype: RegType::NoneMult, ..IterativeOptions::default() };
        let out = rl_plane(&image, w, h, &kernel, 3, &options).unwrap();
        let after: f64 = out.iter().map(|&v| f64::from(v)).sum();
        assert!((after - before).abs() < 0.1 * before, "flux {before} -> {after}");
        let peak_before = image.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let peak_after = out.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(peak_after > peak_before * 1.05, "peak {peak_before} -> {peak_after}");
    }

    #[test]
    fn richardson_lucy_refuses_a_black_image() {
        assert!(rl_plane(&[0.0; 16], 4, 4, &[1.0], 1, &IterativeOptions::default()).is_err());
    }

    #[test]
    fn a_unit_kernel_is_a_no_op_for_multiplicative_richardson_lucy() {
        let (w, h) = (24usize, 18usize);
        let image: Vec<f32> = (0..w * h).map(|i| 0.1 + 0.5 * (((i * 37) % 101) as f32 / 101.0)).collect();
        let options = IterativeOptions { max_iter: 4, regtype: RegType::NoneMult, ..IterativeOptions::default() };
        let naive = rl_plane(&image, w, h, &[1.0], 1, &IterativeOptions { fft_cutoff: 15, ..options }).unwrap();
        let fft = rl_plane(&image, w, h, &[1.0], 1, &IterativeOptions { fft_cutoff: 1, ..options }).unwrap();
        for ((a, b), &source) in naive.iter().zip(&fft).zip(&image) {
            assert!((a - source).abs() < 1.0e-6, "{a} {b} {}", source);
            assert!((b - source).abs() < 1.0e-6, "{a} {b} {}", source);
        }
    }

    #[test]
    fn split_bregman_keeps_the_mean_on_a_flat_plane() {
        let (w, h) = (16usize, 16usize);
        let image = vec![0.3f32; w * h];
        let out = sb_plane(&image, w, h, &[1.0], 1, &IterativeOptions { max_iter: 2, ..IterativeOptions::default() }).unwrap();
        let mean: f64 = out.iter().map(|&v| f64::from(v)).sum::<f64>() / (w * h) as f64;
        assert!((mean - 0.3).abs() < 0.02, "{mean}");
    }

    #[test]
    fn multiplicative_variants_map_from_the_gradient_forms() {
        assert_eq!(RegType::TvGrad.multiplicative(), RegType::TvMult);
        assert_eq!(RegType::FhGrad.multiplicative(), RegType::FhMult);
        assert_eq!(RegType::NoneGrad.multiplicative(), RegType::NoneMult);
    }
}
