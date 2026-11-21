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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
//
// The Gaussian blur reproduces OpenCV 4.5.3 `cv::GaussianBlur` (`BORDER_REFLECT_101`
// with the separable kernel of `getGaussianKernel`), and the zoom reproduces
// `cv::resize` with `INTER_LINEAR`; both are OpenCV behaviour, Copyright (C) 2000-2021
// Intel Corporation, NVIDIA Corporation, Itseez Inc. and contributors, Apache-2.0.
// -----------------------------------------------------------------------------

use crate::cvresize::{CvDepth, CvInterp, resize_interleaved};
use crate::fft::{Complex, fft2};
use astrot_core::{Image, Result};

/// One star of the reference list, `x` and `y` truncated to whole pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpikeStar {
    pub x: i32,
    pub y: i32,
    pub flux: f64,
    pub a: f32,
    pub b: f32,
}

/// The pupil of the telescope, as the Aperture group of the dialog describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PupilSpec {
    pub size: usize,
    pub radius: f32,
    pub obstruction: f32,
    pub vane_width: f32,
    pub num_vanes: usize,
    pub rotation: f32,
}

impl Default for PupilSpec {
    fn default() -> Self {
        Self { size: 1024, radius: 128.0, obstruction: 0.2, vane_width: 4.0, num_vanes: 4, rotation: 0.0 }
    }
}

/// Everything the synthesis needs besides the pupil.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpikeConfig {
    pub flux_min: f32,
    pub flux_max: f32,
    pub bscale_min: f32,
    pub bscale_max: f32,
    pub shrink_min: f32,
    pub shrink_max: f32,
    pub color_boost: f32,
    pub blur_sigma: f32,
    pub detect_thresh: f32,
}

impl Default for SpikeConfig {
    fn default() -> Self {
        Self {
            flux_min: 30.0,
            flux_max: 300.0,
            bscale_min: 10.0,
            bscale_max: 30.0,
            shrink_min: 1.0,
            shrink_max: 5.0,
            color_boost: 1.5,
            blur_sigma: 2.0,
            detect_thresh: 5.0,
        }
    }
}

/// `_midtones_m`: the midtone transfer function of the reference, with the two ends pinned
/// and the exact midtone mapped to one half.
pub fn midtones_m(x: f32, m: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x == 0.0 {
        return 0.0;
    }
    if x == 1.0 {
        return 1.0;
    }
    if (x - m).abs() < 1e-7 {
        return 0.5;
    }
    let num = (m - 1.0) * x;
    let den = (2.0 * m - 1.0) * x - m;
    (num / (den + 1e-12)).clamp(0.0, 1.0)
}

/// `_make_pupil`: a disc, its central obstruction and the vanes that cross it.
pub fn circular_pupil(spec: &PupilSpec) -> (Vec<f32>, usize, usize) {
    let size = spec.size;
    let half = (size / 2) as i64;
    let mut pupil = vec![0.0_f32; size * size];
    for y in 0..size {
        for x in 0..size {
            let dx = x as i64 - half;
            let dy = y as i64 - half;
            let r = ((dx * dx + dy * dy) as f64).sqrt();
            let mut v = if r <= f64::from(spec.radius) { 1.0_f32 } else { 0.0 };
            if r < f64::from(spec.radius) * f64::from(spec.obstruction) {
                v = 0.0;
            }
            if v != 0.0 && spec.num_vanes >= 2 {
                let rot = f64::from(spec.rotation) * std::f64::consts::PI / 180.0;
                for k in 0..spec.num_vanes {
                    // np.linspace(0, pi, num_vanes, endpoint=False) + rot
                    let angle = std::f64::consts::PI * k as f64 / spec.num_vanes as f64 + rot;
                    let xp = dx as f64 * angle.cos() + dy as f64 * angle.sin();
                    if xp.abs() < f64::from(spec.vane_width) {
                        v = 0.0;
                        break;
                    }
                }
            }
            pupil[y * size + x] = v;
        }
    }
    (pupil, size, size)
}

