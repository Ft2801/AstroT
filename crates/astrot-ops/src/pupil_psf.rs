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
// by Fabio Tempera (Ft2801) in 2026.  The segmented pupil is its image.
//
// The zoom of the double precision tiles reproduces `cv::resize` with `INTER_LINEAR`;
// OpenCV, Copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation, Itseez Inc. and
// contributors, Apache-2.0.
// -----------------------------------------------------------------------------

//! Diffraction spikes from the pupil of a telescope: the transform of the pupil is the pattern of
//! a point of light, and every star of the frame gets its share of it.

use crate::pocketfft::{C32, numpy_fft2};
use astrot_core::{Image, Result};
use astrot_cv::smooth::gaussian_blur_32f_ksize;

/// One star of the reference list, `x` and `y` truncated to whole pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpikeStar {
    pub x: i64,
    pub y: i64,
    pub flux: f64,
    pub a: f64,
    pub b: f64,
}

/// The pupil of the telescope, as the Aperture group of the dialog describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PupilSpec {
    pub size: usize,
    pub radius: f64,
    pub obstruction: f64,
    pub vane_width: f64,
    pub num_vanes: usize,
    pub rotation: f64,
    /// The pupil of eighteen hexagonal segments instead of the circular one.
    pub segmented: bool,
}

impl Default for PupilSpec {
    fn default() -> Self {
        Self { size: 1024, radius: 128.0, obstruction: 0.2, vane_width: 4.0, num_vanes: 4, rotation: 0.0, segmented: false }
    }
}

/// Everything the synthesis needs besides the pupil.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpikeConfig {
    pub flux_min: f64,
    pub flux_max: f64,
    pub bscale_min: f64,
    pub bscale_max: f64,
    pub shrink_min: f64,
    pub shrink_max: f64,
    pub color_boost: f64,
    pub blur_sigma: f64,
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
        }
    }
}

/// `_midtones_m`: the midtone transfer function of the reference in single precision, with the two
/// ends pinned and the exact midtone mapped to one half.
#[inline(always)]
pub fn midtones_m(x: f32, m: f64) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x == 0.0 {
        return 0.0;
    }
    if x == 1.0 {
        return 1.0;
    }
    if (x - m as f32).abs() < 1e-7 {
        return 0.5;
    }
    let mut den = (2.0 * m - 1.0) as f32 * x;
    den -= m as f32;
    den += 1e-12;
    ((m - 1.0) as f32 * x / den).clamp(0.0, 1.0)
}

/// The frame without its stretch (`_midtones_m` at 0.95).
pub fn unstretched(img: &Image) -> Vec<Vec<f32>> {
    img.planes().take(3).map(|p| crate::parx::map_collect(p, |v| midtones_m(*v, 0.95))).collect()
}

/// The plane the stars are found on: the Rec. 709 luminance of the unstretched frame.
pub fn detection_plane(lin: &[Vec<f32>]) -> Vec<f32> {
    if lin.len() < 3 {
        return lin.first().cloned().unwrap_or_default();
    }
    crate::parx::collect_range(lin[0].len(), |i| 0.2126 * lin[0][i] + 0.7152 * lin[1][i] + 0.0722 * lin[2][i])
}

/// `_make_pupil`: a disc, its central obstruction and the vanes that cross it.
pub fn circular_pupil(spec: &PupilSpec) -> Vec<f32> {
    let size = spec.size;
    let half = (size / 2) as i64;
    // np.linspace(0, pi, n, endpoint=False) + rot
    let step = std::f64::consts::PI / spec.num_vanes.max(1) as f64;
    let rot = spec.rotation * (std::f64::consts::PI / 180.0);
    let vanes: Vec<(f64, f64)> = if spec.num_vanes >= 2 {
        (0..spec.num_vanes).map(|k| k as f64 * step + rot).map(|a| (a.cos(), a.sin())).collect()
    } else {
        Vec::new()
    };
    let mut pupil = vec![0.0_f32; size * size];
    crate::parx::chunks_mut_enum(&mut pupil[..], size, |y, row| {
        let dy = (y as i64 - half) as f64;
        for (x, v) in row.iter_mut().enumerate() {
            let dx = (x as i64 - half) as f64;
            let r = (dx * dx + dy * dy).sqrt();
            let open = r <= spec.radius
                && r >= spec.radius * spec.obstruction
                && vanes.iter().all(|(c, s)| (dx * c + dy * s).abs() >= spec.vane_width);
            *v = if open { 1.0 } else { 0.0 };
        }
    });
    pupil
}

