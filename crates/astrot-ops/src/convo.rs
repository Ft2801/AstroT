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
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};

/// `make_elliptical_gaussian_psf`: the kernel and its side.
pub fn elliptical_gaussian_psf(radius: f64, kurtosis: f64, aspect: f64, rotation_deg: f64) -> (Vec<f32>, usize) {
    let sigma_x = radius;
    let sigma_y = radius / aspect.max(1e-8);
    let mut size = (6.0 * sigma_x).ceil() as usize;
    if size % 2 == 0 {
        size += 1;
    }
    size = size.max(1);
    let half = (size / 2) as f64;
    let theta = rotation_deg.to_radians();
    let (cos_t, sin_t) = (theta.cos(), theta.sin());
    let (sx, sy) = (sigma_x.max(1e-8), sigma_y.max(1e-8));
    // `squared_sum ** beta`: NumPy squares for 2, takes the root for 0.5, and calls `pow`.
    let power = |v: f64| -> f64 {
        if kurtosis == 2.0 {
            v * v
        } else if kurtosis == 0.5 {
            v.sqrt()
        } else if kurtosis == 1.0 {
            v
        } else {
            v.powf(kurtosis)
        }
    };
    let mut psf64 = vec![0.0_f64; size * size];
    for j in 0..size {
        // `linspace(-half, half, size)`: the tap positions of the reference.
        let yv = if size == 1 { -half } else { -half + (j as f64) * ((2.0 * half) / (size as f64 - 1.0)) };
        for i in 0..size {
            let xv = if size == 1 { -half } else { -half + (i as f64) * ((2.0 * half) / (size as f64 - 1.0)) };
            let x_rot = cos_t * xv + sin_t * yv;
            let y_rot = -sin_t * xv + cos_t * yv;
            let (a, b) = (x_rot / sx, y_rot / sy);
            psf64[j * size + i] = (-power(a * a + b * b)).exp();
        }
    }
    // `psf.sum()` is NumPy's pairwise sum over the whole kernel.
    let total = 0.0 + astrot_cv::fops::pairwise_sum64(&psf64);
    let mut psf = vec![0.0_f32; size * size];
    if total != 0.0 {
        for (o, v) in psf.iter_mut().zip(&psf64) {
            *o = (v / total) as f32;
        }
    }
    (psf, size)
}

/// The one dimensional Gaussian of `van_cittert_deconv`: sigma 3, 19 taps, normalised.
///
/// The taps run over `numpy.linspace(-size // 2, size // 2, size)`, and in Python the floor
/// division binds to the sign: for the nineteen taps of sigma 3 that is `linspace(-10, 9, 19)`,
/// a kernel whose centre sits half a tap left of the middle, with a step of 19/18 rather than
/// one. The reference carries that asymmetry into every iteration, so it is reproduced here.
fn van_cittert_kernel() -> Vec<f32> {
    let sigma = 3.0_f64;
    let mut size = (6.0 * sigma).ceil() as usize;
    if size % 2 == 0 {
        size += 1;
    }
    let lo = -((size as f64) / 2.0).ceil();
    let hi = (size / 2) as f64;
    let mut k = Vec::with_capacity(size);
    let mut sum = 0.0_f64;
    for i in 0..size {
        let x = if size == 1 { 0.0 } else { lo + (i as f64) * (hi - lo) / (size as f64 - 1.0) };
        let v = (-(x * x) / (2.0 * sigma * sigma)).exp();
        k.push(v as f32);
        sum += v;
    }

    crate::parx::map_collect(&k[..], |v| (*v as f64 / sum) as f32)
}

/// The separable convolution of one plane with a one dimensional kernel, zero outside the
/// frame, the output keeping the size of the input (`scipy.signal.fftconvolve(mode="same")`).
fn convolve_separable(src: &[f32], w: usize, h: usize, k: &[f32], tmp: &mut [f32], out: &mut [f32]) {
    let half = (k.len() / 2) as isize;
    // Rows first.
    crate::parx::chunks_mut_enum(&mut (tmp)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut acc = 0.0_f64;
            for (t, tap) in k.iter().enumerate() {
                let sx = x as isize - t as isize + half;
                if sx >= 0 && (sx as usize) < w {
                    acc += f64::from(src[y * w + sx as usize]) * f64::from(*tap);
                }
            }
            row_out[x] = acc as f32;
        }
    });
    // Then columns.
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut acc = 0.0_f64;
            for (t, tap) in k.iter().enumerate() {
                let sy = y as isize - t as isize + half;
                if sy >= 0 && (sy as usize) < h {
                    acc += f64::from(tmp[sy as usize * w + x]) * f64::from(*tap);
                }
            }
            row_out[x] = acc as f32;
        }
    });
}

