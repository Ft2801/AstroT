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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};

/// Parameters of the star halo removal.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HaloParams {
    /// Reduction level: 0 Extra Low, 1 Low, 2 Medium, 3 High.
    pub level: u8,
    /// The frame is linear data: the mask is evaluated after a 1/5 power and the result is
    /// returned to the linear domain.
    pub linear: bool,
}

/// The four levels of the dialog, as the fraction of the smooth excess they take away.
const LEVEL_STRENGTH: [f32; 4] = [0.25, 0.5, 0.75, 1.0];

/// Radius of the Gaussian that separates a halo from a star core, in pixels. A halo is tens of
/// pixels wide and a core a handful, so the smoothing keeps the halo and smooths the core away.
const SIGMA: f32 = 10.0;

/// Rec.601 luminance weights, the conversion the reference uses for its lightness channel.
const LUM: [f32; 3] = [0.299, 0.587, 0.114];

/// Bins of the histogram the background level is read from.
const BINS: usize = 4096;

/// A separable Gaussian blur of one plane with the border repeated, which is what the reference
/// blur does at the edges of the frame.
fn blur(plane: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    if w == 0 || h == 0 || plane.len() != w * h {
        return Vec::new();
    }
    let radius = (3.0 * sigma).round().max(1.0) as isize;
    let mut kernel = Vec::with_capacity((2 * radius + 1) as usize);
    let mut sum = 0.0_f32;
    for i in -radius..=radius {
        let x = i as f32;
        let v = (-(x * x) / (2.0 * sigma * sigma)).exp();
        kernel.push(v);
        sum += v;
    }
    crate::parx::each_mut(&mut kernel[..], |v| {
        *v /= sum;
    });
    let mut tmp = vec![0.0_f32; plane.len()];
    crate::parx::chunks_mut_enum(&mut (tmp)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut acc = 0.0_f32;
            for (k, weight) in kernel.iter().enumerate() {
                let sx = (x as isize + k as isize - radius).clamp(0, w as isize - 1) as usize;
                acc += weight * plane[y * w + sx];
            }
            row_out[x] = acc;
        }
    });
    let mut out = vec![0.0_f32; plane.len()];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut acc = 0.0_f32;
            for (k, weight) in kernel.iter().enumerate() {
                let sy = (y as isize + k as isize - radius).clamp(0, h as isize - 1) as usize;
                acc += weight * tmp[sy * w + x];
            }
            row_out[x] = acc;
        }
    });
    out
}

/// The median of a plane, read from a quantised histogram: the background of a frame is wanted
/// to a thousandth, not to the last bit, and a frame of forty megapixels has no room for a sort.
fn histogram_median(plane: &[f32]) -> f32 {
    if plane.is_empty() {
        return 0.0;
    }
    let mut histogram = vec![0_u32; BINS];
    let mut counted = 0_u32;
    for v in plane {
        if !v.is_finite() {
            continue;
        }
        let bin = ((v.clamp(0.0, 1.0) * (BINS as f32 - 1.0)).round() as usize).min(BINS - 1);
        histogram[bin] += 1;
        counted += 1;
    }
    if counted == 0 {
        return 0.0;
    }
    let half = counted / 2;
    let mut running = 0_u32;
    for (bin, count) in histogram.iter().enumerate() {
        running += *count;
        if running > half {
            return bin as f32 / (BINS as f32 - 1.0);
        }
    }
    1.0
}

/// The luminance plane of the frame in `[0, 1]`.
fn luminance(work: &[f32], w: usize, h: usize, channels: usize) -> Vec<f32> {
    let n = w * h;
    let mut light = vec![0.0_f32; n];
    match channels {
        1 => light.copy_from_slice(&work[..n]),
        3 => {
            crate::parx::each_mut_enum(&mut light[..n], |i, light_at| {
                (*light_at) = LUM[0] * work[i * 3] + LUM[1] * work[i * 3 + 1] + LUM[2] * work[i * 3 + 2];
            });
        }
        c => {
            crate::parx::each_mut_enum(&mut light[..n], |i, light_at| {
                let mut acc = 0.0_f32;
                for k in 0..c {
                    acc += work[i * c + k];
                }
                (*light_at) = acc / c as f32;
            });
        }
    }
    light
}

/// Apply the halo removal to an interleaved frame, returning the interleaved result.
pub fn compute_halo_removal(data: &[f32], w: usize, h: usize, channels: usize, p: &HaloParams) -> Result<Vec<f32>> {
    if w == 0 || h == 0 || channels == 0 || data.len() != w * h * channels {
        return Err(Error::param("halo", "the frame does not match its dimensions"));
    }
    let n = w * h;
    // The working buffer, clamped like the dialog.
    let mut work = vec![0.0_f32; data.len()];
    crate::parx::each_mut_zip(&mut (work)[..], data, |dst, src| {
        *dst = src.clamp(0.0, 1.0);
    });
    // The linearising pre-pass of the dialog.
    if p.linear {
        crate::parx::each_mut(&mut work[..], |v| {
            *v = v.powf(1.0 / 5.0);
        });
    }
    // The halo lives at a scale far above the core: the smoothed luminance carries it.
    let light = luminance(&work, w, h, channels);
    let smooth = blur(&light, w, h, SIGMA);
    let background = histogram_median(&smooth);
    let strength = LEVEL_STRENGTH[p.level.min(3) as usize];
    // The factor of every pixel: the smooth excess over the background against the light of the
    // pixel itself, so a bright core keeps its brightness and a flat background keeps its own.
    let mut out = work.clone();
    crate::parx::chunks_exact_mut_enum(&mut out[..n * channels], channels, |i, px| {
        let excess = (smooth[i] - background).max(0.0);
        if excess <= 0.0 {
            return;
        }
        let light_here = light[i].max(1e-4);
        let factor = (1.0 - strength * excess / light_here).clamp(0.0, 1.0);
        for (v, w) in px.iter_mut().zip(&work[i * channels..]) {
            *v = w * factor;
        }
    });
    if p.linear {
        crate::parx::each_mut(&mut out[..], |v| {
            *v = v.clamp(0.0, 1.0).powf(5.0);
        });
    }
    crate::parx::each_mut(&mut out[..], |v| {
        *v = v.clamp(0.0, 1.0);
    });
    Ok(out)
}

