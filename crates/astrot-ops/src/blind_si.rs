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
// The estimator is the spectral irregularity method of Michael Goldstein and
// Raanan Fattal, as distributed with the engine (filters/deconvolution/
// gf_estimate.cpp together with phaseRetrieval.cpp,
// computeProjectionsAutocorrelation.cpp, projectImage.cpp, angleSet.cpp and
// reconstructPowerspectrum.cpp) under the MIT licence.  The C++ sources carry:
// Copyright (c) 2018 Jeremy Anger, Gabriele Facciolo, Mauricio Delbracio.
// Ported to Rust and modified for AstroT in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};

use crate::blind::{Img, edgetaper, psf2otf};
use crate::fft::{self, Complex};

/// One of the directions the image is projected along (`angle_t`), together with the smallest
/// lattice vector that points that way, which is the one the power spectrum is sampled on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectionAngle {
    pub angle: f64,
    pub x: i32,
    pub y: i32,
}

/// The options of the spectral irregularity estimator, one field for one member of `estk_data`,
/// with the values `reset_conv_args` gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct BlindSiOptions {
    /// `args->ks`: the side of the kernel.
    pub kernel_size: usize,
    /// `args->ninner`: the iterations of one phase retrieval.
    pub inner_iterations: usize,
    /// `args->ntries`: the phase retrievals tried at every round.
    pub tries: usize,
    /// `args->nouter`: the rounds of the estimate.
    pub outer_iterations: usize,
    /// `args->compensationfactor`: the exponent of the compensation filter.
    pub compensation_factor: f64,
    /// `args->medianfilter`: whether the autocorrelations are smoothed across the angles.
    pub median_filter: bool,
    /// `args->intermediatedeconvolutionweight`, the lambda of the score deconvolution.
    pub intermediate_weight: f64,
    /// `args->finaldeconvolutionweight`, unused by `gf_estimate_kernel` as the reference has
    /// it, and kept so `-lambda=` sets both as `process_makepsf` does.
    pub final_weight: f64,
    /// The seed of the draws. the engine seeds them from the system entropy, so the port fixes one to
    /// make the command reproducible; this is the only number that has no counterpart there.
    pub seed: u64,
}

impl Default for BlindSiOptions {
    fn default() -> Self {
        Self {
            kernel_size: 15,
            inner_iterations: 300,
            tries: 30,
            outer_iterations: 3,
            compensation_factor: 2.1,
            median_filter: true,
            intermediate_weight: 3000.0,
            final_weight: 3000.0,
            seed: 0x005E_ED0F_A51D_2026,
        }
    }
}

/// What the estimator reports about a run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlindSiReport {
    /// The side of the kernel that came back.
    pub kernel_size: usize,
    /// The directions the frame was projected along.
    pub angles: usize,
    /// The lines the reference leaves on the console while it runs.
    pub messages: Vec<String>,
}

/// A xoshiro256** generator, the draws of `random()` of the reference in a fixed sequence.
#[derive(Debug)]
pub struct Rng {
    state: [u64; 4],
}

impl Rng {
    fn new(seed: u64) -> Self {
        // splitmix64 spreads the seed over the four words.
        let mut state = [0u64; 4];
        let mut z = seed;
        for word in state.iter_mut() {
            z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut x = z;
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *word = x ^ (x >> 31);
        }
        Self { state }
    }

    fn next_u64(&mut self) -> u64 {
        let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.state[1] << 17;
        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];
        self.state[2] ^= t;
        self.state[3] = self.state[3].rotate_left(45);
        result
    }

    /// A draw in `[0, 1)`, the `templated_random<T>() / max` of the reference.
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// `computeProjectionHalfAngleSet`: the directions of the first and second quadrant whose
/// smallest lattice vector is primitive, from pi/2 down to zero.
fn projection_half_angle_set(kernel_size: usize) -> Vec<ProjectionAngle> {
    fn gcd(mut a: i32, mut b: i32) -> i32 {
        while b != 0 {
            let t = b;
            b = a % b;
            a = t;
        }
        a
    }
    let mut angles = Vec::new();
    for x in 0..=kernel_size as i32 {
        for y in 0..=kernel_size as i32 {
            if gcd(x, y) != 1 {
                continue;
            }
            angles.push(ProjectionAngle { angle: f64::from(y).atan2(f64::from(x)), x, y });
        }
    }
    crate::parx::sort_stable(&mut angles[..], |a, b| b.angle.total_cmp(&a.angle));
    angles
}

/// `computeProjectionAngleSet`: the half set with its mirrored directions, the two axes kept
/// once.
pub fn compute_projection_angle_set(kernel_size: usize) -> Vec<ProjectionAngle> {
    let mut angles = projection_half_angle_set(kernel_size);
    let count = angles.len();
    if count < 2 {
        return angles;
    }
    let mut mirrored = Vec::with_capacity(count - 2);
    for i in 1..count - 1 {
        let reference = angles[count - 1 - i];
        mirrored.push(ProjectionAngle { angle: -reference.angle, x: reference.x, y: -reference.y });
    }
    angles.extend(mirrored);
    angles
}

/// The transposed copy of a plane, the `img_t::transpose` of the reference.
fn transpose(input: &Img) -> Img {
    let mut out = Img::new(input.height, input.width, input.depth);
    for l in 0..input.depth {
        for y in 0..input.height {
            for x in 0..input.width {
                out.set(y, x, l, input.at(x, y, l));
            }
        }
    }
    out
}

/// `projectImage` of a gradient field: every direction collects the samples of the image along
/// the sheared lines and divides nothing, the samples no line reaches staying NaN.
pub fn project_gradients(gx: &Img, gy: &Img, angles: &[ProjectionAngle]) -> Img {
    let (w, h) = (gx.width, gx.height);
    let max_size = w + h;
    let mut projections = Img::new(max_size, angles.len(), 1);
    let transposed_x = transpose(gx);
    let transposed_y = transpose(gy);
    for (a, direction) in angles.iter().enumerate() {
        let mut accumulation = vec![0.0f32; max_size];
        let mut count = vec![0usize; max_size];
        let cos = direction.angle.cos();
        let sin = direction.angle.sin();
        let horizontal = direction.angle >= -std::f64::consts::FRAC_PI_4 && direction.angle <= std::f64::consts::FRAC_PI_4;
        let factor = if horizontal { direction.angle.tan() } else { 1.0 / direction.angle.tan() };
        if horizontal {
            let start = ((max_size as f64 - w as f64 - factor * h as f64) / 2.0) as i32;
            crate::parx::simd(|| {
                for y in 0..h {
                    let offset = start + (factor * y as f64).round() as i32;
                    for x in 0..w {
                        let index = (x as i32 + offset) as usize;
                        accumulation[index] += (f64::from(gx.at(x, y, 0)) * cos + f64::from(gy.at(x, y, 0)) * sin) as f32;
                        count[index] += 1;
                    }
                }
            });
        } else {
            let start = ((max_size as f64 - h as f64 - factor * w as f64) / 2.0) as i32;
            for x in 0..w {
                let offset = start + (factor * x as f64).round() as i32;
                crate::parx::simd(|| {
                    for y in 0..h {
                        let index = (y as i32 + offset) as usize;
                        accumulation[index] +=
                            (f64::from(transposed_x.at(y, x, 0)) * cos + f64::from(transposed_y.at(y, x, 0)) * sin) as f32;
                        count[index] += 1;
                    }
                });
            }
        }
        for i in 0..max_size {
            if count[i] == 0 {
                accumulation[i] = f32::NAN;
            }
            projections.set(i, a, 0, accumulation[i]);
        }
    }
    projections
}