/// `van_cittert_deconv`: the Van Cittert restoration of one plane, clipped to [0, 1] at the end.
pub fn van_cittert_plane(src: &[f32], w: usize, h: usize, iterations: usize, relaxation: f64) -> Vec<f32> {
    let k = van_cittert_kernel();
    let mut f: Vec<f32> = src.to_vec();
    let mut tmp = vec![0.0_f32; w * h];
    let mut conv = vec![0.0_f32; w * h];
    for _ in 0..iterations {
        convolve_separable(&f, w, h, &k, &mut tmp, &mut conv);
        for i in 0..f.len() {
            let v = f64::from(f[i]) + relaxation * (f64::from(src[i]) - f64::from(conv[i]));
            f[i] = v as f32;
        }
    }

    crate::parx::map_collect(&f[..], |v| v.clamp(0.0, 1.0))
}

/// The bilinear reader of `_bilinear_interpolate_gray`: the four corners are taken with the
/// indices clipped inside the frame, so a coordinate a fraction short of the last column reads
/// that column twice, and only a coordinate outside the frame carries the constant.
fn bilinear(src: &[f32], w: usize, h: usize, y: f64, x: f64, cval: f32) -> f32 {
    if !(x.is_finite() && y.is_finite()) || x < 0.0 || y < 0.0 || x >= w as f64 || y >= h as f64 {
        return cval;
    }
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let clamp = |v: f64, n: usize| -> usize { (v.max(0.0) as usize).min(n.saturating_sub(1)) };
    let (ix0, ix1) = (clamp(x0, w), clamp(x0 + 1.0, w));
    let (iy0, iy1) = (clamp(y0, h), clamp(y0 + 1.0, h));
    let ia = f64::from(src[iy0 * w + ix0]);
    let ib = f64::from(src[iy0 * w + ix1]);
    let ic = f64::from(src[iy1 * w + ix0]);
    let id = f64::from(src[iy1 * w + ix1]);
    let wa = (1.0 - fx) * (1.0 - fy);
    let wb = fx * (1.0 - fy);
    let wc = (1.0 - fx) * fy;
    let wd = fx * fy;
    (ia * wa + ib * wb + ic * wc + id * wd) as f32
}

/// The operator of `larson_sekanina`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LarsonOperator {
    Divide,
    Subtract,
}

/// `larson_sekanina`: the rotational gradient of one plane about a centre.
pub fn larson_sekanina_plane(
    src: &[f32],
    w: usize,
    h: usize,
    center: (f64, f64),
    radial_step: Option<f64>,
    angular_step_deg: f64,
    operator: LarsonOperator,
) -> Vec<f32> {
    // The grid is `np.arange(n, dtype=float32)`: the centre, the steps and the angles meet it in
    // single precision (`np.cos`, `np.sin` are NumPy's own float32 routines, `np.arctan2` the C
    // runtime's), the bilinear weights are doubles (`x - floor(x)` is float32 minus int64).
    let (y0, x0) = (center.0 as f32, center.1 as f32);
    let dtheta = (angular_step_deg / 180.0 * std::f64::consts::PI) as f32;
    let two_pi = (2.0 * std::f64::consts::PI) as f32;
    let step = radial_step.filter(|s| *s > 0.0).map(|s| s as f32);
    let mut rotated = vec![0.0_f32; w * h];
    crate::parx::chunks_mut_enum(&mut (rotated)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        let dy = y as f32 - y0;
        for x in 0..w {
            let dx = x as f32 - x0;
            let r = (dx * dx + dy * dy).sqrt();
            let mut theta = dy.atan2(dx);
            if theta < 0.0 {
                theta += two_pi;
            }
            let r2 = match step {
                Some(s) => r + s,
                None => r,
            };
            let theta2 = (theta + dtheta) % two_pi;
            let x2 = x0 + r2 * astrot_cv::npmath::sincos_f32(theta2, true);
            let y2 = y0 + r2 * astrot_cv::npmath::sincos_f32(theta2, false);
            row_out[x] = bilinear(src, w, h, f64::from(y2), f64::from(x2), 0.0);
        }
    });
    match operator {
        LarsonOperator::Divide => {
            let mut sorted = rotated.clone();
            // `numpy.median`: the middle value, or the mean of the two middle values (found by
            // selection: the values of the sorted buffer)
            let n = sorted.len();
            let med = match crate::parx::mid_pair_total(&mut sorted[..]) {
                None => 0.0,
                Some((_, hi)) if n % 2 == 1 => hi,
                Some((lo, hi)) => (lo + hi) * 0.5,
            };
            let med = if med > 0.0 { med } else { 1e-6 };
            // `gray * (med / (J + eps))`, all float32.
            crate::parx::collect_range(w * h, |i| (src[i] * (med / (rotated[i] + 1e-6))).clamp(0.0, 1.0))
        }
        LarsonOperator::Subtract => {
            let mut diff: Vec<f32> = crate::parx::collect_range(w * h, |i| (src[i] - rotated[i]).max(0.0));
            let maxv = diff.iter().copied().fold(0.0_f32, f32::max);
            if maxv > 0.0 {
                crate::parx::each_mut(&mut (diff)[..], |v| {
                    *v /= maxv;
                });
            } else {
                diff.iter_mut().for_each(|v| *v = 0.0);
            }
            diff
        }
    }
}

