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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HqStar {
    /// Sub-pixel column of the centre.
    pub x: f32,
    /// Sub-pixel row of the centre.
    pub y: f32,
    /// Peak value above the background, over the whole range above it.
    pub brightness: f32,
    /// Mean half width at half maximum over the four axis directions.
    pub radius: f32,
    /// Red of the peak pixel (its grey level on a monochrome image).
    pub r: f32,
    /// Green of the peak pixel (its grey level on a monochrome image).
    pub g: f32,
    /// Blue of the peak pixel (its grey level on a monochrome image).
    pub b: f32,
}

/// TStar `StarDetector::gaussianBlur`: a kernel of `2 ceil(3 sigma) + 1` taps, normalised by
/// the sum of its own taps, applied to one channel of interleaved data, horizontally first and
/// vertically then, with the taps clamped at the border and the sums in single precision.
fn gaussian_blur(src: &[f32], w: usize, h: usize, channels: usize, channel: usize, sigma: f32) -> Vec<f32> {
    let kr = (sigma * 3.0_f32).ceil().max(1.0) as usize;
    let ksize = 2 * kr + 1;
    let mut kern = vec![0.0_f32; ksize];
    let mut sum = 0.0_f32;
    for (k, tap) in kern.iter_mut().enumerate() {
        let x = k as f32 - kr as f32;
        *tap = (-x * x / (2.0_f32 * sigma * sigma)).exp();
        sum += *tap;
    }
    for tap in &mut kern {
        *tap /= sum;
    }
    let mut tmp = vec![0.0_f32; w * h];
    crate::parx::chunks_mut_enum(&mut (tmp)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut val = 0.0_f32;
            for (k, tap) in kern.iter().enumerate() {
                let nx = (x + k).saturating_sub(kr).min(w - 1);
                val += src[(y * w + nx) * channels + channel] * *tap;
            }
            row_out[x] = val;
        }
    });
    let mut dst = vec![0.0_f32; w * h];
    crate::parx::chunks_mut_enum(&mut (dst)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut val = 0.0_f32;
            for (k, tap) in kern.iter().enumerate() {
                let ny = (y + k).saturating_sub(kr).min(h - 1);
                val += tmp[ny * w + x] * *tap;
            }
            row_out[x] = val;
        }
    });
    dst
}

/// TStar `computeStatsHighPrecision`: the median of the samples of one channel that lie in
/// [0, 1], found by selection, and the median absolute deviation about it scaled by 1.4826.
/// Images of more than four million pixels are sampled every `step`, both across and down.
fn robust_stats(data: &[f32], w: usize, h: usize, channels: usize, channel: usize) -> (f32, f32) {
    const MAD_NORM: f32 = 1.4826_f32;
    let total = (w * h) as f64;
    let mut step = 1_usize;
    if total > 4_000_000.0 {
        step = (total / 4_000_000.0).sqrt().max(1.0) as usize;
    }
    let mut samples: Vec<f32> = Vec::with_capacity(w * h / (step * step) + 1000);
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let v = data[(y * w + x) * channels + channel];
            if (0.0..=1.0).contains(&v) {
                samples.push(v);
            }
        }
    }
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mid = samples.len() / 2;
    let (_, median, _) = samples.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    let median = *median;
    for s in &mut samples {
        *s = (*s - median).abs();
    }
    let (_, mad, _) = samples.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    (median, *mad * MAD_NORM)
}

/// Radius of the local maximum search, and of the skip that follows a detection.
const R: usize = 3;

/// What the search needs of the image: the samples, the blurred copy it looks for maxima in,
/// the layer under test and the two numbers the threshold is made of.
struct Search<'a> {
    data: &'a [f32],
    blurred: &'a [f32],
    w: usize,
    h: usize,
    channels: usize,
    target: usize,
    bg: f32,
    threshold: f32,
}