/// `_load_pupil_from_png`: the segmented pupil, turned by the rotation of the window.
pub fn segmented_pupil(rotation: f64) -> Vec<f32> {
    const SIDE: usize = 1024;
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for run in include_bytes!("../assets/segmented_pupil.rle").chunks_exact(3) {
        let n = usize::from(run[0]) | usize::from(run[1]) << 8;
        out.resize((out.len() + n).min(SIDE * SIDE), f32::from(run[2]) / 255.0);
    }
    out.resize(SIDE * SIDE, 0.0);
    if rotation.abs() > 1e-3 {
        // getRotationMatrix2D about the centre; the border of the pupil is dark.
        let angle = rotation * std::f64::consts::PI / 180.0;
        let (a, b) = (angle.cos(), angle.sin());
        let c = (SIDE / 2) as f64;
        let m = [a, b, (1.0 - a) * c - b * c, -b, a, b * c + (1.0 - a) * c];
        let mut turned = vec![0.0f32; out.len()];
        astrot_cv::warp::warp_affine_linear_replicate(&out, SIDE, SIDE, 1, &m, &mut turned);
        return turned;
    }
    out
}

/// `fftshift` (`half = n / 2`) and `ifftshift` (`half = n - n / 2`) of a square plane.
fn roll(data: &[C32], n: usize, half: usize) -> Vec<C32> {
    let mut out = vec![C32::default(); data.len()];
    crate::parx::chunks_mut_enum(&mut out[..], n, |y, row| {
        let src = ((y + n - half % n) % n) * n;
        for (x, v) in row.iter_mut().enumerate() {
            *v = data[src + (x + n - half % n) % n];
        }
    });
    out
}

/// `cv2.GaussianBlur(a, (k, k), sigma)` with `k = ceil(6 sigma) | 1`.
fn blur(src: &[f32], n: usize, sigma: f64) -> Vec<f32> {
    let k = (6.0 * sigma).ceil() as usize | 1;
    let mut out = vec![0.0f32; src.len()];
    gaussian_blur_32f_ksize(src, &mut out, n, n, k, sigma);
    out
}

/// `_simulate_psf`: the pupil blurred a little, the squared modulus of its transform,
/// blurred again, and scaled for the wavelength. The side of the kernel comes with it.
pub fn simulate_psf(pupil: &[f32], size: usize, wavelength_scale: f64, blur_sigma: f64) -> (Vec<f32>, usize) {
    let sp = blur(pupil, size, 0.1 * wavelength_scale);
    // np.fft.fft2 of the float32 plane: complex64 through pocketfft
    let plane: Vec<C32> = crate::parx::map_collect(&sp[..], |v| C32::new(*v, 0.0));
    let mut plane = roll(&plane, size, size - size / 2);
    numpy_fft2(&mut plane, size, size, true);
    let plane = roll(&plane, size, size / 2);
    // np.abs of single precision complex samples, squared
    let mut intensity: Vec<f32> = crate::parx::map_collect(&plane[..], |c| {
        let m = astrot_cv::npmath::cabsf(c.r, c.i);
        m * m
    });
    let top = |v: &[f32]| v.iter().copied().fold(0.0_f32, f32::max);
    let max = top(&intensity) + 1e-8;
    crate::parx::each_mut(&mut intensity[..], |v| *v /= max);
    let mut psf = if blur_sigma > 0.0 { blur(&intensity, size, blur_sigma) } else { intensity };
    let max = top(&psf).max(1e-8);
    crate::parx::each_mut(&mut psf[..], |v| *v /= max);
    if wavelength_scale == 1.0 {
        return (psf, size);
    }
    let n = (size as f64 * wavelength_scale).round_ties_even() as usize;
    if n == 0 {
        return (psf, size);
    }
    // cv2.resize INTER_LINEAR of a float32 plane: the IPP path of the wheels
    let mut scaled = astrot_cv::fops::resize_linear_ipp(&psf, size, size, n, n);
    let max = top(&scaled) + 1e-12;
    crate::parx::each_mut(&mut scaled[..], |v| *v /= max);
    (scaled, n)
}