/// The elliptical kernel as an image, its rows bottom up like those of a kernel file.
pub fn psf_kernel_image(radius: f64, kurtosis: f64, aspect: f64, rotation_deg: f64) -> Result<Image> {
    let (psf, size) = elliptical_gaussian_psf(radius, kurtosis, aspect, rotation_deg);
    let mut img = Image::new(size, size, 1)?;
    // The kernel is computed top down; a kernel file is read bottom up.
    for (dst, src) in img.data_mut().chunks_mut(size).zip(psf.chunks(size).rev()) {
        dst.copy_from_slice(src);
    }
    Ok(img)
}

/// The Van Cittert restoration of an image, channel by channel.
pub fn van_cittert(img: &Image, iterations: usize, relaxation: f64) -> Result<Image> {
    if iterations == 0 {
        return Err(Error::param("vancittert", "The number of iterations must be at least one, aborting."));
    }
    let (w, h) = (img.width(), img.height());
    let mut out = Image::new(w, h, img.channels())?;
    for c in 0..img.channels() {
        let plane = img.plane(c).unwrap_or(&[]);
        let res = van_cittert_plane(plane, w, h, iterations, relaxation);
        if let Some(p) = out.plane_mut(c) {
            p.copy_from_slice(&res);
        }
    }
    out.meta = img.meta.clone();
    Ok(out)
}

