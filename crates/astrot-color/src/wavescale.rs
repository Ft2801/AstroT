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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
//
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
//
// This file reproduces the behaviour of NumPy, SciPy and Astropy (hosted at
// https://numpy.org, https://scipy.org, https://www.astropy.org), which are
// licensed under BSD-3-Clause.  Original copyright their respective authors.
// -----------------------------------------------------------------------------

use astrot_stats::platform;

/// `ImageBuffer.cpp`: the B3 spline kernel `[1, 4, 6, 4, 1] / 16`.
pub const B3: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];

/// Reference white of the D65 illuminant (`WavescaleHDRDialog.cpp`).
const D65: [f32; 3] = [0.950_47, 1.0, 1.088_83];

/// Which of the two families of a trous convolution is run.
///
/// The two differ in the border and in the accumulator, and the two go together: TStar
/// (`ImageBuffer::convolveSepReflect`) mirrors the image, so the sample at -1 is the one at +1
/// and the edge row is never repeated (SciPy's `mode="mirror"`), and it accumulates in `f32`;
/// the engine (`conv_sep_reflect`) asks SciPy for `mode="reflect"`, which repeats the edge sample,
/// and SciPy accumulates the taps in `f64`, rounding the result once per pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Convolution {
    /// Mirrored border, `f32` accumulator.
    #[default]
    Native,
    /// the engine with SciPy: repeated-edge border, `f64` accumulator.
    Scipy,
}

impl Convolution {
    /// The index a coordinate outside `[0, len)` reads.
    fn index(self, v: i64, len: usize) -> usize {
        match self {
            Convolution::Native => {
                let mut v = v;
                if v < 0 {
                    v = -v;
                }
                if v >= len as i64 {
                    v = 2 * len as i64 - 2 - v;
                }
                v.clamp(0, len as i64 - 1) as usize
            }
            Convolution::Scipy => {
                if len <= 1 {
                    return 0;
                }
                // The reflection has period `2 * len`: `a b c | c b a | a b c`.
                let m = v.rem_euclid(2 * len as i64) as usize;
                if m < len { m } else { 2 * len - 1 - m }
            }
        }
    }
}

/// One pass of a separable convolution along one axis, the taps `step` apart.
fn pass1d(src: &[f32], w: usize, h: usize, kernel: &[f32], step: usize, axis: Axis, conv: Convolution) -> Vec<f32> {
    let n = w * h;
    if src.len() < n || kernel.is_empty() || w == 0 || h == 0 {
        return src[..n].to_vec();
    }
    let center = kernel.len() / 2;
    let (outer, len) = match axis {
        Axis::X => (h, w),
        Axis::Y => (w, h),
    };
    let _ = outer;
    // Every output sample is its own sum over the taps, in the order of the kernel: the output
    // rows run on every core and the result is the one of the plain loops.
    let mut out = vec![0f32; n];
    crate::parx::chunks_mut_enum(&mut out[..], w, |row, line| {
        crate::parx::each_mut_enum(&mut (line)[..], |col, slot| {
            // `o` runs across the pass, `i` along it.
            let (o, i) = match axis {
                Axis::X => (row, col),
                Axis::Y => (col, row),
            };
            let at = |k: usize| -> usize {
                let off = (k as i64 - center as i64) * step as i64;
                let idx = conv.index(i as i64 + off, len);
                match axis {
                    Axis::X => o * w + idx,
                    Axis::Y => idx * w + o,
                }
            };
            *slot = match conv {
                Convolution::Native => {
                    let mut sum = 0f32;
                    for (k, kf) in kernel.iter().enumerate() {
                        sum += src[at(k)] * *kf;
                    }
                    sum
                }
                Convolution::Scipy => {
                    let mut sum = 0f64;
                    for (k, kf) in kernel.iter().enumerate() {
                        sum += f64::from(src[at(k)]) * f64::from(*kf);
                    }
                    sum as f32
                }
            };
        });
    });
    out
}

/// The axis a one dimensional pass runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    /// Along the width, row by row (SciPy axis 1).
    X,
    /// Along the height, column by column (SciPy axis 0).
    Y,
}

/// `ImageBuffer::convolveSepReflect` / `conv_sep_reflect`: separable convolution over rows then
/// columns, kernel taps spaced by `2^scale` (the "a trous" dilation) and edges reflected into
/// the image. Each pass is rounded to `f32` before the next one starts.
pub fn convolve_sep_reflect(src: &[f32], w: usize, h: usize, kernel: &[f32], scale: usize, conv: Convolution) -> Vec<f32> {
    // The taps `2^scale` apart are what makes the transform "a trous" (no holes for scale 0).
    let step = 1usize << scale;
    let tmp = pass1d(src, w, h, kernel, step, Axis::X, conv);
    pass1d(&tmp, w, h, kernel, step, Axis::Y, conv)
}

/// `scipy.ndimage.gaussian_filter` with `truncate = 4` and `mode = "reflect"`: the radius is
/// `int(truncate * sigma + 0.5)`, the kernel is `exp(-0.5 / sigma^2 * x^2)` normalised by its
/// sum (both in `f64`), and the axes are filtered in order, so the column pass comes first.
pub fn gauss_blur(src: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    const TRUNCATE: f64 = 4.0;
    let radius = (TRUNCATE * sigma + 0.5).floor().max(0.0) as usize;
    let kernel = gauss_kernel(sigma, radius);
    let tmp = pass1d(src, w, h, &kernel, 1, Axis::Y, Convolution::Scipy);
    pass1d(&tmp, w, h, &kernel, 1, Axis::X, Convolution::Scipy)
}