/// The intensity form of `projectImage`, used to re-estimate the support from the kernel.
pub fn project_intensity(image: &Img, angles: &[ProjectionAngle]) -> Img {
    let (w, h) = (image.width, image.height);
    let max_size = w + h;
    let mut projections = Img::new(max_size, angles.len(), 1);
    let transposed = transpose(image);
    for (a, direction) in angles.iter().enumerate() {
        let mut accumulation = vec![0.0f32; max_size];
        let mut count = vec![0usize; max_size];
        let horizontal = direction.angle >= -std::f64::consts::FRAC_PI_4 && direction.angle <= std::f64::consts::FRAC_PI_4;
        let factor = if horizontal { direction.angle.tan() } else { 1.0 / direction.angle.tan() };
        if horizontal {
            let start = ((max_size as f64 - w as f64 - factor * h as f64) / 2.0) as i32;
            crate::parx::simd(|| {
                for y in 0..h {
                    let offset = start + (factor * y as f64).round() as i32;
                    for x in 0..w {
                        let index = (x as i32 + offset) as usize;
                        accumulation[index] += image.at(x, y, 0);
                        count[index] += 1;
                    }
                }
            });
        } else {
            let start = ((max_size as f64 - h as f64 - factor * w as f64) / 2.0) as i32;
            for x in 0..w {
                let offset = start + (factor * x as f64).round() as i32;
                crate::parx::simd(|| {
                    for y in 0..h {
                        let index = (y as i32 + offset) as usize;
                        accumulation[index] += transposed.at(y, x, 0);
                        count[index] += 1;
                    }
                });
            }
        }
        for i in 0..max_size {
            if count[i] == 0 {
                accumulation[i] = f32::NAN;
            }
            projections.set(i, a, 0, accumulation[i]);
        }
    }
    projections
}

/// `whitenImage`: the nine tap differentiation filter of the paper, applied along the rows and
/// along the columns.
pub fn whiten_image(image: &Img) -> (Img, Img) {
    const FILTER: [f32; 9] =
        [3.0 / 840.0, -32.0 / 840.0, 168.0 / 840.0, -672.0 / 840.0, 0.0, 672.0 / 840.0, -168.0 / 840.0, 32.0 / 840.0, -3.0 / 840.0];
    let (w, h) = (image.width, image.height);
    let mut along_x = Img::new(w, h, 1);
    let mut along_y = Img::new(w, h, 1);
    let half = FILTER.len() as i32 / 2;
    for y in half as usize..h - half as usize {
        for x in half as usize..w - half as usize {
            let mut sum_x = 0.0f32;
            let mut sum_y = 0.0f32;
            for i in 0..FILTER.len() {
                let weight = FILTER[FILTER.len() - 1 - i];
                sum_x += weight * image.at(x + i - half as usize, y, 0);
                sum_y += weight * image.at(x, y + i - half as usize, 0);
            }
            along_x.set(x, y, 0, sum_x);
            along_y.set(x, y, 0, sum_y);
        }
    }
    (along_x, along_y)
}

/// `computeAutocorrelation`: the autocorrelation of a projection up to a window, the samples
/// within a window of the borders left out.
pub fn compute_autocorrelation(data: &[f32], window_radius: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; window_radius * 2 + 1];
    let len = data.len();
    let used = len.saturating_sub(window_radius * 2 + 1);
    if used == 0 {
        return out;
    }
    for i in 0..=window_radius {
        let mut sum_a = 0.0f32;
        let mut sum_b = 0.0f32;
        for j in 0..used {
            sum_a += data[window_radius + j] * data[window_radius - i + j];
            sum_b += data[window_radius + j] * data[window_radius + i + j];
        }
        let res = (sum_a + sum_b) / 2.0;
        out[window_radius - i] = res;
        out[window_radius + i] = res;
    }
    crate::parx::each_mut(&mut (out)[..], |value| {
        *value /= used as f32;
    });
    out
}

/// `computeAutocorrelationSmallSupport`: the same for a signal that is only as long as its
/// support, with the valid boundary condition.
pub fn compute_autocorrelation_small_support(data: &[f32], window_radius: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; window_radius * 2 + 1];
    let len = data.len() as i32;
    let radius = window_radius as i32;
    for i in -radius..=radius {
        let mut sum = 0.0f32;
        for j in 0..len {
            if j - i >= 0 && j - i < len {
                sum += data[j as usize] * data[(j - i) as usize];
            }
        }
        out[(window_radius as i32 + i) as usize] = sum;
    }
    out
}

/// The convolution of `deconvolveAutocorrelation`, its boundaries repeating.
fn convolve_filter(y: &mut [f32], x: &[f32], filter: &[f32]) {
    let n = y.len() as i32;
    for i in 0..n {
        let mut sum = 0.0f32;
        for j in -(n / 2)..(n / 2) {
            let jj = (j + n / 2) as usize;
            let index = (i - j).clamp(0, n - 1) as usize;
            sum += filter[jj] * x[index];
        }
        y[i as usize] = sum;
    }
}

/// `conjugate_gradient` of `conjugate_gradient.hpp`: the solution of `A x = b` where the map is
/// the convolution with a filter, at most as many iterations as unknowns.
pub fn conjugate_gradient(b: &[f32], filter: &[f32]) -> Vec<f32> {
    let n = b.len();
    let mut x = vec![0.0f32; n];
    let mut residual = b.to_vec();
    let mut direction = residual.clone();
    let mut work = vec![0.0f32; n];
    for _ in 0..n {
        convolve_filter(&mut work, &direction, filter);
        let app: f32 = work.iter().zip(&direction).map(|(a, d)| a * d).sum();
        let rr_old: f32 = residual.iter().map(|r| r * r).sum();
        if app == 0.0 {
            break;
        }
        let alpha = rr_old / app;
        crate::parx::each_mut_enum2(&mut x[..n], &mut residual[..n], |i, x_at, residual_at| {
            (*x_at) += alpha * direction[i];
            (*residual_at) -= alpha * work[i];
        });
        let rr_new: f32 = residual.iter().map(|r| r * r).sum();
        if rr_new.sqrt() < 1e-10 || rr_old == 0.0 {
            break;
        }
        let beta = rr_new / rr_old;
        crate::parx::each_mut_enum(&mut direction[..n], |i, direction_at| {
            (*direction_at) = residual[i] + beta * (*direction_at);
        });
    }
    x
}

/// `deconvolveAutocorrelation`: the compensation filter is deconvolved out of the
/// autocorrelation, unless that pushes the centre of the row below zero.
pub fn deconvolve_autocorrelation(row: &[f32], compensation_filter: &[f32]) -> Vec<f32> {
    let solved = conjugate_gradient(row, compensation_filter);
    let centre = solved.len() / 2;
    let low = centre.saturating_sub(2);
    let high = (centre + 2).min(solved.len() - 1);
    let has_negatives = solved[low..=high].iter().any(|v| *v < 0.0);
    if has_negatives { row.to_vec() } else { solved }
}