/// One pixel of the blurred image that is above the threshold and is the strict maximum of its
/// neighbourhood, described the way TStar does: the sub-pixel centre from the moments of the
/// squares of the samples around it, the radius from the four half-maximum scans, the peak
/// above the background and the colour of the peak pixel. The second value is how many columns
/// the scan skips before it looks for the next one.
fn star_at(s: &Search<'_>, x0: usize, y: usize) -> Option<(HqStar, usize)> {
    let (w, h, channels, target) = (s.w, s.h, s.channels, s.target);
    let pixel = s.blurred[y * w + x0];
    if pixel <= s.threshold {
        return None;
    }
    // A strict local maximum: an equal neighbour that comes earlier in the scan wins, so a
    // plateau yields one star, at its first pixel.
    for dy in -(R as i32)..=(R as i32) {
        for dx in -(R as i32)..=(R as i32) {
            if dx == 0 && dy == 0 {
                continue;
            }
            let neighbour = s.blurred[(y as i32 + dy) as usize * w + (x0 as i32 + dx) as usize];
            if neighbour > pixel || (neighbour == pixel && (dx < 0 || (dx == 0 && dy < 0))) {
                return None;
            }
        }
    }
    // The lowest of the eight neighbours tells whether the peak is flat, that is, saturated:
    // the centre of a plateau is found by walking right and down along it.
    let mut min_high_8 = 1.0_f32;
    for dy in -1..=1_i32 {
        for dx in -1..=1_i32 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nv = s.blurred[(y as i32 + dy) as usize * w + (x0 as i32 + dx) as usize];
            if nv < min_high_8 {
                min_high_8 = nv;
            }
        }
    }
    let (peak_x, peak_y) = (x0, y);
    let saturated = pixel >= 0.94_f32 && (pixel - min_high_8) <= 0.04_f32;
    let (mut cx, mut cy, mut skip) = (peak_x, peak_y, R);
    if saturated {
        let floor = pixel - 0.04_f32;
        let (mut right, mut down) = (0_usize, 0_usize);
        while cx + right + 1 < w && s.blurred[cy * w + (cx + right + 1)] >= floor {
            right += 1;
        }
        while cy + down + 1 < h && s.blurred[(cy + down + 1) * w + cx] >= floor {
            down += 1;
        }
        cx = (peak_x + right / 2).min(w - 1);
        cy = (peak_y + down / 2).min(h - 1);
        if right > R {
            skip += right - R;
        }
    }
    // Sub-pixel centre: the centre of gravity of the squares of the values around it.
    let (refine_r, mut sum_w, mut sum_x, mut sum_y, mut peak_val) = (3_i32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    for py in 0.max(cy as i32 - refine_r)..=((h - 1) as i32).min(cy as i32 + refine_r) {
        for px in 0.max(cx as i32 - refine_r)..=((w - 1) as i32).min(cx as i32 + refine_r) {
            let val = s.data[(py as usize * w + px as usize) * channels + target];
            let weight = val * val;
            sum_x += px as f32 * weight;
            sum_y += py as f32 * weight;
            sum_w += weight;
            if val > peak_val {
                peak_val = val;
            }
        }
    }
    let final_x = if sum_w > 0.0 { sum_x / sum_w } else { cx as f32 };
    let final_y = if sum_w > 0.0 { sum_y / sum_w } else { cy as f32 };
    // Half maximum: how far the profile walks out before it drops below half of the peak above
    // the background, interpolated linearly between the last two samples.
    let half_max = s.bg + (peak_val - s.bg) * 0.5_f32;
    let scan = |dx: i32, dy: i32| -> f32 {
        for step in 1..=40_i32 {
            let sx = (final_x.round() as i32 + dx * step).clamp(0, w as i32 - 1) as usize;
            let sy = (final_y.round() as i32 + dy * step).clamp(0, h as i32 - 1) as usize;
            let val = s.data[(sy * w + sx) * channels + target];
            if val < half_max {
                // The previous sample: upstream reaches it with the same index arithmetic,
                // which leaves the plane when the scan walks into a border.
                let px = sx as i32 - dx;
                let py = sy as i32 - dy;
                let prev = if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                    val
                } else {
                    s.data[(py as usize * w + px as usize) * channels + target]
                };
                let denom = prev - val;
                return (step - 1) as f32 + if denom > 1e-6_f32 { (prev - half_max) / denom } else { 0.5_f32 };
            }
        }
        40.0_f32
    };
    let radius = ((scan(1, 0) + scan(-1, 0) + scan(0, 1) + scan(0, -1)) * 0.25_f32).max(0.5_f32);
    let brightness = ((peak_val - s.bg) / (1.0_f32 - s.bg + 1e-6_f32)).clamp(0.0, 1.0);
    let (sr, sg, sb) = if channels >= 3 {
        let i = (cy * w + cx) * channels;
        (s.data[i], s.data[i + 1], s.data[i + 2])
    } else {
        let v = s.data[cy * w + cx];
        (v, v, v)
    };
    Some((HqStar { x: final_x, y: final_y, brightness, radius, r: sr, g: sg, b: sb }, skip))
}