/// `_gaussian_kernel1d`: `exp(-0.5 / sigma^2 * x^2)` for `x` in `-radius..=radius`, divided by
/// the sum of the taps. Rounded to `f32` like the weights SciPy hands to `correlate1d`.
pub fn gauss_kernel(sigma: f64, radius: usize) -> Vec<f32> {
    let sigma2 = sigma * sigma;
    let taps: Vec<f64> = (0..=(2 * radius))
        .map(|i| {
            let x = i as f64 - radius as f64;
            (-0.5 / sigma2 * x * x).exp()
        })
        .collect();
    let sum: f64 = taps.iter().sum();

    crate::parx::map_collect(&taps[..], |t| (t / sum) as f32)
}

/// `ImageBuffer::atrousDecompose`: `n_scales` detail planes (current minus its smoothed copy)
/// and, last, the residual.
pub fn atrous_decompose(src: &[f32], w: usize, h: usize, n_scales: usize, conv: Convolution) -> Vec<Vec<f32>> {
    let n = w * h;
    let mut planes = Vec::with_capacity(n_scales + 1);
    let mut current = src[..n].to_vec();
    for s in 0..n_scales {
        let smooth = convolve_sep_reflect(&current, w, h, &B3, s, conv);
        let detail: Vec<f32> = current.iter().zip(smooth.iter()).map(|(c, s)| c - s).collect();
        planes.push(detail);
        current = smooth;
    }
    planes.push(current);
    planes
}

/// One of the two L*a*b* conversions, as a function pointer.
type LabFn = fn(f32, f32, f32) -> (f32, f32, f32);

/// The order the wavelet planes are added back together. It matters to the last bit: the
/// intermediate sums are `f32`, so a different order is a different result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reconstruction {
    /// TStar `ImageBuffer::atrousReconstruct`: the planes in the order they are given, from zero.
    #[default]
    Sequential,
    /// the engine `atrous_reconstruct`: the residual (the last plane) first, then the details.
    ResidualFirst,
}

/// `ImageBuffer::atrousReconstruct` / `atrous_reconstruct`: the sum of the wavelet planes.
pub fn atrous_reconstruct(planes: &[Vec<f32>], w: usize, h: usize, rec: Reconstruction) -> Vec<f32> {
    let n = w * h;
    let mut out = match (rec, planes.last()) {
        (Reconstruction::ResidualFirst, Some(last)) => last[..n].to_vec(),
        _ => vec![0f32; n],
    };
    for p in match rec {
        Reconstruction::ResidualFirst => planes.get(..planes.len().saturating_sub(1)).unwrap_or(&[]),
        Reconstruction::Sequential => planes,
    } {
        crate::parx::each_mut_zip(&mut (out)[..], &(p)[..], |o, v| {
            *o += *v;
        });
    }
    out
}

/// `f32` has no `Ord`, so every selection passes this comparator (NaNs compare equal).
fn f32_cmp(a: &f32, b: &f32) -> std::cmp::Ordering {
    crate::parx::cmp_nan_last(a, b)
}

/// TStar `estimateMedian`: the middle element of every `n / 10000 + 1`-th sample, found by
/// `std::nth_element`. It is an estimate, not the exact median: with an even number of samples
/// it keeps the upper middle element, while `np.median` averages the two middle ones.
pub fn estimate_median(d: &[f32]) -> f32 {
    if d.is_empty() {
        return 0.0;
    }
    let step = d.len() / 10000 + 1;
    let mut sub: Vec<f32> = d.iter().copied().step_by(step).collect();
    let n = sub.len() / 2;
    *sub.select_nth_unstable_by(n, f32_cmp).1
}

/// `np.median`: the exact median, the mean of the two middle values for an even count.
pub fn median(d: &[f32]) -> f32 {
    if d.is_empty() {
        return 0.0;
    }
    let mut v = d.to_vec();
    let n = v.len();
    let hi = *v.select_nth_unstable_by(n / 2, f32_cmp).1;
    if n % 2 == 1 {
        return hi;
    }
    let lo = *v.select_nth_unstable_by(n / 2 - 1, f32_cmp).1;
    (hi + lo) * 0.5
}

/// `pivotXyz` and `rgb2lab`: sRGB to CIE L*a*b* (D65), a per-pixel conversion.
pub fn rgb_to_lab(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let lin = |c: f32| {
        if c <= 0.040_45 { c / 12.92 } else { platform::powf((c + 0.055) / 1.055, 2.4) }
    };
    let (rl, gl, bl) = (lin(r), lin(g), lin(b));
    let x = 0.412_456_4 * rl + 0.357_576_1 * gl + 0.180_437_5 * bl;
    let y = 0.212_672_9 * rl + 0.715_152_2 * gl + 0.072_175 * bl;
    let z = 0.019_333_9 * rl + 0.119_192 * gl + 0.950_304_1 * bl;
    let pivot = |n: f32| if n > 0.008_856 { astrot_stats::platform::cbrtf(n) } else { 7.787 * n + 16.0 / 116.0 };
    let (fx, fy, fz) = (pivot(x / D65[0]), pivot(y / D65[1]), pivot(z / D65[2]));
    (f32::max(0.0, 116.0 * fy - 16.0), 500.0 * (fx - fy), 200.0 * (fy - fz))
}