/// `_extract_center_tile`: the square at the centre of the kernel, zero-padded when the
/// kernel is smaller than the tile.
pub fn extract_center_tile(psf: &[f32], n: usize, tile: usize) -> Vec<f32> {
    let start = (n / 2).saturating_sub(tile / 2);
    let mut out = vec![0.0_f32; tile * tile];
    let take = n.saturating_sub(start).min(tile);
    for y in 0..take {
        let from = (start + y) * n + start;
        out[y * tile..y * tile + take].copy_from_slice(&psf[from..from + take]);
    }
    out
}

/// `_boost_shrink_from_flux`: the gain and the shrink of a star, straight lines in the flux.
pub fn boost_shrink_from_flux(flux: f64, c: &SpikeConfig) -> (f64, f64) {
    let f = flux.max(c.flux_min).min(c.flux_max);
    let alpha = if c.flux_max <= c.flux_min { 0.0 } else { (f - c.flux_min) / (c.flux_max - c.flux_min) };
    (c.bscale_min + alpha * (c.bscale_max - c.bscale_min), c.shrink_max - alpha * (c.shrink_max - c.shrink_min))
}

/// `_measure_star_color`: the mean colour of the patch around the star, divided by its
/// largest channel, so a grey star is `[1, 1, 1]`.
pub fn measure_star_color(img: &Image, x: i64, y: i64, radius: i64) -> [f64; 3] {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let planes: Vec<&[f32]> = img.planes().collect();
    if planes.len() != 3 {
        return [1.0; 3];
    }
    let (x0, x1) = ((x - radius).max(0), (x + radius + 1).min(w));
    let (y0, y1) = ((y - radius).max(0), (y + radius + 1).min(h));
    if x1 <= x0 || y1 <= y0 {
        return [1.0; 3];
    }
    let n = ((x1 - x0) * (y1 - y0)) as f32;
    let mut mean = [0.0f32; 3];
    for (m, p) in mean.iter_mut().zip(&planes) {
        let mut s = 0.0f32;
        for yy in y0..y1 {
            for v in &p[(yy * w + x0) as usize..(yy * w + x1) as usize] {
                s += v.clamp(0.0, 1.0);
            }
        }
        *m = s / n;
    }
    let mx = mean.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if f64::from(mx) < 1e-9 {
        return [1.0; 3];
    }
    mean.map(|v| f64::from(v / mx))
}

