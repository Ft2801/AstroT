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
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};

use crate::seamless::seamless_clone_normal;
use serde::{Deserialize, Serialize};

/// How the brush fills the blemish (`CorrectionMethod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HealMethod {
    /// Median of the three neighbouring patches whose medians are closest to the blemish.
    #[default]
    Standard,
    /// Best matching patch in the neighbourhood, blended with a Poisson solve.
    ContentAware,
    /// The clone stamp: the disc around [`HealParams::source`] copied onto the brush, feathered
    /// (`blend_clone_dab` of the clone stamp, the one the Correction Brush took over on 2026-12-06).
    Clone,
}

/// One brush stroke.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealParams {
    pub x: usize,
    pub y: usize,
    pub radius: usize,
    /// Feather fraction in `[0, 1]`; 0 is a hard edge.
    pub feather: f32,
    /// Opacity in `[0, 1]`.
    pub opacity: f32,
    /// Channels to correct (`[red, green, blue]`); mono images use the first entry only.
    pub channels: [bool; 3],
    pub method: HealMethod,
    /// The point the clone stamp copies from ([`HealMethod::Clone`] only).
    #[serde(default)]
    pub source: Option<[usize; 2]>,
}

impl Default for HealParams {
    fn default() -> Self {
        Self { x: 0, y: 0, radius: 8, feather: 0.5, opacity: 1.0, channels: [true, true, true], method: HealMethod::Standard, source: None }
    }
}

fn channel_list(p: &HealParams, channels: usize) -> Vec<usize> {
    let mut out = Vec::new();
    if channels >= 3 {
        for (i, on) in p.channels.iter().enumerate() {
            if *on {
                out.push(i);
            }
        }
    } else if p.channels[0] || p.channels[1] || p.channels[2] {
        out.push(0);
    }
    out
}

/// Get a sample of a plane with channel-contiguous storage.
#[inline]
fn sample(d: &[f32], np: usize, i: usize, ch: usize) -> f32 {
    d[ch * np + i]
}

fn set_sample(d: &mut [f32], np: usize, i: usize, ch: usize, v: f32) {
    d[ch * np + i] = v;
}

/// `medianCircle`: upper median of every sample of `channels` inside the circle.
fn median_circle(img: &Image, cx: i64, cy: i64, radius: i64, channels: &[usize]) -> f32 {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let np = img.width() * img.height();
    let x0 = (cx - radius).max(0);
    let x1 = (cx + radius + 1).min(w);
    let y0 = (cy - radius).max(0);
    let y1 = (cy + radius + 1).min(h);
    if x0 >= x1 || y0 >= y1 {
        return 0.0;
    }
    let d = img.data();
    let mut vals: Vec<f32> = Vec::new();
    for &ch in channels {
        for y in y0..y1 {
            for x in x0..x1 {
                if (x - cx) * (x - cx) + (y - cy) * (y - cy) <= radius * radius {
                    vals.push(sample(d, np, (y as usize) * img.width() + x as usize, ch));
                }
            }
        }
    }
    if vals.is_empty() {
        return 0.0;
    }
    let n = vals.len();
    vals.select_nth_unstable_by(n / 2, |a, b| crate::parx::cmp_nan_last(a, b));
    vals[n / 2]
}