/// `computeProjectionsAutocorrelation`: the whitened frame is projected along the directions and
/// the autocorrelation of every projection is compensated and cut to the size of the spectrum.
pub fn compute_projections_autocorrelation(grey: &Img, angles: &[ProjectionAngle], ps_size: usize, compensation_factor: f64) -> Img {
    let (whitened_x, whitened_y) = whiten_image(grey);
    let projections = project_gradients(&whitened_x, &whitened_y, angles);
    let width = ps_size * 2 + 1;
    let mut ac_projections = Img::new(width, projections.height, 1);
    let mut compensation_filter = vec![0.0f32; width];
    if compensation_factor > 0.0 {
        let centre = width / 2;
        let mut sum = 0.0f64;
        for (i, value) in compensation_filter.iter_mut().enumerate() {
            let distance = ((i as i64 - centre as i64).abs() as f64) + 1.0;
            *value = (1.0 / distance.powf(compensation_factor)) as f32;
            sum += f64::from(*value);
        }
        crate::parx::each_mut(&mut (compensation_filter)[..], |value| {
            *value = (f64::from(*value) / sum) as f32;
        });
    }
    for j in 0..projections.height {
        let mut line: Vec<f32> = (0..projections.width).map(|i| projections.at(i, j, 0)).filter(|v| !v.is_nan()).collect();
        if line.is_empty() {
            continue;
        }
        let mean: f32 = line.iter().sum::<f32>() / line.len() as f32;
        crate::parx::each_mut(&mut (line)[..], |value| {
            *value -= mean;
        });
        let norm: f32 = line.iter().map(|v| v * v).sum::<f32>().sqrt();
        if norm > 0.0 {
            crate::parx::each_mut(&mut (line)[..], |value| {
                *value /= norm;
            });
        }
        let mut autocorrelation = compute_autocorrelation(&line, ps_size);
        if compensation_factor > 0.0 {
            autocorrelation = deconvolve_autocorrelation(&autocorrelation, &compensation_filter);
        }
        let start = autocorrelation.len() / 2 - width / 2;
        for x in 0..width {
            ac_projections.set(x, j, 0, autocorrelation[(start + x).min(autocorrelation.len() - 1)]);
        }
    }
    ac_projections
}

/// `circularMedianFilter`: every column is replaced by the median of the window of rows that
/// wraps around.
pub fn circular_median_filter(image: &mut Img, size: usize) {
    if size == 0 {
        return;
    }
    let copy = image.clone();
    let mut window = vec![0.0f32; size];
    for y in 0..image.height {
        for x in 0..image.width {
            crate::parx::each_mut_enum(&mut (window)[..], |s, value| {
                let yy = (y + s + image.height - size / 2) % image.height;
                *value = copy.at(x, yy, 0);
            });
            crate::parx::sort_stable(&mut window[..], |a, b| a.total_cmp(b));
            let median = if size % 2 == 1 { window[size / 2] } else { (window[size / 2 - 1] + window[size / 2]) / 2.0 };
            image.set(x, y, 0, median);
        }
    }
}

/// `adjustAutocorrelations`, Algorithm 4: the autocorrelation of every direction is cut at the
/// support of the kernel, shifted so its value on the border is zero, clipped, normalised and,
/// when asked, smoothed across the directions.
pub fn adjust_autocorrelations(ac_projections: &Img, support: &[i32], median_filter: bool) -> Img {
    let (width, height) = (ac_projections.width, ac_projections.height);
    let mut corrected = Img::new(width, height, 1);
    crate::parx::simd(|| {
        for y in 0..height {
            let cut = (width as i32 / 2 - support.get(y).copied().unwrap_or(0)) as usize;
            let cut = cut.min(width - 1);
            let cut_value = ac_projections.at(cut, y, 0);
            let mut sum = 0.0f32;
            for x in 0..width {
                let value = if x <= cut || x >= width - 1 - cut { 0.0 } else { (ac_projections.at(x, y, 0) - cut_value).max(0.0) };
                corrected.set(x, y, 0, value);
                sum += value;
            }
            if sum != 0.0 {
                for x in 0..width {
                    corrected.set(x, y, 0, corrected.at(x, y, 0) / sum);
                }
            }
        }
    });
    if median_filter {
        let size = (2.0 * (height as f64).sqrt()).round().max(1.0) as usize;
        circular_median_filter(&mut corrected, size);
    }
    corrected
}

/// `initialSupportEstimation`, Algorithm 3: the support starts at the first local minimum of
/// every autocorrelation and then the Lipschitz constraint of the paper smooths it.
pub fn initial_support_estimation(ac_projections: &Img) -> Vec<i32> {
    let (width, height) = (ac_projections.width, ac_projections.height);
    let max_slope = 20.0 / 700.0;
    let mut support = vec![0i32; height];
    crate::parx::each_mut_enum(&mut (support)[..], |j, slot| {
        let mut best = f32::INFINITY;
        let mut best_index = width as i32 / 2;
        for offset in 0..width / 2 {
            let value = ac_projections.at(width / 2 + offset, j, 0);
            if value < best {
                best = value;
                best_index = offset as i32;
            }
        }
        *slot = best_index;
    });
    let mut current: Vec<f64> = vec![width as f64 / 2.0; height];
    crate::parx::simd(|| {
        for j in 0..height {
            if f64::from(support[j]) < current[j] {
                current[j] = f64::from(support[j]);
                for yy in 1..=(height / 2) {
                    let minimum_value = f64::from(support[j]) + yy as f64 * max_slope;
                    let previous = (j + height - yy) % height;
                    current[previous] = current[previous].min(minimum_value);
                    let next = (j + yy) % height;
                    current[next] = current[next].min(minimum_value);
                }
            }
        }
    });
    crate::parx::each_mut_zip(&mut (support)[..], &(current)[..], |value, minimum| {
        *value = minimum.ceil() as i32;
    });
    support
}

/// `reconstructPowerspectrum`: every compensated autocorrelation gives the slices of the two
/// dimensional spectrum that its direction meets, the continuous value of frequency being read
/// off the discrete array of the projection.
pub fn reconstruct_power_spectrum(ac_projections: &Img, angles: &[ProjectionAngle], ps_size: usize) -> Img {
    let width = ps_size * 2 + 1;
    let mut power_spectrum = Img::new(width, width, 1);
    for (j, direction) in angles.iter().enumerate() {
        let mut row: Vec<Complex> =
            crate::parx::collect_range(ac_projections.width, |x| Complex::new(f64::from(ac_projections.at(x, j, 0)), 0.0));
        fft::fft(&mut row);
        let mut slice: Vec<f32> = crate::parx::map_collect(&row[..], |c| c.norm() as f32);
        let normalizer = slice[0];
        if normalizer != 0.0 {
            crate::parx::each_mut(&mut (slice)[..], |value| {
                *value /= normalizer;
            });
        }
        // fftshift
        slice = shift_forward(&slice, ac_projections.width);
        for i in 1..ps_size + 1 {
            let x_offset = i as i32 * direction.x;
            let y_offset = i as i32 * direction.y;
            if x_offset.abs() > ps_size as i32 || y_offset.abs() > ps_size as i32 {
                break;
            }
            let slice_offset = x_offset.abs().max(y_offset.abs()) as usize;
            let value = slice[(ps_size + slice_offset).min(slice.len() - 1)];
            let x = (ps_size as i32 + x_offset) as usize;
            let y = (ps_size as i32 + y_offset) as usize;
            power_spectrum.set(x, y, 0, value);
            let x = (ps_size as i32 - x_offset) as usize;
            let y = (ps_size as i32 - y_offset) as usize;
            power_spectrum.set(x, y, 0, value);
        }
    }
    power_spectrum.set(ps_size, ps_size, 0, 1.0);
    power_spectrum
}