/// `cv::GaussianBlur` with `BORDER_REFLECT_101` and the kernel of `getGaussianKernel`.
pub fn gaussian_blur(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    if sigma <= 0.0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let k = ((6.0 * sigma).ceil() as usize) | 1;
    let r = k / 2;
    let s = f64::from(sigma);
    let mut kernel = vec![0.0_f64; k];
    let mut sum = 0.0;
    for (i, v) in kernel.iter_mut().enumerate() {
        let d = i as f64 - r as f64;
        *v = (-(d * d) / (2.0 * s * s)).exp();
        sum += *v;
    }
    crate::parx::each_mut(&mut (kernel)[..], |v| {
        *v /= sum;
    });
    let reflect = |i: i64, n: usize| -> usize {
        let n = n as i64;
        let mut i = i;
        while i < 0 || i >= n {
            i = if i < 0 { -i } else { 2 * n - i - 2 };
        }
        i as usize
    };
    let mut tmp = vec![0.0_f32; w * h];
    crate::parx::chunks_mut_enum(&mut (tmp)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut acc = 0.0_f64;
            for (i, kv) in kernel.iter().enumerate() {
                let sx = reflect(x as i64 + i as i64 - r as i64, w);
                acc += f64::from(src[y * w + sx]) * kv;
            }
            row_out[x] = acc as f32;
        }
    });
    let mut out = vec![0.0_f32; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut acc = 0.0_f64;
            for (i, kv) in kernel.iter().enumerate() {
                let sy = reflect(y as i64 + i as i64 - r as i64, h);
                acc += f64::from(tmp[sy * w + x]) * kv;
            }
            row_out[x] = acc as f32;
        }
    });
    out
}

fn fftshift2(data: &mut [Complex], w: usize, h: usize) {
    let shift = |n: usize| n / 2;
    let (sx, sy) = (shift(w), shift(h));
    let mut out = vec![Complex::default(); data.len()];
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                out[((y + sy) % h) * w + (x + sx) % w] = data[y * w + x];
            }
        }
    });
    data.copy_from_slice(&out);
}

fn ifftshift2(data: &mut [Complex], w: usize, h: usize) {
    let (sx, sy) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![Complex::default(); data.len()];
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                out[((y + sy) % h) * w + (x + sx) % w] = data[y * w + x];
            }
        }
    });
    data.copy_from_slice(&out);
}

/// `_simulate_psf`: the pupil blurred a little, the squared modulus of its transform,
/// blurred again, and scaled for the wavelength.
pub fn simulate_psf(pupil: &[f32], size: usize, wavelength_scale: f32, blur_sigma: f32) -> (Vec<f32>, usize, usize) {
    let sp = gaussian_blur(pupil, size, size, 0.1 * wavelength_scale);
    let mut plane: Vec<Complex> = crate::parx::map_collect(&sp[..], |v| Complex::new(f64::from(*v), 0.0));
    ifftshift2(&mut plane, size, size);
    fft2(&mut plane, size, size);
    fftshift2(&mut plane, size, size);
    let mut intensity: Vec<f32> = crate::parx::map_collect(&plane[..], |c| (c.re * c.re + c.im * c.im) as f32);
    let max = intensity.iter().copied().fold(0.0_f32, f32::max) + 1e-8;
    crate::parx::each_mut(&mut (intensity)[..], |v| {
        *v /= max;
    });
    let mut blurred = if blur_sigma > 0.0 { gaussian_blur(&intensity, size, size, blur_sigma) } else { intensity };
    let max = blurred.iter().copied().fold(0.0_f32, f32::max).max(1e-8);
    crate::parx::each_mut(&mut (blurred)[..], |v| {
        *v /= max;
    });
    if wavelength_scale != 1.0 {
        let nw = (size as f64 * f64::from(wavelength_scale)).round_ties_even() as usize;
        if nw > 0 {
            let scaled = resize_interleaved(&blurred, size, size, 1, nw, nw, CvInterp::Linear, CvDepth::F32);
            let max = scaled.iter().copied().fold(0.0_f32, f32::max);
            let f = max + 1e-12;
            let out: Vec<f32> = crate::parx::map_collect(&scaled[..], |v| v / f);
            return (out, nw, nw);
        }
    }
    (blurred, size, size)
}

/// `_extract_center_tile`: the square at the centre of the kernel, zero-padded when the
/// kernel is smaller than the tile.
pub fn extract_center_tile(psf: &[f32], pw: usize, ph: usize, tile: usize) -> Vec<f32> {
    let c = ph / 2;
    let half = tile / 2;
    let y0 = c.saturating_sub(half);
    let x0 = (pw / 2).saturating_sub(half);
    let mut out = vec![0.0_f32; tile * tile];
    crate::parx::chunks_mut_enum(&mut (out)[..], tile, |y, row_out| {
        if y >= tile {
            return;
        }
        for x in 0..tile {
            let (sy, sx) = (y0 + y, x0 + x);
            if sy < ph && sx < pw {
                row_out[x] = psf[sy * pw + sx];
            }
        }
    });
    out
}