/// `ImageBuffer::generateHQStarMask`: a soft disc per star (opaque inside 2.5 radii of the core,
/// linear falloff to twice the core), the union of the discs (maximum), then a Gaussian whose
/// sigma is twice the mean scale of the two axes. Rendered at `tw` x `th` from stars measured on
/// a `w` x `h` frame.
pub fn star_mask_hq(stars: &[HqStar], w: usize, h: usize, tw: usize, th: usize) -> Vec<f32> {
    let mut mask = vec![0.0_f32; tw * th];
    if stars.is_empty() || w == 0 || h == 0 {
        return mask;
    }
    let scale_x = tw as f32 / w as f32;
    let scale_y = th as f32 / h as f32;
    let mean_scale = (scale_x + scale_y) / 2.0;
    for s in stars {
        let sx = s.x * scale_x;
        let sy = s.y * scale_y;
        let core = s.radius * mean_scale * 2.5;
        let x0 = (sx - core * 2.5).max(0.0) as usize;
        let x1 = ((sx + core * 2.5) as usize).min(tw.saturating_sub(1));
        let y0 = (sy - core * 2.5).max(0.0) as usize;
        let y1 = ((sy + core * 2.5) as usize).min(th.saturating_sub(1));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dist = ((x as f32 - sx).powi(2) + (y as f32 - sy).powi(2)).sqrt();
                let val = if dist < core {
                    1.0
                } else if dist < core * 2.0 {
                    1.0 - (dist - core) / core
                } else {
                    0.0
                };
                let idx = y * tw + x;
                mask[idx] = mask[idx].max(val);
            }
        }
    }
    let mut blurred = vec![0.0_f32; mask.len()];
    astrot_cv::smooth::gaussian_blur_32f(&mask, &mut blurred, tw, th, (2.0 * mean_scale) as f64);
    blurred
}