/// One row of `img_t::fftshift`: the halves are swapped, the sample that lands on the origin
/// being the one at `(w + 1) / 2`.
fn shift_forward(line: &[f32], width: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; width];
    let half = width.div_ceil(2);
    let other = width - half;
    out[..other].copy_from_slice(&line[half..half + other]);
    out[other..].copy_from_slice(&line[..half]);
    out
}

/// One row of `img_t::ifftshift`, the inverse of [`shift_forward`] on a line.
fn shift_backward(line: &[f32], width: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; width];
    let half = width.div_ceil(2);
    let other = width - half;
    out[..half].copy_from_slice(&line[other..other + half]);
    out[half..].copy_from_slice(&line[..other]);
    out
}

/// `singlePhaseRetrieval`, Algorithm 6: a magnitude and a random phase are turned into an image
/// that only lives in the top left corner of the kernel size, the support constraint being what
/// separates the kernel from its mirror.
pub fn single_phase_retrieval(magnitude: &Img, kernel_size: usize, iterations: usize, rng: &mut Rng) -> Img {
    let (w, h) = (magnitude.width, magnitude.height);
    let alpha = 0.95f64;
    let beta_start = 0.75f64;
    let mut spectrum: Vec<Complex> = (0..w * h)
        .map(|i| {
            let phase = (rng.unit() * 2.0 - 1.0) * std::f64::consts::PI;
            let m = f64::from(magnitude.data[i]);
            Complex::new(m * phase.cos(), m * phase.sin())
        })
        .collect();
    fft::ifft2(&mut spectrum, w, h);
    let mut g: Vec<f64> = crate::parx::map_collect(&spectrum[..], |c| c.re);
    let mut g2 = g.clone();
    for m in 0..iterations {
        let step = m as f64 / 7.0;
        let beta = beta_start + (1.0 - beta_start) * (1.0 - (-step.powi(3)).exp());
        let mut transformed: Vec<Complex> = crate::parx::map_collect(&g[..], |&v| Complex::new(v, 0.0));
        fft::fft2(&mut transformed, w, h);
        crate::parx::each_mut_enum(&mut (transformed)[..], |i, value| {
            let magnitude_i = f64::from(magnitude.data[i]);
            let module = alpha * magnitude_i + (1.0 - alpha) * value.norm();
            let phase = value.arg();
            *value = Complex::new(module * phase.cos(), module * phase.sin());
        });
        fft::ifft2(&mut transformed, w, h);
        for (i, value) in transformed.iter().enumerate() {
            g2[i] = value.re;
        }
        let relaxed: Vec<f64> = g2.iter().zip(&g).map(|(a, b)| 2.0 * a - b).collect();
        for y in 0..h {
            for x in 0..w {
                let index = y * w + x;
                let outside = x >= kernel_size || y >= kernel_size;
                let constraint = relaxed[index] < 0.0 || outside;
                g[index] = if constraint { beta * g[index] + (1.0 - 2.0 * beta) * g2[index] } else { g2[index] };
            }
        }
    }
    let mut kernel = Img::new(kernel_size, kernel_size, 1);
    for y in 0..kernel_size {
        for x in 0..kernel_size {
            kernel.set(x, y, 0, g2[y * w + x].max(0.0) as f32);
        }
    }
    normalize_plane(&mut kernel);
    crate::parx::each_mut(&mut (kernel.data)[..], |value| {
        if *value < 1.0 / 255.0 {
            *value = 0.0;
        }
    });
    normalize_plane(&mut kernel);
    kernel
}

/// `img_t::normalize`: every sample divided by the sum.
fn normalize_plane(image: &mut Img) {
    let sum = image.sum();
    if sum != 0.0 {
        crate::parx::each_mut(&mut (image.data)[..], |value| {
            *value /= sum;
        });
    }
}

/// `centerKernel` of `phaseRetrieval.cpp`: the kernel is rolled so its centre of mass sits in
/// the middle, the roll wrapping around.
pub fn center_kernel_wrapping(kernel: &mut Img) {
    let mut dx = 0.0f32;
    let mut dy = 0.0f32;
    for y in 0..kernel.height {
        for x in 0..kernel.width {
            dx += kernel.at(x, y, 0) * x as f32;
            dy += kernel.at(x, y, 0) * y as f32;
        }
    }
    dx = dx.round();
    dy = dy.round();
    let copy = kernel.clone();
    let (w, h) = (kernel.width, kernel.height);
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                let nx = (x as i32 + dx as i32 + (w as i32 / 2 + 1)).rem_euclid(w as i32) as usize;
                let ny = (y as i32 + dy as i32 + (h as i32 / 2 + 1)).rem_euclid(h as i32) as usize;
                kernel.set(x, y, 0, copy.at(nx, ny, 0));
            }
        }
    });
}

/// `utils::add_padding`: the plane is grown by the half size of the kernel, the borders being
/// mirrored.
fn add_padding(image: &Img, half_w: usize, half_h: usize) -> Img {
    let mut out = Img::new(image.width + half_w * 2, image.height + half_h * 2, image.depth);
    for y in 0..image.height {
        for x in 0..image.width {
            for l in 0..image.depth {
                out.set(x + half_w, y + half_h, l, image.at(x, y, l));
            }
        }
    }
    for y in 0..half_h {
        for x in 0..out.width {
            for l in 0..out.depth {
                out.set(x, y, l, out.at(x, 2 * half_h - y, l));
                out.set(x, out.height - 1 - y, l, out.at(x, out.height - 1 - 2 * half_h + y, l));
            }
        }
    }
    for y in 0..out.height {
        for x in 0..half_w {
            for l in 0..out.depth {
                out.set(x, y, l, out.at(2 * half_w - x, y, l));
                out.set(out.width - 1 - x, y, l, out.at(out.width - 1 - 2 * half_w + x, y, l));
            }
        }
    }
    out
}

/// `utils::remove_padding`: the padding is cut away again.
fn remove_padding(image: &Img, half_w: usize, half_h: usize) -> Img {
    let mut out = Img::new(image.width - half_w * 2, image.height - half_h * 2, image.depth);
    for y in 0..out.height {
        for x in 0..out.width {
            for l in 0..out.depth {
                out.set(x, y, l, image.at(x + half_w, y + half_h, l));
            }
        }
    }
    out
}