/// The rotational gradient of an image about a centre. A colour frame is reduced to its
/// luminance first, as `rgb2gray` of the reference does, and the gradient is returned as a
/// monochrome image.
pub fn larson_sekanina(
    img: &Image,
    center: (f64, f64),
    radial_step: Option<f64>,
    angular_step_deg: f64,
    operator: LarsonOperator,
) -> Result<Image> {
    if !(angular_step_deg.is_finite()) || angular_step_deg <= 0.0 {
        return Err(Error::param("larsen", "The angular step must be positive, aborting."));
    }
    let (w, h) = (img.width(), img.height());
    let gray: Vec<f32> = if img.channels() >= 3 {
        let (r, g, b) = (img.plane(0).unwrap_or(&[]), img.plane(1).unwrap_or(&[]), img.plane(2).unwrap_or(&[]));

        crate::parx::collect_range(w * h, |i| 0.2125 * r[i] + 0.7154 * g[i] + 0.0721 * b[i])
    } else {
        img.plane(0).unwrap_or(&[]).to_vec()
    };
    let res = larson_sekanina_plane(&gray, w, h, center, radial_step, angular_step_deg, operator);
    let mut out = Image::new(w, h, 1)?;
    out.data_mut().copy_from_slice(&res);
    out.meta = img.meta.clone();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gaussian_kernel_is_odd_normalised_and_elliptical() {
        let (psf, size) = elliptical_gaussian_psf(3.0, 1.0, 1.0, 0.0);
        assert_eq!(size, 19, "six sigma on both sides, odd");
        assert_eq!(psf.len(), size * size);
        let sum: f64 = psf.iter().map(|v| f64::from(*v)).sum();
        assert!((sum - 1.0).abs() < 1e-5, "{sum}");
        let centre = psf[(size / 2) * size + size / 2];
        assert!(psf.iter().all(|v| *v <= centre), "the centre is the peak");
        // An aspect ratio below one stretches the kernel along y.
        let (wide, wsize) = elliptical_gaussian_psf(3.0, 1.0, 0.5, 0.0);
        let row: f32 = (0..wsize).map(|i| wide[(wsize / 2) * wsize + i]).sum();
        let col: f32 = (0..wsize).map(|j| wide[j * wsize + wsize / 2]).sum();
        assert!(col > row, "the long axis holds more of the flux: {col} vs {row}");
        // A kurtosis above one puts more of the flux in the wings.
        let (heavy, _) = elliptical_gaussian_psf(3.0, 0.5, 1.0, 0.0);
        let heavy_sum: f64 = heavy.iter().map(|v| f64::from(*v)).sum();
        assert!((heavy_sum - 1.0).abs() < 1e-5, "{heavy_sum}");
        let edge = 3;
        let heavy_edge = heavy[edge * size + edge];
        let light_edge = psf[edge * size + edge];
        assert!(heavy_edge > light_edge, "the wings of the heavy kernel are brighter");
    }

    #[test]
    fn the_van_cittert_step_moves_towards_the_measurement() {
        let (w, h) = (24usize, 24usize);
        // A single bright pixel: the first step subtracts a share of its own blur.
        let mut src = vec![0.0_f32; w * h];
        src[12 * w + 12] = 1.0;
        let same = van_cittert_plane(&src, w, h, 1, 0.0);
        assert!((same[12 * w + 12] - 1.0).abs() < 1e-6, "relaxation zero leaves the frame");
        let stepped = van_cittert_plane(&src, w, h, 1, 1.0);
        assert!(stepped[12 * w + 12] > 0.99, "the peak stays positive");
        assert!(stepped.iter().any(|v| *v > 0.0));
        // The result of a long run stays inside [0, 1].
        let long = van_cittert_plane(&src, w, h, 5, 1.0);
        assert!(long.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn a_radially_symmetric_frame_is_its_own_rotation() {
        let (w, h) = (41usize, 41usize);
        let (cy, cx) = (20.0_f64, 20.0_f64);
        let src: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f64, (i / w) as f64);
                let r = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                (-r / 6.0).exp() as f32
            })
            .collect();
        let div = larson_sekanina_plane(&src, w, h, (cy, cx), None, 10.0, LarsonOperator::Divide);
        // The reference divides the frame by the rotation scaled to its median: a frame that
        // is its own rotation becomes that median everywhere.
        let mut sorted = src.clone();
        sorted.sort_by(f32::total_cmp);
        let med = sorted[sorted.len() / 2];
        for (i, v) in div.iter().enumerate() {
            let (x, y) = ((i % w) as f64, (i / w) as f64);
            let r = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            if r < 6.0 && src[i] > 0.05 {
                assert!((v - med).abs() < 1e-3 * med.max(1.0), "{v} against {med} at r={r}");
            }
        }
        // The difference operator of a symmetric frame is black.
        let sub = larson_sekanina_plane(&src, w, h, (cy, cx), None, 10.0, LarsonOperator::Subtract);
        // Away from the border, where the rotation still lands inside the frame, it is black.
        let mut sum = 0.0_f64;
        let mut n = 0usize;
        for (i, v) in sub.iter().enumerate() {
            let (x, y) = ((i % w) as f64, (i / w) as f64);
            if ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() < 14.0 {
                sum += f64::from(*v);
                n += 1;
            }
        }
        // The bilinear reader of the rotation leaves a little of the curvature, on average far
        // below the signal of a real rotational gradient.
        assert!(sum / (n as f64) > 0.0 && sum / (n as f64) < 3e-2, "{}", sum / (n as f64));
        // A winding pattern is not symmetric: the difference lights up.
        let spiral: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f64, (i / w) as f64);
                let t = (y - cy).atan2(x - cx);
                let r = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                (0.5 + 0.5 * (3.0 * t + r).sin()) as f32
            })
            .collect();
        let lit = larson_sekanina_plane(&spiral, w, h, (cy, cx), None, 10.0, LarsonOperator::Subtract);
        let peak = lit.iter().copied().fold(0.0_f32, f32::max);
        assert!((peak - 1.0).abs() < 1e-6, "{peak}");
    }
}