/// TStar `ImageBuffer::detectStarsHQ` on interleaved data. `channel` selects the layer the
/// detection works on, `channel < 0` taking the green one of a colour image (the only one of
/// a monochrome image), as the process does.
pub fn detect_stars_hq(data: &[f32], w: usize, h: usize, channels: usize, channel: i32) -> Vec<HqStar> {
    if w < 2 * R + 1 || h < 2 * R + 1 {
        return Vec::new();
    }
    let target = if channel < 0 { if channels >= 3 { 1 } else { 0 } } else { (channel as usize).min(channels - 1) };
    let blurred = gaussian_blur(data, w, h, channels, target, 1.5_f32);
    let (bg, bgnoise) = robust_stats(data, w, h, channels, target);
    let threshold = (bg + 5.0_f32 * bgnoise).max(bg + 0.01_f32).min(0.98_f32);
    let search = Search { data, blurred: &blurred, w, h, channels, target, bg, threshold };

    let mut stars: Vec<HqStar> = if w * h < crate::parx::MIN_LEN {
        let mut s = Vec::new();
        for y in R..h - R {
            let mut x = R;
            while x < w - R {
                if let Some((star, skip)) = star_at(&search, x, y) {
                    s.push(star);
                    x += skip;
                }
                x += 1;
            }
        }
        s
    } else {
        use rayon::prelude::*;
        (R..h - R)
            .into_par_iter()
            .map(|y| {
                let mut row_stars = Vec::new();
                let mut x = R;
                while x < w - R {
                    if let Some((star, skip)) = star_at(&search, x, y) {
                        row_stars.push(star);
                        x += skip;
                    }
                    x += 1;
                }
                row_stars
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flatten()
            .collect()
    };

    // Brightest first, then the stars that fall inside one another are dropped: the first of
    // a group is the one that stays.
    crate::parx::sort_stable(&mut stars[..], |a, b| b.brightness.total_cmp(&a.brightness));
    let mut merged: Vec<HqStar> = Vec::with_capacity(stars.len());
    for s in stars {
        let duplicate = merged.iter().any(|e| {
            let (dx, dy) = (s.x - e.x, s.y - e.y);
            let merge_r = (e.radius + s.radius) * 0.9_f32;
            dx * dx + dy * dy < merge_r * merge_r
        });
        if !duplicate {
            merged.push(s);
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One Gaussian star on a flat background: the detector finds it, near its own centre.
    #[test]
    fn finds_a_gaussian_star() {
        let (w, h) = (64_usize, 48_usize);
        let mut data = vec![0.05_f32; w * h];
        let (cx, cy) = (30.0_f32, 20.0_f32);
        for y in 0..h {
            for x in 0..w {
                let d = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
                data[y * w + x] += 0.8 * (-d / 8.0).exp();
            }
        }
        let stars = detect_stars_hq(&data, w, h, 1, -1);
        assert_eq!(stars.len(), 1);
        assert!((stars[0].x - cx).abs() < 0.5, "x = {}", stars[0].x);
        assert!((stars[0].y - cy).abs() < 0.5, "y = {}", stars[0].y);
        assert!(stars[0].radius > 1.0 && stars[0].radius < 4.0, "radius = {}", stars[0].radius);
        assert!(stars[0].brightness > 0.5, "brightness = {}", stars[0].brightness);
    }

    /// The mask keeps one inside the core of the star, fades to zero outside twice the core and
    /// stays within the unit range after the Gaussian.
    #[test]
    fn the_star_mask_fades_away_from_the_core() {
        let (w, h) = (64usize, 64usize);
        let center = HqStar { x: 32.0, y: 32.0, brightness: 1.0, radius: 2.0, r: 1.0, g: 1.0, b: 1.0 };
        let mask = star_mask_hq(&[center], w, h, w, h);
        let at = |x: usize, y: usize| mask[y * w + x];
        assert!(at(32, 32) > 0.9, "the core stays opaque: {}", at(32, 32));
        assert!(at(0, 0) < 1e-3, "the far field is empty: {}", at(0, 0));
        assert!(mask.iter().all(|v| (0.0..=1.0).contains(v)), "the mask is a unit range");
        // An empty star list gives an empty mask of the requested size.
        assert!(star_mask_hq(&[], w, h, 8, 8).iter().all(|v| *v == 0.0));
    }

    /// A flat image holds no local maximum, so nothing is detected.
    #[test]
    fn a_flat_image_holds_no_star() {
        let data = vec![0.3_f32; 32 * 32];
        assert!(detect_stars_hq(&data, 32, 32, 1, -1).is_empty());
    }

    /// An image smaller than the search window is left alone.
    #[test]
    fn a_tiny_image_is_left_alone() {
        let data = vec![1.0_f32; 4 * 4];
        assert!(detect_stars_hq(&data, 4, 4, 1, -1).is_empty());
    }
}