/// `deconvolve::sb_deconvolve` for a single plane, with the parameters `deconvBregman` passes
/// it: the Split Bregman loop starts at `beta_0`, multiplies it by `beta_factor` and stops at
/// `max_beta`.
///
/// `deconvBregman` calls it with `beta_0 = 400` and `max_beta = 256`, so the loop body never
/// runs and the estimate stays the image it came in with. That is what the reference does and
/// the port keeps it.
#[allow(clippy::too_many_arguments)] // the parameters are the call contract of the kernel
pub fn sb_deconvolve_plane(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    lambda: f64,
    beta_0: f64,
    beta_factor: f64,
    max_beta: f64,
    iters: usize,
) -> Vec<f32> {
    let kernel_image = Img { width: kernel_size, height: kernel_size, depth: 1, data: kernel.to_vec() };
    let kernel_sum: f32 = kernel.iter().sum();
    let mut estimate: Vec<f64> = crate::parx::map_collect(image, |&v| f64::from(v));
    if kernel_sum == 0.0 {
        return image.to_vec();
    }
    // `K_otf.padcirc(K); K_otf.map(K_otf * K.d / K.sum()); K_otf.fft(K_otf);`
    let mut plane = Img::new(width, height, 1);
    plane.padcirc(&kernel_image);
    crate::parx::each_mut(&mut (plane.data)[..], |value| {
        *value /= kernel_sum;
    });
    let mut transfer: Vec<Complex> = crate::parx::map_collect(&plane.data[..], |&v| Complex::new(f64::from(v), 0.0));
    fft::fft2(&mut transfer, width, height);
    let mut observed: Vec<Complex> = crate::parx::map_collect(&estimate[..], |&v| Complex::new(v, 0.0));
    fft::fft2(&mut observed, width, height);
    let mut dx = Img::new(3, 3, 1);
    dx.set(1, 1, 0, -1.0);
    dx.set(2, 1, 0, 1.0);
    let mut dy = Img::new(3, 3, 1);
    dy.set(1, 1, 0, -1.0);
    dy.set(1, 2, 0, 1.0);
    let wide = |v: Vec<crate::fftwf::C32>| -> Vec<Complex> { v.iter().map(|c| Complex::new(f64::from(c.re), f64::from(c.im))).collect() };
    let dx_otf = wide(psf2otf(&dx, width, height).data);
    let dy_otf = wide(psf2otf(&dy, width, height).data);
    let kf: Vec<Complex> = transfer.iter().zip(&observed).map(|(k, f)| k.conj() * *f).collect();
    let ksq: Vec<f64> = crate::parx::map_collect(&transfer[..], |k| k.norm_sq());
    let dxdysq: Vec<f64> = dx_otf.iter().zip(&dy_otf).map(|(a, b)| a.norm_sq() + b.norm_sq()).collect();
    let mut beta = beta_0;
    let mut work: Vec<f64> = vec![0.0f64; width * height];
    while beta < max_beta {
        let gamma = beta / lambda;
        let denom: Vec<f64> = ksq.iter().zip(&dxdysq).map(|(a, b)| a + gamma * b).collect();
        for _ in 0..iters {
            let gradient_x = forward_difference_x(&estimate, width, height);
            let gradient_y = forward_difference_y(&estimate, width, height);
            let mut wx = vec![0.0f64; width * height];
            let mut wy = vec![0.0f64; width * height];
            crate::parx::each_mut_enum2(&mut wx[..width * height], &mut wy[..width * height], |i, wx_at, wy_at| {
                let magnitude = gradient_x[i].hypot(gradient_y[i]);
                let shrink = 1.0 - 1.0 / (beta * magnitude).max(1.0);
                (*wx_at) = gradient_x[i] * shrink;
                (*wy_at) = gradient_y[i] * shrink;
            });
            let adjoint = divergence_backward(&wx, &wy, width, height);
            crate::parx::each_mut_zip(&mut (work)[..], &(adjoint)[..], |value, &a| {
                *value = -a;
            });
            let mut spectrum: Vec<Complex> = crate::parx::map_collect(&work[..], |&v| Complex::new(v, 0.0));
            fft::fft2(&mut spectrum, width, height);
            crate::parx::each_mut_enum(&mut spectrum[..width * height], |i, spectrum_at| {
                let numerator = kf[i] + (*spectrum_at) * gamma;
                let d = denom[i];
                (*spectrum_at) = Complex::new(numerator.re / d, numerator.im / d);
            });
            fft::ifft2(&mut spectrum, width, height);
            crate::parx::each_mut_zip(&mut (estimate)[..], &(spectrum)[..], |value, sample| {
                *value = sample.re;
            });
        }
        beta *= beta_factor;
    }

    crate::parx::map_collect(&estimate[..], |&v| v as f32)
}

/// The forward difference along the rows, the `gradient_x` of the crate's Bregman solver.
fn forward_difference_x(image: &[f64], width: usize, height: usize) -> Vec<f64> {
    let mut out = vec![0.0f64; width * height];
    crate::parx::chunks_mut_enum(&mut (out)[..], width, |y, row_out| {
        if y >= height {
            return;
        }
        for x in 0..width.saturating_sub(1) {
            row_out[x] = image[y * width + x + 1] - image[y * width + x];
        }
    });
    out
}

/// The forward difference along the columns, the `gradient_y` of the crate's Bregman solver.
fn forward_difference_y(image: &[f64], width: usize, height: usize) -> Vec<f64> {
    let mut out = vec![0.0f64; width * height];
    for y in 0..height.saturating_sub(1) {
        for x in 0..width {
            out[y * width + x] = image[(y + 1) * width + x] - image[y * width + x];
        }
    }
    out
}

/// The adjoint of the two differences above, the `divergence` of the crate's Bregman solver.
fn divergence_backward(gx: &[f64], gy: &[f64], width: usize, height: usize) -> Vec<f64> {
    let mut out = vec![0.0f64; width * height];
    if width < 2 || height < 2 {
        return out;
    }
    crate::parx::chunks_mut_enum(&mut (out)[..], width, |y, row_out| {
        if y >= height {
            return;
        }
        for x in 0..width {
            let mut value = 0.0;
            if x > 0 {
                value -= gx[y * width + x];
            }
            if x + 1 < width {
                value += gx[y * width + x + 1];
            }
            if y > 0 {
                value -= gy[y * width + x];
            }
            if y + 1 < height {
                value += gy[(y + 1) * width + x];
            }
            row_out[x] = value;
        }
    });
    crate::parx::each_mut(&mut (out)[..], |value| {
        *value = -*value;
    });
    out
}

/// `evaluateKernel`, Algorithm 5: the patch is padded, tapered, deconvolved with the candidate
/// kernel and scored by the ratio of the l1 and l2 norms of the gradient of the result.
pub fn evaluate_kernel(kernel: &Img, blurred_patch: &Img, deconvolution_weight: f64) -> f32 {
    let half_w = kernel.width / 2;
    let half_h = kernel.height / 2;
    let padded = add_padding(blurred_patch, half_w, half_h);
    // `edgetaper(padded, intermediate, kernel, 4)`: the blend, four times over.
    let mut tapered = padded.clone();
    for _ in 0..4 {
        tapered = edgetaper(&tapered, kernel);
    }
    // deconvBregman(u, f, K, numIter, lambda, beta = 400) for a single plane.
    let deconvolved = sb_deconvolve_plane(
        &tapered.data,
        tapered.width,
        tapered.height,
        &kernel.data,
        kernel.width,
        2.0 / deconvolution_weight,
        400.0,
        2.0 * std::f64::consts::SQRT_2,
        2f64.powf(8.0),
        1,
    );
    let deconvolved = Img { width: tapered.width, height: tapered.height, depth: 1, data: deconvolved };
    let deconv = remove_padding(&deconvolved, half_w, half_h);
    let mut norm_l1 = 0.0f64;
    let mut norm_l2_squared = 0.0f64;
    for y in 1..deconv.height {
        for x in 1..deconv.width {
            let dx = f64::from(deconv.at(x, y, 0)) - f64::from(deconv.at(x - 1, y, 0));
            let dy = f64::from(deconv.at(x, y, 0)) - f64::from(deconv.at(x, y - 1, 0));
            let norm = (dx * dx + dy * dy).sqrt();
            norm_l1 += norm;
            norm_l2_squared += norm * norm;
        }
    }
    if norm_l2_squared == 0.0 {
        return f32::INFINITY;
    }
    (norm_l1 / norm_l2_squared.sqrt()) as f32
}