/// `pivotInv` and `lab2rgb`: CIE L*a*b* to sRGB (D65), clamped to [0, 1].
pub fn lab_to_rgb(l: f32, a: f32, b: f32) -> (f32, f32, f32) {
    let fy = (l + 16.0) / 116.0;
    let fx = a / 500.0 + fy;
    let fz = fy - b / 200.0;
    let pivot_inv = |n: f32| {
        let n3 = n * n * n;
        if n3 > 0.008_856 { n3 } else { (n - 16.0 / 116.0) / 7.787 }
    };
    let (x, y, z) = (D65[0] * pivot_inv(fx), D65[1] * pivot_inv(fy), D65[2] * pivot_inv(fz));
    let gam = |c: f32| {
        if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * platform::powf(c, 1.0 / 2.4) - 0.055 }
    };
    let cl = |c: f32| c.clamp(0.0, 1.0);
    (
        cl(gam(3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z)),
        cl(gam(-0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z)),
        cl(gam(0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z)),
    )
}

/// One row of a Numba matrix product: the first product is a plain `f32` multiplication and
/// LLVM (Numba compiles with `fastmath=True`) contracts the two additions that follow into
/// fused multiply adds. Reproduced here because the last bit of the transform depends on it.
fn mat_row(m0: f32, m1: f32, m2: f32, a: f32, b: f32, c: f32) -> f32 {
    let t = m0 * a;
    let t = m1.mul_add(b, t);
    m2.mul_add(c, t)
}

/// the engine `rgb_to_xyz_numba` and `xyz_to_lab_numba` (`legacy/numba_utils.py`).
///
/// The matrices and the pixels are `float32`, so the products are `f32`; the white point and
/// the pivot constants are Python floats, so the rest is `f64`. Every kernel rounds back to
/// `f32` when it writes its plane. Note the missing sRGB transfer function: unlike TStar (and
/// unlike the engine's own NumPy fallback) the matrix is applied to the values as they come.
pub fn rgb_to_lab_sas(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let x = mat_row(0.412_456_4, 0.357_576_1, 0.180_437_5, r, g, b);
    let y = mat_row(0.212_672_9, 0.715_152_2, 0.072_175, r, g, b);
    let z = mat_row(0.019_333_9, 0.119_192, 0.950_304_1, r, g, b);
    let delta: f64 = 6.0 / 29.0;
    let pivot = |t: f64| {
        if t > delta.powf(3.0) { t.powf(1.0 / 3.0) } else { t / (3.0 * (delta * delta)) + 4.0 / 29.0 }
    };
    let (fx, fy, fz) = (pivot(f64::from(x) / 0.950_47), pivot(f64::from(y) / 1.0), pivot(f64::from(z) / 1.088_83));
    // `L = 116 * fy - 16`, contracted into a fused multiply add as Numba's `fastmath` does.
    (116.0f64.mul_add(fy, -16.0) as f32, (500.0 * (fx - fy)) as f32, (200.0 * (fy - fz)) as f32)
}

/// the engine `lab_to_xyz_numba` and `xyz_to_rgb_numba`: the inverse of [`rgb_to_lab_sas`], the
/// result clipped to [0, 1] and again without the sRGB transfer function.
pub fn lab_to_rgb_sas(l: f32, a: f32, b: f32) -> (f32, f32, f32) {
    let delta: f64 = 6.0 / 29.0;
    let fy = (f64::from(l) + 16.0) / 116.0;
    let fx = fy + f64::from(a) / 500.0;
    let fz = fy - f64::from(b) / 200.0;
    // `fx**3` with `fastmath` is two multiplications.
    let inv = |f: f64| {
        if f > delta { f * f * f } else { (3.0 * delta) * delta * (f - 4.0 / 29.0) }
    };
    let (x, y, z) = ((0.950_47 * inv(fx)) as f32, (1.0 * inv(fy)) as f32, (1.088_83 * inv(fz)) as f32);
    let cl = |c: f32| c.clamp(0.0, 1.0);
    // The vectorised loop of the reference starts the red and the blue rows from the `Y` term
    // (then `X`, then `Z`), the green one from `X`: read from the code LLVM generates.
    (
        cl(mat_row(-1.537_138_5, 3.240_454_2, -0.498_531_4, y, x, z)),
        cl(mat_row(-0.969_266, 1.876_010_8, 0.041_556, x, y, z)),
        cl(mat_row(-0.204_025_9, 0.055_643_4, 1.057_225_2, y, x, z)),
    )
}

/// Which L*a*b* conversion the pipeline uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabPath {
    /// sRGB linearised before the matrices and re-encoded after them.
    #[default]
    Native,
    /// Direct: the matrices applied to the values as they are, no transfer function in either
    /// direction.
    Direct,
}

/// Which reference level aligns the midtones of the reconstructed luminance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MedianRule {
    /// A subsampled order statistic.
    #[default]
    Subsampled,
    /// the engine `np.median` (the exact median).
    Numpy,
}