/// Apply the halo removal to an image in place.
pub fn apply_halo_removal(img: &mut Image, p: &HaloParams) -> Result<()> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let data = img.to_interleaved();
    let out = compute_halo_removal(&data, w, h, c, p)?;
    // the header stays: the solution, the profile, the dates
    img.replace_data(w, h, c, Image::from_interleaved(w, h, c, &out)?.into_data())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A frame with a dark sky and one bright star carrying a wide halo.
    fn star_with_halo(w: usize, h: usize) -> Vec<f32> {
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let mut data = vec![0.0_f32; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let r = (dx * dx + dy * dy).sqrt();
                // Core, then a halo that decays slowly.
                let core = 1.0 * (-(r * r) / (2.0 * 2.5 * 2.5)).exp();
                let halo = 0.25 * (-(r * r) / (2.0 * 18.0 * 18.0)).exp();
                let v = (0.05 + core + halo).clamp(0.0, 1.0);
                let i = (y * w + x) * 3;
                data[i] = v;
                data[i + 1] = v * 0.98;
                data[i + 2] = v * 0.95;
            }
        }
        data
    }

    #[test]
    fn the_header_stays_on_the_image() {
        let mut img = Image::from_interleaved(32, 32, 3, &star_with_halo(32, 32)).unwrap();
        img.meta.icc_profile = Some(vec![1, 2, 3]);
        img.meta.set("CRVAL1", astrot_core::CardValue::Real(83.8), "");
        apply_halo_removal(&mut img, &HaloParams { level: 1, linear: false }).unwrap();
        assert!(img.meta.icc_profile.is_some() && img.meta.get_f64("CRVAL1").is_some());
    }

    #[test]
    fn the_halo_ring_goes_down_and_the_sky_stays_where_it_is() {
        let (w, h) = (128, 128);
        let data = star_with_halo(w, h);
        let out = compute_halo_removal(&data, w, h, 3, &HaloParams { level: 3, linear: false }).unwrap();
        let ring = 18_usize; // inside the halo, outside the core
        let at = |buf: &[f32], dx: usize| buf[(64 * w + 64 + dx) * 3];
        let before = at(&data, ring);
        let after = at(&out, ring);
        assert!(after < before * 0.9, "the halo ring is suppressed: {before} -> {after}");
        let (fx, fy) = (3, 3); // far corner: the sky
        let i = (fy * w + fx) * 3;
        assert!((out[i] - data[i]).abs() < 0.05 * data[i].max(0.01), "the sky is left alone: {} -> {}", data[i], out[i]);
        // No sample leaves the range of the frame.
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn the_four_levels_reduce_more_as_the_level_rises() {
        let (w, h) = (96, 96);
        let data = star_with_halo(w, h);
        let ring_sample = |buf: &[f32]| buf[(48 * w + 48 + 16) * 3];
        let mut previous = f32::MAX;
        for level in 0..4u8 {
            let out = compute_halo_removal(&data, w, h, 3, &HaloParams { level, linear: false }).unwrap();
            let v = ring_sample(&out);
            assert!(v <= previous + 1e-6, "level {level} reduces at most as much as the one below: {v} against {previous}");
            previous = v;
        }
    }

    #[test]
    fn a_linear_frame_comes_back_in_its_own_domain() {
        let (w, h) = (64, 64);
        let data = star_with_halo(w, h);
        let out = compute_halo_removal(&data, w, h, 3, &HaloParams { level: 2, linear: true }).unwrap();
        // The sky of a linear frame is dark, and stays dark: the pre-pass is undone.
        let sky = data[(2 * w + 2) * 3];
        let after = out[(2 * w + 2) * 3];
        assert!(after <= sky + 0.02, "the sky is not lifted by the curve: {sky} -> {after}");
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn a_flat_frame_is_a_fixed_point() {
        // A uniform frame has no halo to remove: the mask is one and the frame comes back.
        let (w, h) = (32, 32);
        let data = vec![0.4_f32; w * h * 3];
        let out = compute_halo_removal(&data, w, h, 3, &HaloParams { level: 3, linear: false }).unwrap();
        for v in out {
            assert!((v - 0.4).abs() < 1e-3, "{v}");
        }
    }

    #[test]
    fn a_frame_that_does_not_match_its_dimensions_is_refused() {
        assert!(compute_halo_removal(&[0.0; 10], 8, 8, 1, &HaloParams::default()).is_err());
        assert!(compute_halo_removal(&[], 0, 0, 1, &HaloParams::default()).is_err());
    }
}