/// `phaseRetrieval`, Algorithm 5: `tries` kernels are drawn from the power spectrum and the one
/// that scores best, and its mirror, is kept.
pub fn phase_retrieval(blurred_patch: &Img, power_spectrum: &Img, kernel_size: usize, opts: &BlindSiOptions) -> Img {
    let mut magnitude = Img::new(power_spectrum.width, power_spectrum.height, 1);
    crate::parx::each_mut_zip(&mut (magnitude.data)[..], &(power_spectrum.data)[..], |m, p| {
        *m = p.max(0.0).sqrt();
    });
    // magnitude.ifftshift(): each row of a square plane, then each column.
    let mut unshifted = Img::new(magnitude.width, magnitude.height, 1);
    {
        let mut rows = Vec::with_capacity(magnitude.height);
        for y in 0..magnitude.height {
            let row: Vec<f32> = crate::parx::collect_range(magnitude.width, |x| magnitude.at(x, y, 0));
            rows.push(shift_backward(&row, magnitude.width));
        }
        let mut columns = vec![vec![0.0f32; magnitude.height]; magnitude.width];
        for x in 0..magnitude.width {
            let column: Vec<f32> = crate::parx::collect_range(magnitude.height, |y| rows[y][x]);
            columns[x].copy_from_slice(&shift_backward(&column, magnitude.height));
        }
        for (x, column) in columns.iter().enumerate() {
            for (y, &v) in column.iter().enumerate() {
                unshifted.set(x, y, 0, v);
            }
        }
    }
    let mut rng = Rng::new(opts.seed);
    let mut best_score = f32::INFINITY;
    let mut best_kernel = Img::new(kernel_size, kernel_size, 1);
    for _ in 0..opts.tries {
        let mut kernel = single_phase_retrieval(&unshifted, kernel_size, opts.inner_iterations, &mut rng);
        center_kernel_wrapping(&mut kernel);
        let mut mirrored = Img::new(kernel.width, kernel.height, 1);
        for y in 0..kernel.height {
            for x in 0..kernel.width {
                mirrored.set(x, y, 0, kernel.at(kernel.width - 1 - x, kernel.height - 1 - y, 0));
            }
        }
        let score = evaluate_kernel(&kernel, blurred_patch, opts.intermediate_weight);
        let score_mirror = evaluate_kernel(&mirrored, blurred_patch, opts.intermediate_weight);
        let (score, candidate) = if score_mirror < score { (score_mirror, mirrored) } else { (score, kernel) };
        // The comparison is strict, so with equal scores the first kernel of the round stays,
        // which is what the reference does per thread.
        if score < best_score {
            best_score = score;
            best_kernel = candidate;
        }
    }
    best_kernel
}

/// `reestimateKernelSupport`: the support of the kernel that came out, read off the
/// autocorrelation of its projections.
pub fn reestimate_kernel_support(kernel: &Img, angles: &[ProjectionAngle], ac_radius: usize) -> Vec<i32> {
    let projections = project_intensity(kernel, angles);
    let transposed = transpose(&projections);
    let mut support = vec![0i32; angles.len()];
    let threshold = 5e-2f32;
    crate::parx::each_mut_enum(&mut (support)[..], |j, slot| {
        let mut projection = vec![0.0f32; transposed.height];
        crate::parx::each_mut_enum(&mut (projection)[..], |i, value| {
            let sample = transposed.at(j, i, 0);
            *value = if sample.is_nan() { 0.0 } else { sample };
        });
        let autocorrelation = compute_autocorrelation_small_support(&projection, ac_radius);
        let max = autocorrelation.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut cursor = autocorrelation.len() - 1;
        while cursor > autocorrelation.len() / 2 && autocorrelation[cursor] < max * threshold {
            cursor -= 1;
        }
        cursor += 1;
        *slot = (cursor as i64 - (autocorrelation.len() / 2) as i64) as i32;
    });
    support
}

/// `searchBlurredPatch`: the window of the frame with the highest variance among the random
/// ones `samples` draws.
///
/// The reference draws its positions unbounded and would read outside a frame smaller than the
/// window; the port uses the smaller of the two as the window so a small frame keeps working.
pub fn search_blurred_patch(blurred: &Img, window_size: usize, samples: usize, rng: &mut Rng) -> Img {
    let window_size = window_size.min(blurred.width).min(blurred.height).max(1);
    let mut best = 0.0f64;
    let (mut best_x, mut best_y) = (0usize, 0usize);
    for _ in 0..samples {
        let x = ((blurred.width - window_size) as f64 * rng.unit()) as usize;
        let y = ((blurred.height - window_size) as f64 * rng.unit()) as usize;
        let mut mean = 0.0f64;
        for yy in 0..window_size {
            for xx in 0..window_size {
                mean += f64::from(blurred.at(x + xx, y + yy, 0));
            }
        }
        mean /= (window_size * window_size) as f64;
        let mut variance = 0.0f64;
        for yy in 0..window_size {
            for xx in 0..window_size {
                let delta = f64::from(blurred.at(x + xx, y + yy, 0)) - mean;
                variance += delta * delta;
            }
        }
        variance /= (window_size * window_size) as f64;
        if variance > best {
            best = variance;
            best_x = x;
            best_y = y;
        }
    }
    let mut window = Img::new(window_size, window_size, 1);
    for yy in 0..window_size {
        for xx in 0..window_size {
            window.set(xx, yy, 0, blurred.at(best_x + xx, best_y + yy, 0));
        }
    }
    window
}

/// `gf_kernel`, Algorithm 1: the rounds of support estimation, power spectrum reconstruction
/// and phase retrieval.
pub fn gf_kernel(image: &Img, opts: &BlindSiOptions, messages: &mut Vec<String>) -> Img {
    let kernel_size = opts.kernel_size;
    let mut grey = Img::new(image.width, image.height, 1);
    for i in 0..image.width * image.height {
        let mut sum = 0.0f32;
        for d in 0..image.depth {
            sum += image.data[i * image.depth + d];
        }
        grey.data[i] = sum / image.depth as f32;
    }
    messages.push("Grey image created".to_string());
    let mut rng = Rng::new(opts.seed);
    let patch = search_blurred_patch(&grey, 150, 100, &mut rng);
    messages.push("Blurred patch search complete".to_string());
    let angles = compute_projection_angle_set(kernel_size * 2);
    messages.push("Projection angle set computed".to_string());
    let ac_projections = compute_projections_autocorrelation(&grey, &angles, kernel_size * 2, opts.compensation_factor);
    let ac_radius = ac_projections.width / 2;
    messages.push("Projection autocorrelations computed".to_string());
    let mut support = initial_support_estimation(&ac_projections);
    messages.push("Initial support estimated".to_string());
    let mut kernel = Img::new(kernel_size, kernel_size, 1);
    for i in 0..opts.outer_iterations {
        messages.push(format!("Starting iter {} of {}: ", i, opts.outer_iterations));
        let corrected = adjust_autocorrelations(&ac_projections, &support, opts.median_filter);
        let power_spectrum = reconstruct_power_spectrum(&corrected, &angles, ac_radius);
        kernel = phase_retrieval(&patch, &power_spectrum, kernel_size, opts);
        support = reestimate_kernel_support(&kernel, &angles, ac_radius);
        messages.push(format!("Finished iter {} of {}", i, opts.outer_iterations));
    }
    kernel
}