/// Parameters of the WaveScale HDR transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HdrParams {
    /// Number of wavelet scales (TStar 2 to 10, default 5).
    pub scales: usize,
    /// Coarse-scale compression strength (default 1.5).
    pub compression: f32,
    /// Gamma shaping of the luminance protection mask (default 1.0 in TStar, 5.0 in the engine).
    pub mask_gamma: f32,
    /// Gamma of the final dimming curve (TStar slider, default 1.0).
    pub dim_gamma: f32,
    /// Which median aligns the midtones.
    pub median: MedianRule,
    /// Which convolution (border and accumulator) the decomposition uses.
    pub conv: Convolution,
    /// The order the wavelet planes are added back together.
    pub rec: Reconstruction,
    /// Which L*a*b* conversion feeds the pipeline.
    pub lab: LabPath,
}

impl Default for HdrParams {
    fn default() -> Self {
        Self {
            scales: 5,
            compression: 1.5,
            mask_gamma: 1.0,
            dim_gamma: 1.0,
            median: MedianRule::Subsampled,
            conv: Convolution::Native,
            rec: Reconstruction::Sequential,
            lab: LabPath::Native,
        }
    }
}

impl HdrParams {
    /// the engine's automatic dimming gamma: `1.0 + 0.2 * n_scales` when the preset gives none.
    pub fn auto_dim_gamma(scales: usize) -> f32 {
        1.0 + scales as f32 * 0.2
    }
}

/// `WavescaleHDRWorker::run` / `compute_wavescale_hdr`: compress the coarse wavelet scales
/// under a luminance protection mask, align the midtones of the result to the input and apply
/// the dimming curve. `planes` are the three RGB planes, modified in place.
pub fn wavescale_hdr(planes: &mut [&mut [f32]], w: usize, h: usize, p: &HdrParams) {
    let n = w * h;
    if planes.len() < 3 || n == 0 {
        return;
    }
    let (to_lab, from_lab): (LabFn, LabFn) = match p.lab {
        LabPath::Native => (rgb_to_lab, lab_to_rgb),
        LabPath::Direct => (rgb_to_lab_sas, lab_to_rgb_sas),
    };
    // A mono image is read as r = g = b, exactly as TStar's worker and the engine do.
    let (p0, p1, p2) = (&*planes[0], planes.get(1).map_or(&*planes[0], |p| &**p), planes.get(2).map_or(&*planes[0], |p| &**p));
    // The per-pixel steps run on every core: each pixel only reads its own samples.
    use rayon::prelude::*;
    let converted: Vec<(f32, f32, f32)> = (0..n).into_par_iter().map(|i| to_lab(p0[i], p1[i], p2[i])).collect();
    let mut lab = (vec![0f32; n], vec![0f32; n], vec![0f32; n]);
    for (i, (ll, la, lb)) in converted.into_iter().enumerate() {
        lab.0[i] = ll;
        lab.1[i] = la;
        lab.2[i] = lb;
    }
    let mut planes_w = atrous_decompose(&lab.0, w, h, p.scales, p.conv);
    let mask: Vec<f32> = lab
        .0
        .par_iter()
        .map(|&l| {
            crate::parx::simd(|| {
                let v = (l / 100.0).clamp(0.0, 1.0);
                if p.mask_gamma == 1.0 { v } else { platform::powf(v, p.mask_gamma) }
            })
        })
        .collect();
    let last = planes_w.len() - 1;
    planes_w[..last].par_iter_mut().enumerate().for_each(|(s, plane)| {
        crate::parx::simd(|| {
            let decay = platform::powf(0.5, s as f32);
            crate::parx::each_mut_zip(&mut (plane)[..], &(mask)[..], |v, m| {
                let factor = (1.0 + (p.compression - 1.0) * *m * decay) * 2.0;
                *v *= factor;
            });
        })
    });
    let mut lr = atrous_reconstruct(&planes_w, w, h, p.rec);
    let mid = |v: &[f32]| match p.median {
        MedianRule::Subsampled => estimate_median(v),
        MedianRule::Numpy => median(v),
    };
    let (med0, med1) = (mid(&lab.0), mid(&lr));
    let med1 = match p.median {
        MedianRule::Subsampled if med1 < 1e-5 => 1.0,
        MedianRule::Numpy if med1 == 0.0 => 1.0,
        _ => med1,
    };
    // `np.median` returns a Python float, so NumPy divides in `f64` and rounds the ratio to
    // `f32` when it multiplies the array; TStar divides two `float`s.
    let ratio = match p.median {
        MedianRule::Numpy => (f64::from(med0) / f64::from(med1)) as f32,
        MedianRule::Subsampled => med0 / med1,
    };
    lr.par_iter_mut().for_each(|v| *v = (*v * ratio).clamp(0.0, 100.0));
    let back: Vec<[f32; 3]> = (0..n)
        .into_par_iter()
        .map(|i| {
            crate::parx::simd(|| {
                let (r, g, b) = from_lab(lr[i], lab.1[i], lab.2[i]);
                [r, g, b].map(|v| platform::powf(v.clamp(0.0, 1.0), p.dim_gamma))
            })
        })
        .collect();
    for (c, plane) in planes.iter_mut().enumerate().take(3) {
        crate::parx::each_mut_zip(&mut (plane)[..], &(back)[..], |dst, px| {
            *dst = px[c];
        });
    }
}