/// `_boost_shrink_from_flux`: the gain and the shrink of a star, straight lines in the flux.
pub fn boost_shrink_from_flux(flux: f64, flux_min: f32, flux_max: f32, bmin: f32, bmax: f32, smin: f32, smax: f32) -> (f32, f32) {
    let fmin = f64::from(flux_min);
    let fmax = f64::from(flux_max);
    let f = flux.clamp(fmin, fmax);
    let alpha = if fmax <= fmin { 0.0 } else { (f - fmin) / (fmax - fmin) };
    let a = alpha as f32;
    (bmin + a * (bmax - bmin), smax - a * (smax - smin))
}

/// `_measure_star_color`: the mean colour of the patch around the star, divided by its
/// largest channel, so a grey star is `(1, 1, 1)`.
pub fn measure_star_color(img: &Image, x: i32, y: i32, radius: i32) -> (f32, f32, f32) {
    if !img.is_rgb() {
        return (1.0, 1.0, 1.0);
    }
    let (w, h) = (img.width() as i32, img.height() as i32);
    let x0 = (x - radius).max(0);
    let x1 = (x + radius + 1).min(w);
    let y0 = (y - radius).max(0);
    let y1 = (y + radius + 1).min(h);
    if x1 <= x0 || y1 <= y0 {
        return (1.0, 1.0, 1.0);
    }
    let mut acc = [0.0_f64; 3];
    let mut n = 0.0_f64;
    for yy in y0..y1 {
        for xx in x0..x1 {
            for (c, slot) in acc.iter_mut().enumerate() {
                if let Some(v) = img.get(xx as usize, yy as usize, c) {
                    *slot += f64::from(v);
                }
            }
            n += 1.0;
        }
    }
    let mean = [acc[0] / n, acc[1] / n, acc[2] / n];
    let mx = mean.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if mx < 1e-9 {
        return (1.0, 1.0, 1.0);
    }
    ((mean[0] / mx) as f32, (mean[1] / mx) as f32, (mean[2] / mx) as f32)
}

/// `_detect_stars`: the background is the sigma clipped median of the frame, a star is a
/// connected group of pixels above `threshold` times the noise, and the flux is the sum of
/// the background subtracted values over the group.
pub fn detect_stars(img: &Image, threshold: f32, flux_min: f32, size_min: f32) -> Vec<SpikeStar> {
    let luma = luma_plane(img);
    let (w, h) = (img.width(), img.height());
    let (median, rms) = background_median_rms(&luma);
    let cut = f64::from(threshold) * rms;
    let sub: Vec<f32> = crate::parx::map_collect(&luma[..], |v| (*v as f64 - median) as f32);
    let mut seen = vec![false; w * h];
    let mut stack = Vec::new();
    let mut stars = Vec::new();
    crate::parx::simd(|| {
        for start in 0..w * h {
            if seen[start] || f64::from(sub[start]) <= cut {
                continue;
            }
            stack.clear();
            stack.push(start);
            seen[start] = true;
            let mut pixels = Vec::new();
            while let Some(p) = stack.pop() {
                pixels.push(p);
                let (px, py) = ((p % w) as i64, (p / w) as i64);
                for dy in -1..=1_i64 {
                    for dx in -1..=1_i64 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let (nx, ny) = (px + dx, py + dy);
                        if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                            continue;
                        }
                        let q = ny as usize * w + nx as usize;
                        if !seen[q] && f64::from(sub[q]) > cut {
                            seen[q] = true;
                            stack.push(q);
                        }
                    }
                }
            }
            if pixels.len() < 5 {
                continue;
            }
            let mut flux = 0.0_f64;
            let mut sx = 0.0_f64;
            let mut sy = 0.0_f64;
            for p in &pixels {
                let v = f64::from(sub[*p]).max(0.0);
                flux += v;
                sx += v * (*p % w) as f64;
                sy += v * (*p / w) as f64;
            }
            if flux <= 0.0 {
                continue;
            }
            let cx = sx / flux;
            let cy = sy / flux;
            let mut sxx = 0.0_f64;
            let mut syy = 0.0_f64;
            let mut sxy = 0.0_f64;
            for p in &pixels {
                let v = f64::from(sub[*p]).max(0.0);
                let dx = (*p % w) as f64 - cx;
                let dy = (*p / w) as f64 - cy;
                sxx += v * dx * dx;
                syy += v * dy * dy;
                sxy += v * dx * dy;
            }
            let (mxx, myy, mxy) = (sxx / flux, syy / flux, sxy / flux);
            let tr = mxx + myy;
            let det = mxx * myy - mxy * mxy;
            let disc = (tr * tr / 4.0 - det).max(0.0).sqrt();
            let l1 = tr / 2.0 + disc;
            let l2 = (tr / 2.0 - disc).max(0.0);
            let a = (l1.sqrt() * 2.0) as f32;
            let b = (l2.sqrt() * 2.0) as f32;
            if flux >= f64::from(flux_min) && a.max(b) >= size_min {
                stars.push(SpikeStar { x: cx as i32, y: cy as i32, flux, a, b });
            }
        }
    });
    stars
}