/// the engine's spectral irregularity blind PSF estimation (`makepsf blind -si`).
///
/// `planes` holds the channel planes of the frame one after the other, as
/// [`astrot_core::Image`] does; the kernel comes back normalised to unit sum. The estimator has
/// no preprocessing of its own (the call to `preprocess_image` is commented out in
/// `gf_estimate_kernel`), so the frame is used as it is.
pub fn estimate_kernel_si(
    planes: &[f32],
    width: usize,
    height: usize,
    channels: usize,
    opts: &BlindSiOptions,
) -> Result<(Vec<f32>, BlindSiReport)> {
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
    if opts.tries == 0 || opts.outer_iterations == 0 {
        return Err(Error::param("blind_psf", "the estimation needs at least one round and one try"));
    }
    let mut interleaved = Img::new(width, height, channels);
    for (i, plane) in planes.chunks_exact(width * height).enumerate() {
        for (j, &v) in plane.iter().enumerate() {
            interleaved.data[j * channels + i] = v;
        }
    }
    let mut messages = Vec::new();
    messages.push("Spectral irregularity kernel estimation".to_string());
    let kernel = gf_kernel(&interleaved, opts, &mut messages);
    let angles = compute_projection_angle_set(opts.kernel_size * 2).len();
    Ok((kernel.data, BlindSiReport { kernel_size: kernel.width, angles, messages }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn star_field(width: usize, height: usize) -> Vec<f32> {
        let mut data = vec![0.01f32; width * height];
        let mut seed = 12345u64;
        for _ in 0..40 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let cx = ((seed >> 33) % width as u64) as f32;
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let cy = ((seed >> 33) % height as u64) as f32;
            for y in 0..height {
                for x in 0..width {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    data[y * width + x] += 0.8 * (-(dx * dx + dy * dy) / (2.0 * 0.9 * 0.9)).exp();
                }
            }
        }
        data
    }

    #[test]
    fn the_angle_set_holds_the_primitive_directions() {
        let angles = compute_projection_angle_set(8);
        assert!(angles.len() > 8, "the set walks more than one direction");
        assert!(angles.iter().any(|a| a.angle == 0.0), "the horizontal direction is there");
        assert!(angles.iter().any(|a| (a.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12), "and the vertical one");
        assert!(angles.iter().any(|a| a.angle < 0.0), "the mirrored half is there");
        // every pair is primitive: no direction is a multiple of another
        for a in &angles {
            let (x, y) = (a.x.abs(), a.y.abs());
            let mut m = 1;
            let mut d = 2;
            while d <= x.min(y) {
                if x % d == 0 && y % d == 0 {
                    m = d;
                }
                d += 1;
            }
            assert_eq!(m, 1, "the direction {x},{y} is not primitive");
        }
        // the angles come out sorted from pi/2 down to zero, then mirrored
        let half = angles.iter().position(|a| a.angle < 0.0).unwrap_or(angles.len());
        assert!(angles[..half].windows(2).all(|w| w[0].angle >= w[1].angle), "the half set is sorted");
    }

    #[test]
    fn the_projection_of_a_constant_frame_keeps_its_energy() {
        // `projectImage` accumulates the samples of every line and does not divide by how many
        // lines met there, so the sum of a projection is the energy of the frame.
        let image = Img::filled(32, 24, 1, 0.5);
        let angles = compute_projection_angle_set(8);
        let projections = project_intensity(&image, &angles);
        assert_eq!(projections.height, angles.len());
        let energy = 32.0 * 24.0 * 0.5;
        for j in 0..projections.height {
            let values: Vec<f32> = (0..projections.width).map(|i| projections.at(i, j, 0)).filter(|v| !v.is_nan()).collect();
            assert!(!values.is_empty(), "every direction sees the frame");
            let sum: f32 = values.iter().sum();
            assert!((sum - energy).abs() < 1e-2, "direction {j} holds {sum} instead of {energy}");
            assert!(values.iter().all(|v| *v >= 0.0), "no negative sample: {values:?}");
        }
    }

    #[test]
    fn the_autocorrelation_of_a_peak_is_a_peak() {
        let mut line = vec![0.0f32; 64];
        line[32] = 1.0;
        let ac = compute_autocorrelation(&line, 8);
        assert_eq!(ac.len(), 17);
        assert!(ac[8] > 0.0, "the centre holds the energy");
        assert_eq!(ac[0], 0.0);
        assert_eq!(ac[16], 0.0);
        // symmetric by construction
        for i in 0..8 {
            assert!((ac[8 - i] - ac[8 + i]).abs() < 1e-9);
        }
    }

    #[test]
    fn the_conjugate_gradient_solves_a_toeplitz_system() {
        // convolve with a symmetric three tap filter and check that the solve comes back
        // `deconvolveAutocorrelation` passes a filter as long as the row it solves for.
        let filter = [0.05f32, 0.1, 0.2, 0.3, 0.6, 0.3, 0.2, 0.1, 0.05];
        let mut expected = vec![0.0f32; 9];
        expected[4] = 1.0;
        let mut b = vec![0.0f32; 9];
        convolve_filter(&mut b, &expected, &filter);
        let solved = conjugate_gradient(&b, &filter);
        assert!(solved.iter().all(|v| v.is_finite()));
        assert!(solved[4] > 0.0, "the peak comes back");
        // the residual is small everywhere the filter is not degenerate
        let mut check = vec![0.0f32; 9];
        convolve_filter(&mut check, &solved, &filter);
        for (a, b) in check.iter().zip(&b) {
            assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        }
    }

    #[test]
    fn the_median_filter_wraps_around_the_column() {
        let mut image = Img::new(1, 5, 1);
        for y in 0..5 {
            image.set(0, y, 0, [10.0, 1.0, 10.0, 10.0, 10.0][y]);
        }
        circular_median_filter(&mut image, 3);
        // the single low sample is a neighbour of nothing low, so it is smoothed away
        assert!(image.at(0, 1, 0) > 5.0, "{}", image.at(0, 1, 0));
    }

    #[test]
    fn the_power_spectrum_has_a_unit_dc() {
        let angles = compute_projection_angle_set(4);
        let mut ac = Img::new(9, angles.len(), 1);
        for y in 0..ac.height {
            for x in 0..ac.width {
                let distance = (x as i32 - 4).abs() as f32;
                ac.set(x, y, 0, (-distance * distance / 4.0).exp());
            }
        }
        let spectrum = reconstruct_power_spectrum(&ac, &angles, 4);
        assert_eq!((spectrum.width, spectrum.height), (9, 9));
        assert_eq!(spectrum.at(4, 4, 0), 1.0, "the DC is one");
        assert!(spectrum.data.iter().all(|v| v.is_finite() && *v >= 0.0));
    }

    #[test]
    fn the_shifts_walk_the_way_the_reference_does() {
        // for a line of five samples the origin moves from 0 to 3 = (5 + 1) / 2
        let line = [0.0f32, 1.0, 2.0, 3.0, 4.0];
        assert_eq!(shift_forward(&line, 5), vec![3.0, 4.0, 0.0, 1.0, 2.0]);
        assert_eq!(shift_backward(&line, 5), vec![2.0, 3.0, 4.0, 0.0, 1.0]);
        // an even length moves the origin by half the width
        let even = [0.0f32, 1.0, 2.0, 3.0];
        assert_eq!(shift_forward(&even, 4), vec![2.0, 3.0, 0.0, 1.0]);
        assert_eq!(shift_backward(&even, 4), vec![2.0, 3.0, 0.0, 1.0]);
        // the two are inverse of one another
        for width in 3..12 {
            let line: Vec<f32> = (0..width).map(|i| i as f32).collect();
            assert_eq!(shift_backward(&shift_forward(&line, width), width), line, "width {width}");
        }
    }

    #[test]
    fn the_phase_retrieval_returns_a_normalised_kernel() {
        let angles = compute_projection_angle_set(4);
        let mut ac = Img::new(9, angles.len(), 1);
        for y in 0..ac.height {
            for x in 0..ac.width {
                let distance = (x as i32 - 4).abs() as f32;
                ac.set(x, y, 0, (-distance * distance / 2.0).exp());
            }
        }
        let spectrum = reconstruct_power_spectrum(&ac, &angles, 4);
        let patch = Img::filled(16, 16, 1, 0.5);
        // the reference runs 300 iterations of the retrieval; a few dozen leave the estimate
        // leaning on the support constraint and on a negative block, so the test uses the
        // number the command uses.
        let opts = BlindSiOptions { kernel_size: 7, inner_iterations: 200, tries: 2, ..BlindSiOptions::default() };
        let kernel = phase_retrieval(&patch, &spectrum, 7, &opts);
        assert_eq!((kernel.width, kernel.height), (7, 7));
        assert!(kernel.data.iter().all(|v| v.is_finite() && *v >= 0.0));
        let sum: f32 = kernel.data.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "the kernel is normalised, sum {sum}");
        // the support constraint puts everything outside the seven taps at zero and the
        // threshold of 1/255 keeps a compact blob
        assert!(kernel.data.iter().filter(|v| **v > 0.0).count() >= 3, "{:?}", kernel.data);
    }

    #[test]
    fn the_score_deconvolution_leaves_the_patch_alone() {
        // `deconvBregman` starts beta at 400 while `sb_deconvolve` stops at 256, so the loop
        // body never runs and the patch comes back as it went in: the score of a kernel is the
        // one of its tapered patch, and the taper is what makes two kernels score differently.
        let mut patch = Img::new(8, 8, 1);
        for y in 0..8 {
            for x in 0..8 {
                patch.set(x, y, 0, ((x * 7 + y * 3) % 5) as f32 * 0.1);
            }
        }
        let untouched = sb_deconvolve_plane(&patch.data, 8, 8, &[1.0], 1, 2.0 / 3000.0, 400.0, 2.0 * std::f64::consts::SQRT_2, 256.0, 1);
        assert_eq!(untouched, patch.data, "a beta above the ceiling leaves the estimate alone");

        let mut kernel = Img::new(3, 3, 1);
        for y in 0..3 {
            for x in 0..3 {
                kernel.set(x, y, 0, 1.0 / 9.0);
            }
        }
        // the same score computed without the deconvolution step
        let padded = add_padding(&patch, 1, 1);
        let mut tapered = padded.clone();
        for _ in 0..4 {
            tapered = edgetaper(&tapered, &kernel);
        }
        let deconv = remove_padding(&tapered, 1, 1);
        let mut norm_l1 = 0.0f64;
        let mut norm_l2_squared = 0.0f64;
        for y in 1..deconv.height {
            for x in 1..deconv.width {
                let dx = f64::from(deconv.at(x, y, 0)) - f64::from(deconv.at(x - 1, y, 0));
                let dy = f64::from(deconv.at(x, y, 0)) - f64::from(deconv.at(x, y - 1, 0));
                let norm = (dx * dx + dy * dy).sqrt();
                norm_l1 += norm;
                norm_l2_squared += norm * norm;
            }
        }
        let expected = (norm_l1 / norm_l2_squared.sqrt()) as f32;
        let score = evaluate_kernel(&kernel, &patch, 3000.0);
        assert!(score.is_finite() && score > 0.0, "{score}");
        assert!((score - expected).abs() < 1e-4, "the deconvolution adds nothing: {score} vs {expected}");
    }

    #[test]
    fn the_estimation_runs_end_to_end() {
        let (w, h) = (160usize, 160usize);
        let data = star_field(w, h);
        let opts = BlindSiOptions { kernel_size: 9, inner_iterations: 30, tries: 2, outer_iterations: 1, ..BlindSiOptions::default() };
        let (kernel, report) = estimate_kernel_si(&data, w, h, 1, &opts).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(kernel.len(), 9 * 9);
        assert_eq!(report.kernel_size, 9);
        assert!(report.angles > 8, "{}", report.angles);
        assert!(kernel.iter().all(|v| v.is_finite() && *v >= 0.0));
        let sum: f32 = kernel.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "the kernel is normalised, sum {sum}");
        for expected in [
            "Spectral irregularity kernel estimation",
            "Grey image created",
            "Blurred patch search complete",
            "Projection angle set computed",
            "Projection autocorrelations computed",
            "Initial support estimated",
        ] {
            assert!(report.messages.iter().any(|m| m.contains(expected)), "{expected} missing: {:?}", report.messages);
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_kernel() {
        let (w, h) = (170usize, 150usize);
        let data = star_field(w, h);
        let opts = BlindSiOptions { kernel_size: 7, inner_iterations: 20, tries: 2, outer_iterations: 1, ..BlindSiOptions::default() };
        let (first, _) = estimate_kernel_si(&data, w, h, 1, &opts).unwrap();
        let (second, _) = estimate_kernel_si(&data, w, h, 1, &opts).unwrap();
        assert_eq!(first, second, "the fixed seed makes the port reproducible");
        let other = BlindSiOptions { seed: 7, ..opts };
        let (third, _) = estimate_kernel_si(&data, w, h, 1, &other).unwrap();
        assert_ne!(first, third, "another seed draws another phase");
    }

    #[test]
    fn the_estimator_refuses_what_it_cannot_do() {
        let data = vec![0.3f32; 64 * 64];
        let even = BlindSiOptions { kernel_size: 8, ..BlindSiOptions::default() };
        assert!(estimate_kernel_si(&data, 64, 64, 1, &even).is_err());
        let huge = BlindSiOptions { kernel_size: 65, ..BlindSiOptions::default() };
        assert!(estimate_kernel_si(&data, 64, 64, 1, &huge).is_err());
        assert!(estimate_kernel_si(&data, 64, 64, 2, &BlindSiOptions::default()).is_err());
        let no_tries = BlindSiOptions { tries: 0, ..BlindSiOptions::default() };
        assert!(estimate_kernel_si(&data, 64, 64, 1, &no_tries).is_err());
    }

    #[test]
    fn the_bregman_loop_runs_when_the_start_is_below_the_ceiling() {
        // The same solver with a start the ceiling allows does deconvolve, which is what makes
        // the no-op above a property of the parameters and not of the solver.
        let (w, h) = (16usize, 16usize);
        let mut image = vec![0.2f32; w * h];
        image[w * 8 + 8] = 1.0;
        let kernel = [0.0f32, 0.25, 0.0, 0.25, 0.0, 0.25, 0.0, 0.25, 0.0];
        let untouched = sb_deconvolve_plane(&image, w, h, &kernel, 3, 2.0 / 3000.0, 400.0, 2.0 * std::f64::consts::SQRT_2, 256.0, 1);
        assert_eq!(untouched, image);
        let deconvolved = sb_deconvolve_plane(&image, w, h, &kernel, 3, 2.0 / 3000.0, 1.0, 2.0 * std::f64::consts::SQRT_2, 256.0, 1);
        assert!(deconvolved.iter().all(|v| v.is_finite()));
        assert!(deconvolved.iter().zip(&image).any(|(a, b)| (a - b).abs() > 1e-6), "the solver does change the estimate when it runs");
    }

    #[test]
    fn a_small_frame_still_finds_its_patch() {
        let image = Img::filled(40, 30, 1, 0.4);
        let mut rng = Rng::new(1);
        let patch = search_blurred_patch(&image, 150, 5, &mut rng);
        assert_eq!((patch.width, patch.height), (30, 30), "the square window shrinks to the frame");
    }
}