/// Parameters of the WaveScale Dark Enhance.
#[derive(Debug, Clone, PartialEq)]
pub struct DseParams {
    /// Number of wavelet scales (the engine default 6).
    pub scales: usize,
    /// Strength of the enhancement of the negative details (default 5.0); a Python float,
    /// `boost - 1` is rounded once where it meets the planes.
    pub boost: f64,
    /// Gamma of the darkness mask (default 1.0).
    pub mask_gamma: f32,
    /// How many times mask and enhancement are recomputed (default 2).
    pub iterations: usize,
    /// Which L*a*b* conversion feeds the pipeline (identity for a mono image).
    pub lab: LabPath,
    /// Which convolution the decomposition uses.
    pub conv: Convolution,
    /// The order the wavelet planes are added back together.
    pub rec: Reconstruction,
    /// A mask chosen by the user (0..1, one value per pixel), multiplied into the darkness mask
    /// the parameters describe. `None` keeps the computed one alone.
    pub external_mask: Option<Vec<f32>>,
}

impl Default for DseParams {
    fn default() -> Self {
        Self {
            scales: 6,
            boost: 5.0,
            mask_gamma: 1.0,
            iterations: 2,
            lab: LabPath::Direct,
            conv: Convolution::Scipy,
            rec: Reconstruction::ResidualFirst,
            external_mask: None,
        }
    }
}

impl DseParams {
    /// Sigma of the blur that smooths the darkness mask (`_darkness_mask` fixes it at 3.0).
    pub const MASK_SIGMA: f64 = 3.0;
}

/// The luminance the dark enhancement works on: L* over 100 of a colour frame (in the [0, 1]
/// range the mask is measured on), the plane itself when the frame is monochrome.
pub fn dse_luminance(planes: &[&[f32]], w: usize, h: usize, p: &DseParams) -> Vec<f32> {
    let n = w * h;
    if planes.len() < 3 {
        return planes.first().map(|pl| pl[..n.min(pl.len())].to_vec()).unwrap_or_default();
    }
    let (to_lab, _): (LabFn, LabFn) = match p.lab {
        LabPath::Native => (rgb_to_lab, lab_to_rgb),
        LabPath::Direct => (rgb_to_lab_sas, lab_to_rgb_sas),
    };

    crate::parx::collect_range(n, |i| (to_lab(planes[0][i], planes[1][i], planes[2][i]).0 / 100.0).clamp(0.0, 1.0))
}

/// The mask a run of the dark enhancement applies: the darkness mask of `l_scaled`, times the
/// mask of the user when there is one (`np.clip(mask * ext, 0, 1)`). The window shows this
/// before the run.
pub fn dse_mask(l_scaled: &[f32], w: usize, h: usize, p: &DseParams) -> Vec<f32> {
    let mask = darkness_mask(l_scaled, w, h, p.mask_gamma, p);
    match &p.external_mask {
        Some(m) if m.len() >= w * h => mask.iter().zip(m).map(|(a, b)| (a * b).clamp(0.0, 1.0)).collect(),
        _ => mask,
    }
}

/// `_darkness_mask`: the mean of the negative parts of the mid scales (1 to 3), normalised by
/// its maximum, shaped by `gamma`, smoothed by a Gaussian of sigma 3 and bent by a gentle
/// S-curve. `l` is the luminance already scaled to [0, 1].
fn darkness_mask(l: &[f32], w: usize, h: usize, gamma: f32, p: &DseParams) -> Vec<f32> {
    let n = w * h;
    let planes = atrous_decompose(l, w, h, p.scales, p.conv);
    let mid: Vec<&Vec<f32>> = planes.iter().skip(1).take(3).collect();
    let mut combined = vec![0f32; n];
    if mid.is_empty() {
        // `np.mean` of an empty list is not defined, so the engine returns zeros instead.
        return astrot_cv::ndimage::gaussian_filter(&combined, w, h, DseParams::MASK_SIGMA);
    }
    for (i, plane) in mid.iter().enumerate() {
        crate::parx::each_mut_zip(&mut (combined)[..], &(plane)[..], |c, v| {
            // `np.mean` adds the planes in order, then divides by the count.
            *c = if i == 0 { (-*v).max(0.0) } else { *c + (-*v).max(0.0) };
        });
    }
    let count = mid.len() as f32;
    crate::parx::each_mut(&mut (combined)[..], |c| {
        *c /= count;
    });
    let max = combined.iter().copied().fold(0f32, f32::max);
    // `float(np.max(combined) + 1e-8)`: the sum happens in `f32`, the cast to double after it.
    let denom = (max + 1e-8f32) as f32;
    crate::parx::each_mut(&mut (combined)[..], |c| {
        *c /= denom;
    });
    if gamma != 1.0 {
        crate::parx::each_mut(&mut (combined)[..], |c| {
            // `np.power(m, gamma, dtype=float32)`: the C runtime's `powf`.
            *c = c.powf(gamma);
        });
    }
    // `scipy.ndimage.gaussian_filter(m, sigma=3, mode='reflect')`.
    let blurred = astrot_cv::ndimage::gaussian_filter(&combined, w, h, DseParams::MASK_SIGMA);

    crate::parx::map_collect(&blurred[..], |&m| (1.5 * m - 0.5 * (m * m)).clamp(0.0, 1.0))
}