/// The patch of one star: its side and the three planes.
fn star_patch(img: &Image, star: &SpikeStar, psf: &[(Vec<f32>, usize); 3], cfg: &SpikeConfig) -> Option<(usize, [Vec<f32>; 3])> {
    if star.x < 0 || star.y < 0 || star.x >= img.width() as i64 || star.y >= img.height() as i64 {
        return None;
    }
    let brightness = (star.flux.ln_1p() / 8.0).clamp(0.1, 3.0);
    let mut tile = ((256.0 + brightness * 20.0) as usize).min(768);
    tile += tile % 2;
    let ratio = measure_star_color(img, star.x, star.y, 3);
    let (gain, shrink) = boost_shrink_from_flux(star.flux, cfg);
    let z = 1.0 / shrink;
    let side = (tile as f64 * z).round_ties_even() as usize;
    if side == 0 {
        return Some((2, [vec![0.0; 4], vec![0.0; 4], vec![0.0; 4]]));
    }
    let plane = |c: usize| {
        let t = extract_center_tile(&psf[c].0, psf[c].1, tile);
        let t: Vec<f64> = t.iter().map(|v| f64::from(*v) * brightness * ratio[c] * cfg.color_boost * gain).collect();
        // cv2.resize INTER_LINEAR of the float64 tile: the IPP path of the wheels
        let t = if z == 1.0 { t } else { astrot_cv::fops::resize_linear_ipp_f64(&t, tile, tile, side, side) };
        t.into_iter().map(|v| v.clamp(0.0, 1.0) as f32).collect::<Vec<f32>>()
    };
    Some((side, [plane(0), plane(1), plane(2)]))
}