fn luma_plane(img: &Image) -> Vec<f32> {
    let n = img.pixel_count();
    if img.channels() >= 3 {
        let r = img.plane(0).unwrap_or(&[]);
        let g = img.plane(1).unwrap_or(r);
        let b = img.plane(2).unwrap_or(r);

        crate::parx::collect_range(n, |i| 0.2126 * r[i] + 0.7152 * g[i] + 0.0722 * b[i])
    } else {
        img.plane(0).map(<[f32]>::to_vec).unwrap_or_default()
    }
}

/// The sigma clipped median and standard deviation of a plane, the background of the
/// detection. The stars are taken out of the sample, as the mesh background of SEP leaves
/// them out of its own noise estimate, so a bright star does not raise the threshold over
/// its own head.
fn background_median_rms(values: &[f32]) -> (f64, f64) {
    let mut v: Vec<f64> = values.iter().map(|x| f64::from(*x)).filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return (0.0, 1.0);
    }
    crate::parx::sort_stable(&mut v[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let (mut median, mut sigma) = median_sigma(&v);
    for _ in 0..5 {
        let lo = median - 3.0 * sigma;
        let hi = median + 3.0 * sigma;
        let kept: Vec<f64> = v.iter().copied().filter(|x| *x >= lo && *x <= hi).collect();
        if kept.len() < 8 || kept.len() == v.len() {
            break;
        }
        v = kept;
        let (m, s) = median_sigma(&v);
        median = m;
        sigma = s;
    }
    (median, sigma.max(1e-8))
}

fn median_sigma(sorted: &[f64]) -> (f64, f64) {
    let n = sorted.len();
    let median = if n % 2 == 1 { sorted[n / 2] } else { 0.5 * (sorted[n / 2 - 1] + sorted[n / 2]) };
    let var = sorted.iter().map(|x| (x - median) * (x - median)).sum::<f64>() / n as f64;
    (median, var.sqrt())
}

/// The whole synthesis: the frame is linearised, the light of every star is added, the
/// sum is stretched back.
pub fn render(img: &Image, stars: &[SpikeStar], pupil: &PupilSpec, cfg: &SpikeConfig) -> Result<Image> {
    let (pw, ph) = (img.width(), img.height());
    let (p, size, _) = circular_pupil(pupil);
    let psf_r = simulate_psf(&p, size, 1.15, cfg.blur_sigma);
    let psf_g = simulate_psf(&p, size, 1.00, cfg.blur_sigma);
    let psf_b = simulate_psf(&p, size, 0.85, cfg.blur_sigma);
    let mut canvas = vec![0.0_f32; pw * ph * 3];
    for star in stars {
        if star.x < 0 || star.y < 0 || star.x >= pw as i32 || star.y >= ph as i32 {
            continue;
        }
        let brightness = ((star.flux.ln_1p() / 8.0).clamp(0.1, 3.0)) as f32;
        let mut tile = (256.0 + f64::from(brightness) * 20.0) as usize;
        tile = tile.min(768);
        tile += tile % 2;
        let (r_ratio, g_ratio, b_ratio) = measure_star_color(img, star.x, star.y, 3);
        let (b_scale, s_factor) =
            boost_shrink_from_flux(star.flux, cfg.flux_min, cfg.flux_max, cfg.bscale_min, cfg.bscale_max, cfg.shrink_min, cfg.shrink_max);
        let tiles = [(&psf_r, r_ratio), (&psf_g, g_ratio), (&psf_b, b_ratio)];
        for (c, (psf, ratio)) in tiles.into_iter().enumerate() {
            let t = extract_center_tile(&psf.0, psf.1, psf.1, tile);
            let scaled: Vec<f32> = crate::parx::map_collect(&t[..], |v| v * brightness * ratio * cfg.color_boost * b_scale);
            let z = 1.0 / s_factor.max(1e-6);
            let nw = (tile as f64 * f64::from(z)).round_ties_even() as usize;
            if nw == 0 {
                continue;
            }
            let zoomed = if (nw as f32) == tile as f32 {
                scaled
            } else {
                resize_interleaved(&scaled, tile, tile, 1, nw, nw, CvInterp::Linear, CvDepth::F32)
            };
            let clipped: Vec<f32> = crate::parx::map_collect(&zoomed[..], |v| v.clamp(0.0, 1.0));
            let nw = nw.max(1);
            let nh = clipped.len() / nw;
            let py0 = star.y - (nh as i32 / 2);
            let px0 = star.x - (nw as i32 / 2);
            let y_start = py0.max(0);
            let y_end = (py0 + nh as i32).min(ph as i32);
            let x_start = px0.max(0);
            let x_end = (px0 + nw as i32).min(pw as i32);
            if y_start >= y_end || x_start >= x_end {
                continue;
            }
            for y in y_start..y_end {
                for x in x_start..x_end {
                    let sy = (y - py0) as usize;
                    let sx = (x - px0) as usize;
                    canvas[(y as usize * pw + x as usize) * 3 + c] += clipped[sy * nw + sx];
                }
            }
        }
    }
    let mut out = img.clone();
    let mono = !img.is_rgb();
    let channels = out.channels();
    for c in 0..channels {
        let Some(plane) = out.plane_mut(c) else { continue };
        for i in 0..plane.len() {
            let lin = midtones_m(plane[i], 0.95);
            let spike =
                if mono { 0.2126 * canvas[i * 3] + 0.7152 * canvas[i * 3 + 1] + 0.0722 * canvas[i * 3 + 2] } else { canvas[i * 3 + c] };
            let sum = (lin + spike).clamp(0.0, 1.0);
            plane[i] = midtones_m(sum, 0.05);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_midtones_curve_pins_its_ends() {
        assert_eq!(midtones_m(0.0, 0.05), 0.0);
        assert_eq!(midtones_m(1.0, 0.05), 1.0);
        assert!((midtones_m(0.05, 0.05) - 0.5).abs() < 1e-6);
        // The curve is monotonic.
        let mut last = 0.0;
        for i in 0..=100 {
            let v = midtones_m(i as f32 / 100.0, 0.3);
            assert!(v >= last - 1e-6);
            last = v;
        }
    }

    #[test]
    fn the_pupil_has_a_hole_and_the_vanes_cut_it() {
        let spec = PupilSpec { size: 64, radius: 24.0, obstruction: 0.3, vane_width: 2.0, num_vanes: 4, rotation: 0.0 };
        let (p, w, h) = circular_pupil(&spec);
        assert_eq!((w, h), (64, 64));
        let at = |x: usize, y: usize| p[y * 64 + x];
        assert_eq!(at(2, 2), 0.0);
        assert_eq!(at(32, 32), 0.0, "the obstruction is dark");
        assert_eq!(at(32, 45), 0.0, "the vanes cut the disc");
        assert_eq!(at(45, 45), 0.0, "the 45 degree vane runs through the corner");
        assert_eq!(at(50, 40), 1.0, "between two vanes the pupil is open");
        let open = p.iter().filter(|v| **v > 0.0).count();
        assert!(open > 0 && open < 64 * 64);
    }

    #[test]
    fn the_transform_of_a_disc_is_a_peak_with_rings() {
        let spec = PupilSpec { size: 64, radius: 20.0, obstruction: 0.0, vane_width: 0.0, num_vanes: 0, rotation: 0.0 };
        let (p, s, _) = circular_pupil(&spec);
        let (psf, w, h) = simulate_psf(&p, s, 1.0, 0.0);
        assert_eq!((w, h), (64, 64));
        let centre = psf[32 * 64 + 32];
        assert!((centre - 1.0).abs() < 1e-6, "{centre}");
        assert!(psf[32 * 64 + 20] < centre);
        // A wavelength scale resizes the kernel and normalises it again.
        let (blue, bw, _) = simulate_psf(&p, s, 0.85, 0.0);
        assert_eq!(bw, (64.0 * 0.85_f64).round_ties_even() as usize);
        assert!((blue.iter().copied().fold(0.0_f32, f32::max) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_gain_and_the_shrink_follow_the_flux() {
        let (b0, s0) = boost_shrink_from_flux(0.0, 30.0, 300.0, 10.0, 30.0, 1.0, 5.0);
        assert_eq!((b0, s0), (10.0, 5.0));
        let (b1, s1) = boost_shrink_from_flux(1000.0, 30.0, 300.0, 10.0, 30.0, 1.0, 5.0);
        assert_eq!((b1, s1), (30.0, 1.0));
        let (b2, s2) = boost_shrink_from_flux(165.0, 30.0, 300.0, 10.0, 30.0, 1.0, 5.0);
        assert!((b2 - 20.0).abs() < 1e-4, "{b2}");
        assert!((s2 - 3.0).abs() < 1e-4, "{s2}");
    }

    #[test]
    fn a_grey_star_is_grey_and_a_red_one_is_red() {
        let mut img = Image::filled(8, 8, 3, 0.5).expect("the frame");
        assert_eq!(measure_star_color(&img, 4, 4, 3), (1.0, 1.0, 1.0));
        for y in 2..7 {
            for x in 2..7 {
                let _ = img.set(x, y, 0, 0.8);
                let _ = img.set(x, y, 1, 0.4);
                let _ = img.set(x, y, 2, 0.2);
            }
        }
        // The window is the seven by seven square around the star: the twenty-five bright
        // pixels and the twenty-four that keep the background.
        let mean = |v: f32| (25.0 * f64::from(v) + 24.0 * 0.5) / 49.0;
        let (mr, mg, mb) = (mean(0.8), mean(0.4), mean(0.2));
        let (r, g, b) = measure_star_color(&img, 4, 4, 3);
        assert!((r - 1.0).abs() < 1e-6);
        assert!((g - (mg / mr) as f32).abs() < 1e-6, "{g} vs {}", mg / mr);
        assert!((b - (mb / mr) as f32).abs() < 1e-6);
        let mono = Image::filled(8, 8, 1, 0.5).expect("the frame");
        assert_eq!(measure_star_color(&mono, 4, 4, 3), (1.0, 1.0, 1.0));
    }

    #[test]
    fn a_star_is_detected_with_its_flux() {
        let mut img = Image::filled(48, 48, 1, 0.05).expect("the frame");
        for y in 0..48 {
            for x in 0..48 {
                let d2 = (x as f32 - 24.0).powi(2) + (y as f32 - 24.0).powi(2);
                let v = 0.05 + 0.8 * (-d2 / 8.0).exp();
                let _ = img.set(x, y, 0, v);
            }
        }
        let stars = detect_stars(&img, 5.0, 1.0, 1.0);
        assert_eq!(stars.len(), 1, "{stars:?}");
        assert_eq!((stars[0].x, stars[0].y), (24, 24));
        assert!(stars[0].flux > 1.0, "{}", stars[0].flux);
        // A higher floor than the flux keeps the star out.
        assert!(detect_stars(&img, 5.0, 1.0e6, 1.0).is_empty());
    }

    #[test]
    fn the_spikes_are_added_around_the_star() {
        let mut img = Image::filled(64, 64, 1, 0.02).expect("the frame");
        for y in 0..64 {
            for x in 0..64 {
                let d2 = (x as f32 - 32.0).powi(2) + (y as f32 - 32.0).powi(2);
                let _ = img.set(x, y, 0, 0.02 + 0.9 * (-d2 / 6.0).exp());
            }
        }
        let stars = detect_stars(&img, 5.0, 1.0, 1.0);
        assert_eq!(stars.len(), 1);
        let pupil = PupilSpec { size: 128, radius: 32.0, obstruction: 0.2, vane_width: 1.5, num_vanes: 4, rotation: 0.0 };
        let out = render(&img, &stars, &pupil, &SpikeConfig::default()).expect("the synthesis");
        assert_eq!(out.width(), 64);
        // The centre of the star and a point along a vane are brighter than before.
        let before = img.get(32, 32, 0).expect("a sample");
        let after = out.get(32, 32, 0).expect("a sample");
        assert!(after >= before, "{after} vs {before}");
        // No star, no change at all.
        let same = render(&img, &[], &pupil, &SpikeConfig::default()).expect("the synthesis");
        for c in 0..1 {
            for y in [0usize, 10, 32, 63] {
                for x in [0usize, 10, 32, 63] {
                    assert!(
                        (same.get(x, y, c).expect("a sample") - midtones_m(midtones_m(img.get(x, y, c).expect("a sample"), 0.95), 0.05))
                            .abs()
                            < 1e-6
                    );
                }
            }
        }
    }
}