/// `compute_wavescale_dse` (the engine WaveScale Dark Enhance): the negative wavelet details of the
/// luminance, from the second scale on, are pushed further down where the image is dark, so the
/// dark nebulosity gains contrast. `iterations` times, the mask and the details are recomputed.
/// A mono image is its own luminance in [0, 1]; an RGB one goes through L*a*b* and its
/// luminance lives in [0, 100].
pub fn wavescale_dse(planes: &mut [&mut [f32]], w: usize, h: usize, p: &DseParams) {
    let n = w * h;
    if planes.is_empty() || n == 0 {
        return;
    }
    let rgb = planes.len() >= 3;
    let (to_lab, from_lab): (LabFn, LabFn) = match p.lab {
        LabPath::Native => (rgb_to_lab, lab_to_rgb),
        LabPath::Direct => (rgb_to_lab_sas, lab_to_rgb_sas),
    };
    let mut l: Vec<f32> = if rgb {
        let mut l = vec![0f32; n];
        crate::parx::each_mut_enum(&mut l[..n], |i, l_at| {
            (*l_at) = to_lab(planes[0][i], planes[1][i], planes[2][i]).0;
        });
        l
    } else {
        planes[0][..n].to_vec()
    };
    let (mut a_plane, mut b_plane) = (vec![0f32; n], vec![0f32; n]);
    if rgb {
        crate::parx::each_mut_enum2(&mut a_plane[..n], &mut b_plane[..n], |i, a_plane_at, b_plane_at| {
            let (_, a, b) = to_lab(planes[0][i], planes[1][i], planes[2][i]);
            (*a_plane_at) = a;
            (*b_plane_at) = b;
        });
    }
    let top = if rgb { 100.0 } else { 1.0 };
    for _ in 0..p.iterations {
        let scaled: Vec<f32> = if rgb { crate::parx::map_collect(&l[..], |&v| (v / 100.0).clamp(0.0, 1.0)) } else { l.clone() };
        let mask = dse_mask(&scaled, w, h, p);
        let gain = (p.boost - 1.0) as f32;
        let mut planes_w = atrous_decompose(&l, w, h, p.scales, p.conv);
        let residual = planes_w.pop().unwrap_or_default();
        crate::parx::each_mut_enum(&mut (planes_w)[..], |i, plane| {
            if i == 0 {
                return; // The highest frequency is left alone.
            }
            let decay = 0.5f64.powi(i as i32) as f32;
            crate::parx::each_mut_zip(&mut (plane)[..], &(mask)[..], |v, m| {
                let neg = (-*v).max(0.0);
                *v -= neg * *m * gain * decay;
            });
        });
        planes_w.push(residual);
        l = atrous_reconstruct(&planes_w, w, h, p.rec);
        crate::parx::each_mut(&mut l[..], |v| *v = v.clamp(0.0, top));
    }
    if rgb {
        // Back to RGB pixel by pixel, on every core.
        let (p0, rest) = planes.split_at_mut(1);
        let (p1, p2) = rest.split_at_mut(1);
        crate::parx::each_mut_enum3(&mut p0[0][..n], &mut p1[0][..n], &mut p2[0][..n], |i, r, g, b| {
            let (rr, gg, bb) = from_lab(l[i], a_plane[i], b_plane[i]);
            *r = rr;
            *g = gg;
            *b = bb;
        });
    } else {
        planes[0][..n].copy_from_slice(&l);
    }
}