/// The whole synthesis: the light of every star is added to the unstretched frame in the order of
/// the list, and the sum is stretched back.
pub fn render(img: &Image, lin: &[Vec<f32>], stars: &[SpikeStar], pupil: &PupilSpec, cfg: &SpikeConfig) -> Result<Image> {
    let (w, h) = (img.width(), img.height());
    let (p, size) = if pupil.segmented { (segmented_pupil(pupil.rotation), 1024) } else { (circular_pupil(pupil), pupil.size) };
    let psf = [1.15, 1.0, 0.85].map(|s| simulate_psf(&p, size, s, cfg.blur_sigma));
    let mut canvas = [vec![0.0_f32; w * h], vec![0.0_f32; w * h], vec![0.0_f32; w * h]];
    // The patches of a batch on every core, added in the order of the stars.
    for batch in stars.chunks(64) {
        let patches = crate::parx::map_collect(batch, |s| star_patch(img, s, &psf, cfg));
        crate::parx::each_mut_enum(&mut canvas[..], |c, plane| {
            for (star, patch) in batch.iter().zip(&patches) {
                let Some((side, planes)) = patch else { continue };
                let n = *side as i64;
                let (py, px) = (star.y - n / 2, star.x - n / 2);
                let (x0, x1) = (px.max(0), (px + n).min(w as i64));
                if x0 >= x1 {
                    continue;
                }
                for y in py.max(0)..(py + n).min(h as i64) {
                    let dst = &mut plane[(y * w as i64 + x0) as usize..(y * w as i64 + x1) as usize];
                    let from = ((y - py) * n + (x0 - px)) as usize;
                    for (d, s) in dst.iter_mut().zip(&planes[c][from..]) {
                        *d += *s;
                    }
                }
            }
        });
    }
    let mut out = img.clone();
    let mono = lin.len() < 3;
    for (c, plane) in out.planes_mut().take(3).enumerate() {
        let l = &lin[c.min(lin.len() - 1)];
        crate::parx::each_mut_enum(&mut plane[..], |i, v| {
            let spike = if mono { 0.2126 * canvas[0][i] + 0.7152 * canvas[1][i] + 0.0722 * canvas[2][i] } else { canvas[c][i] };
            *v = midtones_m((l[i] + spike).clamp(0.0, 1.0), 0.05);
        });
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
        let mut last = 0.0;
        for i in 0..=100 {
            let v = midtones_m(i as f32 / 100.0, 0.3);
            assert!(v >= last - 1e-6);
            last = v;
        }
    }

    #[test]
    fn the_pupil_has_a_hole_and_the_vanes_cut_it() {
        let spec = PupilSpec { size: 64, radius: 24.0, obstruction: 0.3, vane_width: 2.0, ..PupilSpec::default() };
        let p = circular_pupil(&spec);
        let at = |x: usize, y: usize| p[y * 64 + x];
        assert_eq!(at(2, 2), 0.0);
        assert_eq!(at(32, 32), 0.0, "the obstruction is dark");
        assert_eq!(at(32, 45), 0.0, "the vanes cut the disc");
        assert_eq!(at(45, 45), 0.0, "the 45 degree vane runs through the corner");
        assert_eq!(at(50, 40), 1.0, "between two vanes the pupil is open");
    }

    #[test]
    fn the_segmented_pupil_fills_its_frame() {
        let p = segmented_pupil(0.0);
        assert_eq!(p.len(), 1024 * 1024);
        assert_eq!(p[0], 0.0);
        assert_eq!(p[512 * 1024 + 512], 0.0, "the centre is dark");
        assert!(p.iter().filter(|v| **v == 1.0).count() > 20_000);
        let turned = segmented_pupil(30.0);
        assert!(p != turned);
    }

    #[test]
    fn the_transform_of_a_disc_is_a_peak_with_rings() {
        let spec = PupilSpec { size: 64, radius: 20.0, obstruction: 0.0, vane_width: 0.0, num_vanes: 0, ..PupilSpec::default() };
        let p = circular_pupil(&spec);
        let (psf, n) = simulate_psf(&p, 64, 1.0, 0.0);
        assert_eq!(n, 64);
        let centre = psf[32 * 64 + 32];
        assert!((centre - 1.0).abs() < 1e-6, "{centre}");
        assert!(psf[32 * 64 + 20] < centre);
        let (blue, bw) = simulate_psf(&p, 64, 0.85, 0.0);
        assert_eq!(bw, 54);
        assert!((blue.iter().copied().fold(0.0_f32, f32::max) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_gain_and_the_shrink_follow_the_flux() {
        let c = SpikeConfig::default();
        assert_eq!(boost_shrink_from_flux(0.0, &c), (10.0, 5.0));
        assert_eq!(boost_shrink_from_flux(1000.0, &c), (30.0, 1.0));
        assert_eq!(boost_shrink_from_flux(165.0, &c), (20.0, 3.0));
    }

    #[test]
    fn a_grey_star_is_grey_and_a_red_one_is_red() {
        let img = Image::filled(8, 8, 3, 0.5).expect("the frame");
        assert_eq!(measure_star_color(&img, 4, 4, 3), [1.0, 1.0, 1.0]);
        let mut img = Image::filled(8, 8, 3, 0.2).expect("the frame");
        for v in img.plane_mut(0).expect("the red plane") {
            *v = 0.8;
        }
        let [r, g, b] = measure_star_color(&img, 4, 4, 3);
        assert!(r == 1.0 && (g - 0.25).abs() < 1e-6 && g == b);
        let mono = Image::filled(8, 8, 1, 0.5).expect("the frame");
        assert_eq!(measure_star_color(&mono, 4, 4, 3), [1.0, 1.0, 1.0]);
    }

    #[test]
    fn the_spikes_are_added_around_the_star() {
        let img = Image::filled(64, 64, 1, 0.02).expect("the frame");
        let lin = unstretched(&img);
        let pupil = PupilSpec { size: 128, radius: 32.0, vane_width: 1.5, ..PupilSpec::default() };
        let star = SpikeStar { x: 32, y: 32, flux: 80.0, a: 2.0, b: 2.0 };
        let out = render(&img, &lin, &[star], &pupil, &SpikeConfig::default()).expect("the synthesis");
        let at = |i: &Image, x: usize, y: usize| i.get(x, y, 0).expect("a sample");
        assert!(at(&out, 32, 32) > at(&img, 32, 32));
        // No star, nothing but the round trip of the stretch.
        let same = render(&img, &lin, &[], &pupil, &SpikeConfig::default()).expect("the synthesis");
        assert!((at(&same, 10, 10) - at(&img, 10, 10)).abs() < 1e-5);
    }
}