/// `Standard` fill: six candidate centres at 60 degree steps, the three with the closest
/// median, then a median blend with feather and opacity.
// The reference's `3.14159f / 180.0f`, deliberately not `f32::consts::PI` (they differ in the last bit).
#[allow(clippy::approx_constant)]
fn remove_standard(img: &mut Image, p: &HealParams, channels: &[usize]) {
    let (w, h) = (img.width(), img.height());
    let np = w * h;
    let x = p.x as i64;
    let y = p.y as i64;
    let radius = p.radius as i64;
    let mut centers = Vec::with_capacity(6);
    for ang in [0, 60, 120, 180, 240, 300] {
        let rrad = ang as f32 * 3.14159 / 180.0;
        centers.push((x + (rrad.cos() * (radius as f32 * 1.5)) as i64, y + (rrad.sin() * (radius as f32 * 1.5)) as i64));
    }
    let tgt = median_circle(img, x, y, radius, channels);
    let mut diffs: Vec<(f32, usize)> =
        centers.iter().enumerate().map(|(i, c)| ((median_circle(img, c.0, c.1, radius, channels) - tgt).abs(), i)).collect();
    crate::parx::sort_stable(&mut diffs[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let sel: Vec<(i64, i64)> = diffs.iter().take(3).map(|(_, i)| centers[*i]).collect();
    let src = img.data().to_vec();
    let d = img.data_mut();
    let x0 = (x - radius).max(0) as usize;
    let x1 = (x + radius + 1).min(w as i64) as usize;
    let y0 = (y - radius).max(0) as usize;
    let y1 = (y + radius + 1).min(h as i64) as usize;
    for &ch in channels {
        for i in y0..y1 {
            for j in x0..x1 {
                let dx = j as i64 - x;
                let dy = i as i64 - y;
                // `const float dist = std::hypot(j - x, i - y)`: the hypot of two ints in double,
                // stored as a float; the weight is then computed in single precision.
                let dist = (dx as f64).hypot(dy as f64) as f32;
                if dist > radius as f32 {
                    continue;
                }
                let weight = if p.feather > 0.0 { ((radius as f32 - dist) / (radius as f32 * p.feather)).clamp(0.0, 1.0) } else { 1.0 };
                let mut samples = Vec::with_capacity(sel.len());
                for c in &sel {
                    let sj = j as i64 + (c.0 - x);
                    let si = i as i64 + (c.1 - y);
                    if sj >= 0 && sj < w as i64 && si >= 0 && si < h as i64 {
                        samples.push(sample(&src, np, si as usize * w + sj as usize, ch));
                    }
                }
                let orig = sample(&src, np, i * w + j, ch);
                let repl = if samples.is_empty() {
                    orig
                } else {
                    let n = samples.len();
                    samples.select_nth_unstable_by(n / 2, |a, b| crate::parx::cmp_nan_last(a, b));
                    samples[n / 2]
                };
                let idx = i * w + j;
                set_sample(d, np, idx, ch, (1.0 - p.opacity * weight) * orig + (p.opacity * weight) * repl);
            }
        }
    }
}

/// `ContentAware` fill: masked SSD template match, then the seamless clone of OpenCV.
/// False when the reference would fall through to the median fill (no room for the template).
fn remove_content_aware(img: &mut Image, p: &HealParams) -> Result<bool> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let np = w * h;
    let radius = p.radius;
    let search_rad = radius * 4;
    let pad = search_rad + 20;
    let x0 = p.x.saturating_sub(pad);
    let y0 = p.y.saturating_sub(pad);
    let x1 = (p.x + pad + 1).min(w);
    let y1 = (p.y + pad + 1).min(h);
    let roi_w = x1.saturating_sub(x0);
    let roi_h = y1.saturating_sub(y0);
    if roi_w == 0 || roi_h == 0 {
        return Ok(false);
    }
    let t_rad = radius + 2;
    let t_size = 2 * t_rad + 1;
    let cx = (p.x - x0) as i64;
    let cy = (p.y - y0) as i64;
    let t_rad_i = t_rad as i64;
    // Too close to the border for the template: the reference falls through to the median fill.
    if cx - t_rad_i < 0 || cy - t_rad_i < 0 || cx + t_rad_i >= roi_w as i64 || cy + t_rad_i >= roi_h as i64 {
        return Ok(false);
    }
    // ROI in 8-bit RGB, as the reference hands it to OpenCV (truncating conversion).
    let src = img.data().to_vec();
    let mut roi = vec![0u8; roi_w * roi_h * 3];
    for j in 0..roi_h {
        for i in 0..roi_w {
            let sx = x0 + i;
            let sy = y0 + j;
            let idx = sy * w + sx;
            let (r, g, b) = if c >= 3 { (src[idx], src[np + idx], src[2 * np + idx]) } else { (src[idx], src[idx], src[idx]) };
            let o = (j * roi_w + i) * 3;
            roi[o] = (r * 255.0).clamp(0.0, 255.0) as u8;
            roi[o + 1] = (g * 255.0).clamp(0.0, 255.0) as u8;
            roi[o + 2] = (b * 255.0).clamp(0.0, 255.0) as u8;
        }
    }
    // The hole of the template (`cv::circle(tMask, (tRad, tRad), radius, 0, FILLED)`), drawn the
    // way OpenCV rasterises a filled circle.
    let mut hole = vec![0u8; t_size * t_size];
    astrot_cv::ocv::fill_circle(&mut hole, t_size, t_size, t_rad as i64, t_rad as i64, radius as i64, 1);
    let mask = |dx: i64, dy: i64| -> bool { hole[((dy + t_rad as i64) as usize) * t_size + (dx + t_rad as i64) as usize] != 0 };
    // Masked squared differences over every valid top-left position of the template.
    let max_x = roi_w - t_size;
    let max_y = roi_h - t_size;
    // The self match suppressed on the result: `cv::circle(matchResult, (cx - tRad, cy - tRad),
    // radius + 5, FLT_MAX, FILLED)`.
    let (rw, rh) = (max_x + 1, max_y + 1);
    let mut excluded = vec![0u8; rw * rh];
    astrot_cv::ocv::fill_circle(&mut excluded, rw, rh, cx - t_rad as i64, cy - t_rad as i64, (radius + 5) as i64, 1);
    let row_best = |ty: usize| -> Option<(f64, usize, usize)> {
        let mut best: Option<(f64, usize, usize)> = None;
        for tx in 0..=max_x {
            if excluded[ty * rw + tx] != 0 {
                continue;
            }
            let mut acc = 0.0f64;
            for my in 0..t_size {
                for mx in 0..t_size {
                    if mask(mx as i64 - t_rad as i64, my as i64 - t_rad as i64) {
                        continue;
                    }
                    let a = ((ty + my) * roi_w + tx + mx) * 3;
                    let b = ((cy as usize - t_rad + my) * roi_w + (cx as usize - t_rad + mx)) * 3;
                    for k in 0..3 {
                        let d = roi[a + k] as f64 - roi[b + k] as f64;
                        acc += d * d;
                    }
                }
            }
            if best.is_none_or(|(v, _, _)| acc < v) {
                best = Some((acc, tx, ty));
            }
        }
        best
    };
    let row_bests: Vec<Option<(f64, usize, usize)>> = if (max_y + 1) * (max_x + 1) * t_size < crate::parx::MIN_LEN {
        (0..=max_y).map(row_best).collect()
    } else {
        use rayon::prelude::*;
        (0..=max_y).into_par_iter().map(row_best).collect()
    };
    let mut best: Option<(f64, usize, usize)> = None;
    for cand in row_bests.into_iter().flatten() {
        if best.is_none_or(|(v, _, _)| cand.0 < v) {
            best = Some(cand);
        }
    }
    let Some((_, bx, by)) = best else {
        return Ok(false);
    };
    // The seamless clone of OpenCV, `NORMAL_CLONE`, on the byte patch and the byte window,
    // with the circular clone mask of the reference: the gradient of the patch inside the
    // mask and the gradient of the window outside it solve the Poisson equation with the
    // window border as the condition.
    let mut patch = vec![0u8; t_size * t_size * 3];
    for my in 0..t_size {
        for mx in 0..t_size {
            let b = ((by + my) * roi_w + bx + mx) * 3;
            let o = (my * t_size + mx) * 3;
            patch[o..o + 3].copy_from_slice(&roi[b..b + 3]);
        }
    }
    let mut clone_mask = vec![0u8; t_size * t_size];
    astrot_cv::ocv::fill_circle(&mut clone_mask, t_size, t_size, t_rad as i64, t_rad as i64, radius as i64, 255);
    let out = seamless_clone_normal(&patch, t_size, t_size, &roi, roi_w, roi_h, &clone_mask, cx, cy);
    let d = img.data_mut();
    for i in 0..roi_h {
        for j in 0..roi_w {
            let dx = (x0 + j) as f64 - p.x as f64;
            let dy = (y0 + i) as f64 - p.y as f64;
            // As the reference: the hypot of the two ints stored as a float, the rest in float.
            let dist = dx.hypot(dy) as f32;
            if dist > (radius + 2) as f32 {
                continue;
            }
            let weight: f32 = if dist > radius as f32 { 0.0 } else { 1.0 };
            let w_op = weight * p.opacity;
            if w_op <= 0.001 {
                continue;
            }
            let sx = x0 + j;
            let sy = y0 + i;
            let idx = sy * w + sx;
            let o = (i * roi_w + j) * 3;
            let r = out[o] as f32 / 255.0;
            let g = out[o + 1] as f32 / 255.0;
            let b = out[o + 2] as f32 / 255.0;
            if c == 3 {
                d[idx] = d[idx] * (1.0 - w_op) + r * w_op;
                d[np + idx] = d[np + idx] * (1.0 - w_op) + g * w_op;
                d[2 * np + idx] = d[2 * np + idx] * (1.0 - w_op) + b * w_op;
            } else {
                let gray = (r + g + b) / 3.0;
                d[idx] = d[idx] * (1.0 - w_op) + gray * w_op;
            }
        }
    }
    Ok(true)
}

/// Apply one brush stroke in place.
pub fn remove_blemish(img: &mut Image, p: &HealParams) -> Result<()> {
    if p.radius == 0 {
        return Err(Error::param("radius", "the brush radius must be at least one pixel, aborting."));
    }
    if p.x >= img.width() || p.y >= img.height() {
        return Err(Error::param("position", "the brush lies outside the image, aborting."));
    }
    if !(0.0..=1.0).contains(&p.feather) || !(0.0..=1.0).contains(&p.opacity) {
        return Err(Error::param("brush", "feather and opacity run from 0 to 1, aborting."));
    }
    let channels = channel_list(p, img.channels());
    if channels.is_empty() {
        return Err(Error::param("channels", "no channel selected, aborting."));
    }
    if p.method == HealMethod::Clone {
        let [sx, sy] = p.source.ok_or_else(|| Error::param("source", "the clone stamp needs a source point, aborting."))?;
        if sx >= img.width() || sy >= img.height() {
            return Err(Error::param("source", "the source of the clone stamp lies outside the image, aborting."));
        }
        let (w, h) = (img.width(), img.height());
        for c in channels {
            if let Some(plane) = img.plane_mut(c) {
                crate::clone_stamp::blend_clone_dab(
                    plane,
                    w,
                    h,
                    (p.x as i64, p.y as i64),
                    (sx as i64, sy as i64),
                    p.radius,
                    f64::from(p.feather),
                    f64::from(p.opacity),
                );
            }
        }
        Ok(())
    } else if p.method == HealMethod::ContentAware && remove_content_aware(img, p)? {
        // The reference's content aware fill, on a colour or a grey frame.
        Ok(())
    } else {
        // The median fill, also where the content aware fill finds no room (the reference falls through).
        remove_standard(img, p, &channels);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_clone_method_copies_the_source_disc() {
        let (w, h) = (32, 32);
        let mut img = Image::filled(w, h, 3, 0.1).unwrap();
        for c in 0..3 {
            for y in 4..10 {
                for x in 4..10 {
                    let _ = img.set(x, y, c, 0.9);
                }
            }
        }
        let p = HealParams { x: 20, y: 20, radius: 3, feather: 0.0, method: HealMethod::Clone, source: Some([7, 7]), ..Default::default() };
        remove_blemish(&mut img, &p).unwrap();
        for c in 0..3 {
            assert!((img.get(20, 20, c).unwrap() - 0.9).abs() < 1e-6);
        }
        // Without a source, or with one off the frame, the stamp refuses.
        assert!(remove_blemish(&mut img, &HealParams { source: None, ..p.clone() }).is_err());
        assert!(remove_blemish(&mut img, &HealParams { source: Some([40, 3]), ..p }).is_err());
    }

    fn cloudy(w: usize, h: usize) -> Image {
        let mut d = vec![0.0f32; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let v = 0.3 + 0.2 * ((x as f32 * 0.2).sin() * (y as f32 * 0.17).cos());
                for c in 0..3 {
                    d[c * w * h + y * w + x] = v * (1.0 - 0.1 * c as f32);
                }
            }
        }
        Image::from_planar(w, h, 3, d).unwrap()
    }

    #[test]
    fn standard_removes_a_hot_pixel() {
        let mut img = cloudy(64, 64);
        let np = 64 * 64;
        let idx = 32 * 64 + 32;
        for c in 0..3 {
            img.data_mut()[c * np + idx] = 1.0;
        }
        let before = img.get(32, 32, 0).unwrap();
        let p = HealParams { x: 32, y: 32, radius: 4, feather: 0.5, opacity: 1.0, ..Default::default() };
        remove_blemish(&mut img, &p).unwrap();
        let after = img.get(32, 32, 0).unwrap();
        assert!(before - after > 0.4, "before {before} after {after}");
    }

    #[test]
    fn opacity_zero_keeps_the_image() {
        let mut img = cloudy(32, 32);
        let before = img.data().to_vec();
        let p = HealParams { x: 16, y: 16, radius: 3, opacity: 0.0, ..Default::default() };
        remove_blemish(&mut img, &p).unwrap();
        assert_eq!(img.data(), before.as_slice());
    }

    #[test]
    fn channels_restrict_the_correction() {
        let mut img = cloudy(32, 32);
        let np = 32 * 32;
        let idx = 16 * 32 + 16;
        img.data_mut()[idx] = 1.0;
        let g_before = img.data()[np + idx];
        let p = HealParams {
            x: 16,
            y: 16,
            radius: 3,
            opacity: 1.0,
            feather: 0.0,
            channels: [true, false, false],
            method: HealMethod::Standard,
            source: None,
        };
        remove_blemish(&mut img, &p).unwrap();
        assert_eq!(img.data()[np + idx], g_before);
    }

    #[test]
    fn mono_images_work_and_bad_inputs_are_rejected() {
        let mut img = Image::filled(16, 16, 1, 0.4).unwrap();
        img.set(8, 8, 0, 1.0);
        let p = HealParams { x: 8, y: 8, radius: 2, ..Default::default() };
        remove_blemish(&mut img, &p).unwrap();
        assert!(img.get(8, 8, 0).unwrap() < 0.9);
        assert!(remove_blemish(&mut img, &HealParams { radius: 0, ..Default::default() }).is_err());
        assert!(remove_blemish(&mut img, &HealParams { x: 99, y: 0, ..Default::default() }).is_err());
    }
}