/// TStar `JSWavescaleHDRProcess::executeOn`: the scripting form, an a trous sharpening of
/// every channel (the detail planes scaled by `amount`, the result clamped to [0, 1]).
pub fn wavescale_sharpen(planes: &mut [&mut [f32]], w: usize, h: usize, layers: usize, amount: f32) {
    let n = w * h;
    if n == 0 {
        return;
    }
    crate::parx::each_mut(&mut (planes)[..], |plane| {
        let mut planes_w = atrous_decompose(plane, w, h, layers, Convolution::Native);
        let last = planes_w.len() - 1;
        crate::parx::each_mut(&mut (planes_w[..last])[..], |detail| {
            crate::parx::each_mut(&mut (detail)[..], |v| {
                *v *= amount;
            });
        });
        let rec = atrous_reconstruct(&planes_w, w, h, Reconstruction::Sequential);
        crate::parx::each_mut_zip(&mut (plane)[..], &(rec)[..], |d, v| {
            *d = v.clamp(0.0, 1.0);
        });
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn b3_kernel_is_normalised() {
        assert_eq!(B3.iter().sum::<f32>(), 1.0);
    }

    #[test]
    fn a_constant_image_has_no_detail() {
        // A constant field is unchanged by the smoothing, so every detail plane is zero.
        let planes = atrous_decompose(&[0.25; 64], 8, 8, 4, Convolution::Native);
        assert_eq!(planes.len(), 5);
        for p in &planes[..4] {
            assert!(p.iter().all(|v| *v == 0.0));
        }
        assert!((atrous_reconstruct(&planes, 8, 8, Reconstruction::Sequential)[0] - 0.25).abs() < 1e-7);
    }

    #[test]
    fn lab_round_trips_and_medians_stay_ordered() {
        let (l, a, b) = rgb_to_lab(0.5, 0.5, 0.5);
        assert!((l - 53.389).abs() < 0.01);
        assert!(a.abs() < 0.01 && b.abs() < 0.01);
        let (r, g, bl) = lab_to_rgb(l, a, b);
        for c in [r, g, bl] {
            assert!((c - 0.5).abs() < 1e-5, "{c}");
        }
        let d = [3.0f32, 1.0, 2.0, 4.0, 5.0];
        assert_eq!(median(&d), 3.0);
        assert_eq!(estimate_median(&d), 3.0);
        // An even count: the exact median averages the two middle values, the estimate picks
        // the upper one.
        let e = [1.0f32, 2.0, 3.0, 4.0];
        assert_eq!(median(&e), 2.5);
        assert_eq!(estimate_median(&e), 3.0);
    }

    /// The two borders part company at the edge: TStar mirrors (the sample at -1 is the one at
    /// +1), SciPy repeats the edge sample.
    #[test]
    fn the_two_borders_differ_only_at_the_edge() {
        for v in 0..8i64 {
            assert_eq!(Convolution::Native.index(v, 8), Convolution::Scipy.index(v, 8));
        }
        assert_eq!(Convolution::Native.index(-1, 8), 1);
        assert_eq!(Convolution::Scipy.index(-1, 8), 0);
        assert_eq!(Convolution::Native.index(8, 8), 6);
        assert_eq!(Convolution::Scipy.index(8, 8), 7);
        // Both are periodic, TStar over `2 * n - 2` and SciPy over `2 * n`.
        assert_eq!(Convolution::Native.index(-22, 12), Convolution::Scipy.index(-24, 12));
        assert_eq!(Convolution::Scipy.index(-13, 12), 11);
    }

    /// `scipy.ndimage.gaussian_filter(a, sigma=3.0, mode="reflect")` on an 8x8 float32 field:
    /// 25 taps (`int(4 * 3 + 0.5)` on each side), the column pass first, the sample at -1
    /// repeated at the edge.
    #[test]
    fn gaussian_blur_and_kernel_match_scipy() {
        const A: [f32; 64] = [
            0.08564917,
            0.236810505,
            0.801274478,
            0.582162023,
            0.094128646,
            0.433126926,
            0.479051292,
            0.159738913,
            0.734577179,
            0.113672018,
            0.391228199,
            0.516740203,
            0.430628031,
            0.586798549,
            0.737837791,
            0.956267238,
            0.284201175,
            0.648547232,
            0.696215987,
            0.292720735,
            0.00149008352,
            0.973460257,
            0.298401237,
            0.313986003,
            0.891711056,
            0.585162938,
            0.471309662,
            0.773276985,
            0.030346008,
            0.706965089,
            0.374243826,
            0.0908527151,
            0.66050005,
            0.931463838,
            0.207191169,
            0.630090177,
            0.298163086,
            0.741756678,
            0.72216481,
            0.218715429,
            0.829886854,
            0.657652199,
            0.682798922,
            0.82007575,
            0.428572893,
            0.758705437,
            0.878480196,
            0.102319919,
            0.849768341,
            0.393927336,
            0.479683936,
            0.146334574,
            0.698426366,
            0.291978627,
            0.871139169,
            0.275374383,
            0.561809719,
            0.399656206,
            0.612909496,
            0.19663924,
            0.18028754,
            0.746860385,
            0.752223432,
            0.566977859,
        ];
        const G: [f32; 64] = [
            0.481506795,
            0.480500966,
            0.478767872,
            0.476782084,
            0.4749735,
            0.473598838,
            0.472729981,
            0.472323775,
            0.490631223,
            0.488959938,
            0.486077428,
            0.482730448,
            0.479604095,
            0.47713089,
            0.47548306,
            0.474673897,
            0.506004035,
            0.503241122,
            0.49848789,
            0.49295485,
            0.487750739,
            0.483581275,
            0.48075372,
            0.479342371,
            0.523129284,
            0.519209146,
            0.512506902,
            0.50476402,
            0.497549593,
            0.491824776,
            0.487971783,
            0.486057401,
            0.537790358,
            0.532961786,
            0.524785638,
            0.515486062,
            0.507012963,
            0.500471115,
            0.496188521,
            0.494105071,
            0.547664225,
            0.542314827,
            0.533368409,
            0.523412704,
            0.51464206,
            0.508168757,
            0.504139304,
            0.502259552,
            0.552780569,
            0.547239304,
            0.53808862,
            0.528143227,
            0.519715309,
            0.513840616,
            0.510437965,
            0.508954585,
            0.554650962,
            0.549080431,
            0.539958537,
            0.530204892,
            0.52217108,
            0.516820848,
            0.513916969,
            0.512736976,
        ];
        let k = gauss_kernel(3.0, 12);
        assert_eq!(k.len(), 25);
        assert!((k.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!((k[12] - 0.13298454).abs() < 1e-8);
        for (a, b) in k.iter().zip(k.iter().rev()) {
            assert_eq!(a, b);
        }
        let got = gauss_blur(&A, 8, 8, 3.0);
        for (i, (g, want)) in got.iter().zip(G.iter()).enumerate() {
            assert!((g - want).abs() <= 1e-6, "pixel {i}: {g} vs {want}");
        }
    }

    /// A constant field has no negative details, so the Dark Enhance leaves it alone: the mask
    /// is built from the mid scales, which are all zero.
    #[test]
    fn dark_enhance_leaves_a_constant_mono_image_alone() {
        let mut plane = vec![0.4f32; 64];
        let p = DseParams::default();
        wavescale_dse(&mut [&mut plane[..]], 8, 8, &p);
        for v in plane {
            assert!((v - 0.4).abs() < 1e-7, "{v}");
        }
    }

    /// Reference values of the engine (Numba) kernels, as bit patterns: `rgb`, the `Lab` it
    /// becomes and the `rgb` that comes back. They pin the details a decimal printout would
    /// hide: the missing sRGB transfer function, the fused multiply adds of the matrices and
    /// the `fma(116, fy, -16)` of the lightness, whose result for black is a hair below zero.
    /// Pure black is left out: Numba's `fastmath` reassociates the degenerate case (where the
    /// inverse pivot is an exact zero) differently from one build to the next, at the 1e-19
    /// level, so nothing stable can be pinned to it.
    #[test]
    fn lab_kernels_match_the_reference() {
        const CASES: [([f32; 3], [f32; 3], [f32; 3]); 8] = [
            (
                [f32::from_bits(0x3ca3d70a), f32::from_bits(0x3ca3d70a), f32::from_bits(0x3ca3d70a)],
                [f32::from_bits(0x4177cbc2), f32::from_bits(0xb6f37b6e), f32::from_bits(0x35c1283d)],
                [f32::from_bits(0x3ca3d707), f32::from_bits(0x3ca3d70d), f32::from_bits(0x3ca3d70b)],
            ),
            (
                [f32::from_bits(0x3f800000), f32::from_bits(0x3f800000), f32::from_bits(0x3f800000)],
                [f32::from_bits(0x42c80001), f32::from_bits(0xb7742ba0), f32::from_bits(0x370b4a21)],
                [f32::from_bits(0x3f7fffff), f32::from_bits(0x3f800000), f32::from_bits(0x3f800000)],
            ),
            (
                [f32::from_bits(0x3f000000), f32::from_bits(0x3f000000), f32::from_bits(0x3f000000)],
                [f32::from_bits(0x42982377), f32::from_bits(0xb741cc56), f32::from_bits(0x36dd1bc1)],
                [f32::from_bits(0x3effffff), f32::from_bits(0x3f000003), f32::from_bits(0x3f000001)],
            ),
            (
                [f32::from_bits(0x3e4ccccd), f32::from_bits(0x3f000000), f32::from_bits(0x3f4ccccd)],
                [f32::from_bits(0x4292cfcc), f32::from_bits(0xc10ed155), f32::from_bits(0xc1e0b415)],
                [f32::from_bits(0x3e4ccccb), f32::from_bits(0x3f000000), f32::from_bits(0x3f4cccce)],
            ),
            (
                [f32::from_bits(0x3da3d70a), f32::from_bits(0x3f19999a), f32::from_bits(0x3e99999a)],
                [f32::from_bits(0x4294179c), f32::from_bits(0xc23c431a), f32::from_bits(0x41898a1c)],
                [f32::from_bits(0x3da3d704), f32::from_bits(0x3f19999a), f32::from_bits(0x3e99999a)],
            ),
            (
                [f32::from_bits(0x3f666666), f32::from_bits(0x3dcccccd), f32::from_bits(0x3d4ccccd)],
                [f32::from_bits(0x426a9b5c), f32::from_bits(0x426763e1), f32::from_bits(0x42383fe5)],
                [f32::from_bits(0x3f666664), f32::from_bits(0x3dccccdd), f32::from_bits(0x3d4ccccb)],
            ),
            (
                [f32::from_bits(0x3b449ba6), f32::from_bits(0x3f666666), f32::from_bits(0x3b03126f)],
                [f32::from_bits(0x42a86403), f32::from_bits(0xc2a59d63), f32::from_bits(0x429fa3ca)],
                [f32::from_bits(0x3b449aba), f32::from_bits(0x3f666666), f32::from_bits(0x3b03119c)],
            ),
            (
                [f32::from_bits(0x3f59999a), f32::from_bits(0x3f59999a), f32::from_bits(0x3dcccccd)],
                [f32::from_bits(0x42b6ff95), f32::from_bits(0xc18e6975), f32::from_bits(0x428a90c2)],
                [f32::from_bits(0x3f599996), f32::from_bits(0x3f59999d), f32::from_bits(0x3dccccc6)],
            ),
        ];
        for (rgb, lab, back) in CASES {
            // Forward: bit exact, the fused multiply adds of the matrix included.
            let (l, a, b) = rgb_to_lab_sas(rgb[0], rgb[1], rgb[2]);
            assert_eq!([l, a, b], lab, "rgb -> lab of {rgb:?}");
            // Back: `xyz_to_rgb_numba` contracts the inverse matrix in the order LLVM chose for
            // the Windows build of the reference (red and blue from the `Y` term, green from
            // `X`), bit exact against it; these older values of another build stay within the
            // reference tolerance (1e-6).
            let (r, g, bl) = lab_to_rgb_sas(l, a, b);
            for (got, want) in [(r, back[0]), (g, back[1]), (bl, back[2])] {
                assert!((got - want).abs() <= 1e-6, "lab -> rgb of {lab:?}: {got} vs {want}");
            }
        }
    }
}
