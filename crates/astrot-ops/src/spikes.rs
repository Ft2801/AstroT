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

use astrot_core::{Image, Result};
use serde::{Deserialize, Serialize};

/// Rec. 709 luminance coefficients, as the engine.
const LUMA_R: f32 = 0.2126;
const LUMA_G: f32 = 0.7152;
const LUMA_B: f32 = 0.0722;

/// One detected star (the engine `AstroSpike::Star`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpikeStar {
    pub x: f32,
    pub y: f32,
    pub brightness: f32,
    pub radius: f32,
    pub color: [u8; 3],
}

/// Complete rendering configuration (the engine `AstroSpike::Config`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpikeConfig {
    pub threshold: f32,
    pub star_amount: f32,
    pub min_star_size: f32,
    pub max_star_size: f32,
    pub quantity: f32,
    pub length: f32,
    pub global_scale: f32,
    pub angle: f32,
    pub intensity: f32,
    pub spike_width: f32,
    pub color_saturation: f32,
    pub hue_shift: f32,
    pub secondary_intensity: f32,
    pub secondary_length: f32,
    pub secondary_offset: f32,
    pub soft_flare_intensity: f32,
    pub soft_flare_size: f32,
    pub enable_halo: bool,
    pub halo_intensity: f32,
    pub halo_scale: f32,
    pub halo_width: f32,
    pub halo_blur: f32,
    pub halo_saturation: f32,
    pub enable_rainbow: bool,
    pub rainbow_spikes: bool,
    pub rainbow_intensity: f32,
    pub rainbow_frequency: f32,
    pub rainbow_length: f32,
}

impl Default for SpikeConfig {
    fn default() -> Self {
        Self {
            threshold: 80.0,
            star_amount: 100.0,
            min_star_size: 0.0,
            max_star_size: 100.0,
            quantity: 4.0,
            length: 300.0,
            global_scale: 1.0,
            angle: 45.0,
            intensity: 1.0,
            spike_width: 1.0,
            color_saturation: 1.0,
            hue_shift: 0.0,
            secondary_intensity: 0.3,
            secondary_length: 120.0,
            secondary_offset: 45.0,
            soft_flare_intensity: 0.2,
            soft_flare_size: 15.0,
            enable_halo: false,
            halo_intensity: 0.5,
            halo_scale: 5.0,
            halo_width: 1.0,
            halo_blur: 0.5,
            halo_saturation: 1.0,
            enable_rainbow: false,
            rainbow_spikes: true,
            rainbow_intensity: 0.8,
            rainbow_frequency: 1.0,
            rainbow_length: 0.8,
        }
    }
}

/// Eight-bit RGB of the image, as the engine builds it from `getDisplayImage(Display_Linear)`.
fn to_rgb8(img: &Image) -> (Vec<u8>, usize, usize) {
    let (w, h) = (img.width(), img.height());
    let ch = img.channels();
    let mut out = vec![0u8; w * h * 3];
    // the engine reads the linear display LUT, which maps v to round(v * 255).
    let q = |v: f32| -> u8 { (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8 };
    let plane = w * h;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (r, g, b) = if ch >= 3 {
                (img.data()[i], img.data()[plane + i], img.data()[2 * plane + i])
            } else {
                (img.data()[i], img.data()[i], img.data()[i])
            };
            let o = (y * w + x) * 3;
            out[o] = q(r);
            out[o + 1] = q(g);
            out[o + 2] = q(b);
        }
    }
    (out, w, h)
}

/// Rec. 709 grey of the eight-bit image, as the engine computes `grayRow[x]`.
fn to_gray8(rgb: &[u8]) -> Vec<u8> {
    rgb.chunks_exact(3).map(|p| (LUMA_R * p[0] as f32 + LUMA_G * p[1] as f32 + LUMA_B * p[2] as f32) as u8).collect()
}

/// Separable Gaussian blur with `cv::BORDER_REFLECT_101`, matching
/// `cv::GaussianBlur(gray, blurred, Size(0, 0), 1.5)` closely enough for detection.
fn gaussian_blur_8u(src: &[u8], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    // OpenCV's automatic size: ksize = round(sigma * 3) * 2 + 1 (round half to even).
    let ksize = ((sigma * 3.0).round_ties_even() as usize) * 2 + 1;
    let k = ksize as isize;
    let r = (ksize - 1) as isize / 2;
    let mut kernel = vec![0.0f32; ksize];
    let mut sum = 0.0f32;
    for (i, kv) in kernel.iter_mut().enumerate() {
        let d = i as f32 - r as f32;
        *kv = (-(d * d) / (2.0 * sigma * sigma)).exp();
        sum += *kv;
    }
    for kv in kernel.iter_mut() {
        *kv /= sum;
    }
    let reflect = |v: isize, n: isize| -> isize {
        if n == 1 {
            return 0;
        }
        let mut v = v;
        while v < 0 || v >= n {
            v = if v < 0 { -v } else { 2 * (n - 1) - v };
        }
        v
    };
    let mut tmp = vec![0.0f32; w * h];
    for y in 0..h as isize {
        for x in 0..w {
            let mut acc = 0.0f32;
            for (i, kv) in kernel.iter().enumerate() {
                let sx = reflect(x as isize + i as isize - r, w as isize) as usize;
                acc += src[y as usize * w + sx] as f32 * kv;
            }
            tmp[y as usize * w + x] = acc;
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w as isize {
            let mut acc = 0.0f32;
            for (i, kv) in kernel.iter().enumerate() {
                let sy = reflect(y as isize + i as isize - r, h as isize) as usize;
                acc += tmp[sy * w + x as usize] * kv;
            }
            out[y * w + x as usize] = acc;
        }
    }
    let _ = k;
    out
}

/// Smoothstep as in the engine sources.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Detect stars with the engine algorithm. Returns stars sorted by brightness, largest first.
pub fn detect_stars(img: &Image) -> Vec<SpikeStar> {
    let (rgb, w, h) = to_rgb8(img);
    let gray = to_gray8(&rgb);
    let blurred = gaussian_blur_8u(&gray, w, h, 1.5);
    let bl = |x: usize, y: usize| -> f32 { blurred[y * w + x] };
    let gr = |x: usize, y: usize| -> f32 { gray[y * w + x] as f32 };

    // Background: histogram median of the blurred image.
    let mut hist = [0u32; 256];
    for v in &blurred {
        hist[(v.round().clamp(0.0, 255.0) as usize).min(255)] += 1;
    }
    let total = (w * h) as u32;
    let mut cumulative = 0u32;
    let mut bg_int = 0usize;
    for (v, count) in hist.iter().enumerate() {
        cumulative += count;
        if cumulative * 2 >= total {
            bg_int = v;
            break;
        }
    }
    let bg = bg_int as f64;
    let half = bg_int.min(30);
    let (mut sum_n, mut sum_sq, mut count_n) = (0.0f64, 0.0f64, 0u32);
    for (v, count) in hist.iter().enumerate().take(bg_int + 1).skip(bg_int.saturating_sub(half)) {
        sum_n += v as f64 * f64::from(*count);
        sum_sq += (v * v) as f64 * f64::from(*count);
        count_n += *count;
    }
    let mean_n = if count_n > 0 { sum_n / count_n as f64 } else { bg };
    let var_n = if count_n > 1 { (sum_sq / count_n as f64 - mean_n * mean_n).max(1.0) } else { 1.0 };
    let bg_noise = var_n.sqrt();
    let threshold = (bg + 5.0 * bg_noise).max(bg + 3.0).min(250.0) as f32;

    let local_r: isize = 3;
    let mut found: Vec<SpikeStar> = Vec::new();
    let mut y = local_r as usize;
    while y < h - local_r as usize {
        let mut x = local_r as usize;
        while x < w - local_r as usize {
            let pixel = bl(x, y);
            if pixel <= threshold {
                x += 1;
                continue;
            }
            let mut is_max = true;
            'scan: for dy in -local_r..=local_r {
                for dx in -local_r..=local_r {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = (x as isize + dx) as usize;
                    let ny = (y as isize + dy) as usize;
                    let neighbor = bl(nx, ny);
                    if neighbor > pixel {
                        is_max = false;
                        break 'scan;
                    }
                    if neighbor == pixel && (dx < 0 || (dx == 0 && dy < 0)) {
                        is_max = false;
                        break 'scan;
                    }
                }
            }
            if !is_max {
                x += 1;
                continue;
            }

            let peak_x = x;
            let peak_y = y;
            x += local_r as usize;

            // Saturated plateau: re-centre on its midpoint.
            let mut min_neighbor8 = 255.0f32;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = (peak_x as i32 + dx) as usize;
                    let ny = (peak_y as i32 + dy) as usize;
                    min_neighbor8 = min_neighbor8.min(bl(nx, ny));
                }
            }
            let has_saturated = pixel >= 240.0 && (pixel - min_neighbor8) <= 10.0;
            let mut p_cx = peak_x;
            let mut p_cy = peak_y;
            let mut plateau_ext_r = 0usize;
            let mut plateau_ext_d = 0usize;
            if has_saturated {
                let sat_floor = pixel - 10.0;
                while p_cx + plateau_ext_r + 1 < w && bl(p_cx + plateau_ext_r + 1, p_cy) >= sat_floor {
                    plateau_ext_r += 1;
                }
                while p_cy + plateau_ext_d + 1 < h && bl(p_cx, p_cy + plateau_ext_d + 1) >= sat_floor {
                    plateau_ext_d += 1;
                }
                p_cx = (peak_x + plateau_ext_r / 2).min(w - 1);
                p_cy = (peak_y + plateau_ext_d / 2).min(h - 1);
                if plateau_ext_r > local_r as usize {
                    x += plateau_ext_r - local_r as usize;
                }
            }

            // Squared-intensity centroid over +-3 pixels.
            let refine_r: isize = 3;
            let py0 = (p_cy as isize - refine_r).max(0) as usize;
            let py1 = ((p_cy as isize + refine_r) as usize).min(h - 1);
            let px0 = (p_cx as isize - refine_r).max(0) as usize;
            let px1 = ((p_cx as isize + refine_r) as usize).min(w - 1);
            let (mut rc_x, mut rc_y, mut total_w, mut peak_val) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for py in py0..=py1 {
                for px in px0..=px1 {
                    let val = gr(px, py);
                    let weight = val * val;
                    rc_x += px as f32 * weight;
                    rc_y += py as f32 * weight;
                    total_w += weight;
                    if val > peak_val {
                        peak_val = val;
                    }
                }
            }
            let cx = if total_w > 0.0 { rc_x / total_w } else { p_cx as f32 };
            let cy = if total_w > 0.0 { rc_y / total_w } else { p_cy as f32 };
            let icx = (cx.round() as isize).clamp(0, w as isize - 1) as usize;
            let icy = (cy.round() as isize).clamp(0, h as isize - 1) as usize;

            // Local background from eight compass probes.
            let probe_r = (plateau_ext_r.max(plateau_ext_d) + 8).max(10);
            let pdx: [isize; 8] =
                [probe_r as isize, probe_r as isize, 0, -(probe_r as isize), -(probe_r as isize), -(probe_r as isize), 0, probe_r as isize];
            let pdy: [isize; 8] =
                [0, probe_r as isize, probe_r as isize, probe_r as isize, 0, -(probe_r as isize), -(probe_r as isize), -(probe_r as isize)];
            let mut probes = [0.0f32; 8];
            for p in 0..8 {
                let spx = (icx as isize + pdx[p]).clamp(0, w as isize - 1) as usize;
                let spy = (icy as isize + pdy[p]).clamp(0, h as isize - 1) as usize;
                probes[p] = bl(spx, spy);
            }
            probes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let local_bg = (probes[3] + probes[4]) * 0.5;

            // Half-maximum scan on four axes, with sub-pixel interpolation.
            let half_max = local_bg + (peak_val - local_bg) * 0.5;
            let scan = |dx: isize, dy: isize| -> f32 {
                for step in 1..=40isize {
                    let spx = icx as isize + dx * step;
                    let spy = icy as isize + dy * step;
                    if spx < 0 || spx >= w as isize || spy < 0 || spy >= h as isize {
                        return step as f32;
                    }
                    let val = gr(spx as usize, spy as usize);
                    if val < half_max {
                        let prev = gr((spx - dx) as usize, (spy - dy) as usize);
                        let denom = prev - val;
                        return (step - 1) as f32 + if denom > 0.0 { (prev - half_max) / denom } else { 0.5 };
                    }
                }
                40.0
            };
            let hw_r = scan(1, 0);
            let hw_l = scan(-1, 0);
            let hw_d = scan(0, 1);
            let hw_u = scan(0, -1);
            let radius = ((hw_r + hw_l + hw_d + hw_u) * 0.25).max(0.5);

            // Core colour, weighted by squared luminance.
            let color_r = (radius.ceil() as usize).max(1);
            let cy0 = icy.saturating_sub(color_r);
            let cy1 = (icy + color_r).min(h - 1);
            let cx0 = icx.saturating_sub(color_r);
            let cx1 = (icx + color_r).min(w - 1);
            let (mut sr, mut sg, mut sb, mut sw) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for py in cy0..=cy1 {
                for px in cx0..=cx1 {
                    let lum = gr(px, py);
                    if lum < peak_val * 0.5 {
                        continue;
                    }
                    let weight = lum * lum;
                    let o = (py * w + px) * 3;
                    sr += rgb[o] as f32 * weight;
                    sg += rgb[o + 1] as f32 * weight;
                    sb += rgb[o + 2] as f32 * weight;
                    sw += weight;
                }
            }
            let avg_r = if sw > 0.0 { sr / sw } else { 255.0 };
            let avg_g = if sw > 0.0 { sg / sw } else { 255.0 };
            let avg_b = if sw > 0.0 { sb / sw } else { 255.0 };

            let local_range = 255.0 - local_bg;
            let brightness = if local_range > 0.0 { ((peak_val - local_bg) / local_range).clamp(0.0, 1.0) } else { 1.0 };

            found.push(SpikeStar {
                x: cx,
                y: cy,
                brightness,
                radius,
                color: [avg_r.min(255.0) as u8, avg_g.min(255.0) as u8, avg_b.min(255.0) as u8],
            });
        }
        y += 1;
    }

    // Brightest first, then collapse detections closer than 0.9 of the radius sum.
    found.sort_by(|a, b| b.brightness.partial_cmp(&a.brightness).unwrap_or(std::cmp::Ordering::Equal));
    let mut merged: Vec<SpikeStar> = Vec::with_capacity(found.len());
    for s in found {
        let duplicate = merged.iter().any(|e| {
            let dx = s.x - e.x;
            let dy = s.y - e.y;
            let merge_r = (e.radius + s.radius) * 0.9;
            dx * dx + dy * dy < merge_r * merge_r
        });
        if !duplicate {
            merged.push(s);
        }
    }
    merged
}

/// the engine `filterStarsByThreshold`: the slider maps [1..100] to a brightness cutoff [0..0.92].
pub fn filter_stars(stars: &[SpikeStar], threshold: f32) -> Vec<SpikeStar> {
    let cutoff = ((threshold - 1.0) / 99.0 * 0.92).max(0.0);
    stars.iter().copied().filter(|s| s.brightness >= cutoff).collect()
}

// ---------------------------------------------------------------------------
// Colour model
// ---------------------------------------------------------------------------

/// Hue, saturation and lightness of an eight-bit colour, as Qt's `hueF`, `saturationF`,
/// `lightnessF`. Achromatic colours report hue 0 (the engine maps Qt's -1 to 0).
fn rgb_to_hsl(c: [u8; 3]) -> (f32, f32, f32) {
    let r = c[0] as f32 / 255.0;
    let g = c[1] as f32 / 255.0;
    let b = c[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

/// `QColor::fromHslF` for an opaque colour (alpha is applied separately).
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s <= 0.0 {
        return [l, l, l];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |t: f32| -> f32 {
        let mut t = t;
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)]
}

/// the engine `getStarColor`: hue rotation, 16x saturation boost, lightness floor and bounds.
fn star_color(star: &SpikeStar, hue_shift: f32, sat: f32, alpha: f32) -> ([f32; 3], f32) {
    let (h, s, l) = rgb_to_hsl(star.color);
    let new_h = ((h * 360.0 + hue_shift) % 360.0 + 360.0) % 360.0 / 360.0;
    let boosted = (s * 16.0).min(1.0);
    let (final_s, final_l) = if sat <= 1.0 {
        (boosted * sat, l.max(0.65))
    } else {
        let hyper = sat - 1.0;
        let base_l = l.max(0.65);
        (boosted + (1.0 - boosted) * hyper, base_l + (0.5 - base_l) * hyper)
    };
    (hsl_to_rgb(new_h, final_s.clamp(0.0, 1.0), final_l.clamp(0.4, 0.95)), alpha)
}

// ---------------------------------------------------------------------------
// Layer rasterisation
// ---------------------------------------------------------------------------

/// Straight-alpha RGBA layer in [0, 1].
struct Layer {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Layer {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![[0.0; 4]; w * h] }
    }

    /// Source-over one pixel with straight alpha.
    fn over(&mut self, x: usize, y: usize, rgb: [f32; 3], a: f32) {
        if a <= 0.0 || x >= self.w || y >= self.h {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.px[y * self.w + x];
        let out_a = a + p[3] * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        for c in 0..3 {
            p[c] = (rgb[c] * a + p[c] * p[3] * (1.0 - a)) / out_a;
        }
        p[3] = out_a;
    }

    /// Radial gradient disk with the engine's stops (alpha at relative radius).
    fn radial(&mut self, cx: f32, cy: f32, radius: f32, rgb: [f32; 3], stops: &[(f32, f32)], opacity: f32) {
        if radius <= 0.0 {
            return;
        }
        let x0 = ((cx - radius).floor().max(0.0)) as usize;
        let x1 = ((cx + radius).ceil() as isize).clamp(0, self.w as isize) as usize;
        let y0 = ((cy - radius).floor().max(0.0)) as usize;
        let y1 = ((cy + radius).ceil() as isize).clamp(0, self.h as isize) as usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt() / radius;
                if d > 1.0 {
                    continue;
                }
                let mut alpha = stops[stops.len() - 1].1;
                for pair in stops.windows(2) {
                    if d >= pair[0].0 && d <= pair[1].0 {
                        let t = (d - pair[0].0) / (pair[1].0 - pair[0].0).max(1e-6);
                        alpha = pair[0].1 + (pair[1].1 - pair[0].1) * t;
                        break;
                    }
                }
                // One pixel of coverage at the rim, so the disk does not alias.
                let edge = smoothstep(radius, radius - 1.0, radius * d);
                self.over(x, y, rgb, alpha * opacity * edge);
            }
        }
    }

    /// Thick line from `start` to `end` with a linear alpha falloff and optional hue sweep.
    #[allow(clippy::too_many_arguments)]
    fn ray(
        &mut self,
        start: (f32, f32),
        end: (f32, f32),
        half_width: f32,
        rgb: [f32; 3],
        alpha0: f32,
        stop_at: f32,
        rainbow: Option<(f32, f32)>,
    ) {
        let (x0, y0) = start;
        let (x1, y1) = end;
        let (vx, vy) = (x1 - x0, y1 - y0);
        let len2 = vx * vx + vy * vy;
        if len2 <= 1e-9 {
            return;
        }
        let pad = half_width + 1.0;
        let bx0 = ((x0.min(x1) - pad).floor().max(0.0)) as usize;
        let bx1 = ((x0.max(x1) + pad).ceil() as isize).clamp(0, self.w as isize) as usize;
        let by0 = ((y0.min(y1) - pad).floor().max(0.0)) as usize;
        let by1 = ((y0.max(y1) + pad).ceil() as isize).clamp(0, self.h as isize) as usize;
        for y in by0..by1 {
            for x in bx0..bx1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0);
                let cx = x0 + vx * t;
                let cy = y0 + vy * t;
                let d = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt();
                let cover = smoothstep(half_width + 0.5, (half_width - 0.5).max(0.0), d);
                if cover <= 0.0 {
                    continue;
                }
                let fade = (1.0 - t / stop_at.max(1e-6)).max(0.0);
                if let Some((intensity, frequency)) = rainbow {
                    let hue = (t * stop_at * 360.0 * frequency) % 360.0;
                    let c = hsl_to_rgb(hue / 360.0, 0.8, 0.6);
                    let a = intensity.min(1.0) * (1.0 - t * stop_at);
                    self.over(x, y, c, a * cover);
                } else {
                    self.over(x, y, rgb, alpha0 * fade * cover);
                }
            }
        }
    }

    /// Ring with a linear radial alpha profile, `drawOuter` being the outer edge.
    #[allow(clippy::too_many_arguments)]
    fn ring(&mut self, cx: f32, cy: f32, inner: f32, mid: f32, _outer: f32, draw_outer: f32, rgb: [f32; 3], alpha: f32) {
        if draw_outer <= 0.0 {
            return;
        }
        let x0 = ((cx - draw_outer).floor().max(0.0)) as usize;
        let x1 = ((cx + draw_outer).ceil() as isize).clamp(0, self.w as isize) as usize;
        let y0 = ((cy - draw_outer).floor().max(0.0)) as usize;
        let y1 = ((cy + draw_outer).ceil() as isize).clamp(0, self.h as isize) as usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let a = if d <= inner || d >= draw_outer {
                    0.0
                } else if d < mid {
                    alpha * (d - inner) / (mid - inner).max(1e-6)
                } else {
                    alpha * (draw_outer - d) / (draw_outer - mid).max(1e-6)
                };
                if a > 0.0 {
                    self.over(x, y, rgb, a);
                }
            }
        }
    }

    /// `cv::GaussianBlur(..., Size(3, 3), 1.0, 1.0)` on the four channels.
    fn blur3(&mut self) {
        let (w, h) = (self.w, self.h);
        let k = [0.27406862f32, 0.45186276, 0.27406862];
        let mut tmp = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f32; 4];
                for (i, kv) in k.iter().enumerate() {
                    let sx = (x as isize + i as isize - 1).clamp(0, w as isize - 1) as usize;
                    let source = &self.px[y * w + sx];
                    for (a, s) in acc.iter_mut().zip(source) {
                        *a += s * kv;
                    }
                }
                tmp[y * w + x] = acc;
            }
        }
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f32; 4];
                for (i, kv) in k.iter().enumerate() {
                    let sy = (y as isize + i as isize - 1).clamp(0, h as isize - 1) as usize;
                    let source = &tmp[sy * w + x];
                    for (a, s) in acc.iter_mut().zip(source) {
                        *a += s * kv;
                    }
                }
                self.px[y * w + x] = acc;
            }
        }
        let _ = k;
    }

    /// Screen composite of the layer over eight-bit RGB, as Qt's `CompositionMode_Screen`.
    fn screen_over(&self, rgb: &mut [u8]) {
        for (i, p) in self.px.iter().enumerate() {
            let a = p[3].clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            for c in 0..3 {
                let dst = rgb[i * 3 + c] as f32 / 255.0;
                let src = p[c].clamp(0.0, 1.0);
                let screen = 1.0 - (1.0 - dst) * (1.0 - src);
                let out = dst * (1.0 - a) + screen * a;
                rgb[i * 3 + c] = (out.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
}

/// Render the spikes of `stars` into `img`, as the engine `applyToDocument` does. Returns the
/// number of stars actually drawn (those inside the star amount and size filters).
pub fn render_spikes(img: &mut Image, stars: &[SpikeStar], cfg: &SpikeConfig) -> usize {
    let (mut rgb, w, h) = to_rgb8(img);
    let mut layer = Layer::new(w, h);

    let limit = (stars.len() as f32 * cfg.star_amount / 100.0) as usize;
    let deg_to_rad = std::f32::consts::PI / 180.0;
    let angle_rad = cfg.angle * deg_to_rad;
    let sec_angle_rad = (cfg.angle + cfg.secondary_offset) * deg_to_rad;
    let mut drawn = 0usize;

    for (index, star) in stars.iter().enumerate() {
        if index >= limit {
            break;
        }
        if star.radius < cfg.min_star_size || star.radius > cfg.max_star_size {
            continue;
        }
        drawn += 1;
        let (sx, sy) = (star.x, star.y);

        // Artificial core.
        let core_r = star.radius * cfg.global_scale;
        if core_r >= 1.0 {
            let (c, a) = star_color(star, cfg.hue_shift, cfg.color_saturation, cfg.intensity);
            layer.radial(sx, sy, core_r, c, &[(0.0, a), (1.0, 0.0)], 1.0);
        }

        // Soft flare: the four-stop white sprite, drawn with `opacity`.
        if cfg.soft_flare_intensity > 0.0 {
            let glow_r = (star.radius * cfg.soft_flare_size * 0.4 + star.radius * 2.0) * 1.0;
            if glow_r > 2.0 {
                let opacity = (cfg.soft_flare_intensity * 0.8 * star.brightness).min(1.0);
                layer.radial(
                    sx,
                    sy,
                    glow_r,
                    [1.0, 1.0, 1.0],
                    &[(0.0, 1.0), (0.2, 100.0 / 255.0), (0.6, 15.0 / 255.0), (1.0, 0.0)],
                    opacity,
                );
            }
        }

        let radius_factor = star.radius.powf(1.2);
        let base_len = radius_factor * (cfg.length / 40.0) * cfg.global_scale;
        let thick = (star.radius * cfg.spike_width * 0.15 * cfg.global_scale).max(0.5);
        if base_len < 2.0 {
            continue;
        }

        let (color, color_a) = star_color(star, cfg.hue_shift, cfg.color_saturation, cfg.intensity);
        let (sec_color, sec_a) = star_color(star, cfg.hue_shift, cfg.color_saturation, cfg.secondary_intensity);

        // Primary rays.
        if cfg.intensity > 0.0 {
            let rainbow_str = if cfg.enable_rainbow && cfg.rainbow_spikes { cfg.rainbow_intensity } else { 0.0 };
            let spikes = (cfg.quantity as i32).max(2);
            for i in 0..spikes {
                let theta = angle_rad + (i as f32 * std::f32::consts::PI * 2.0 / spikes as f32);
                let (dx, dy) = (theta.cos(), theta.sin());
                let start = (sx + dx * 1.5, sy + dy * 1.5);
                let end = (sx + dx * base_len, sy + dy * base_len);
                let base_alpha = if rainbow_str > 0.0 { color_a * 0.4 } else { color_a };
                layer.ray(start, end, thick * 0.5, color, base_alpha, 1.0, None);
                if rainbow_str > 0.0 {
                    let strength = (cfg.intensity * rainbow_str * 2.0).min(1.0);
                    layer.ray(start, end, thick * 0.5, color, 0.0, cfg.rainbow_length, Some((strength, cfg.rainbow_frequency)));
                }
            }
        }

        // Secondary rays.
        if cfg.secondary_intensity > 0.0 {
            let sec_len = base_len * (cfg.secondary_length / cfg.length.max(1e-6));
            let spikes = (cfg.quantity as i32).max(2);
            for i in 0..spikes {
                let theta = sec_angle_rad + (i as f32 * std::f32::consts::PI * 2.0 / spikes as f32);
                let (dx, dy) = (theta.cos(), theta.sin());
                let start = (sx + dx * 2.0, sy + dy * 2.0);
                let end = (sx + dx * sec_len, sy + dy * sec_len);
                layer.ray(start, end, thick * 0.3, sec_color, sec_a, 1.0, None);
            }
        }

        // Halo ring.
        if cfg.enable_halo && cfg.halo_intensity > 0.0 {
            let class_score = star.radius * star.brightness;
            let intensity_weight = (class_score / 10.0).min(1.0).powi(2);
            if intensity_weight > 0.01 {
                let halo_int = cfg.halo_intensity * intensity_weight;
                let (halo_color, halo_a) = star_color(star, cfg.hue_shift, cfg.halo_saturation, halo_int);
                let r_halo = star.radius * cfg.halo_scale;
                if r_halo > 0.5 {
                    let blur_expand = cfg.halo_blur * 20.0;
                    let rel_width = r_halo * (cfg.halo_width * 0.15);
                    let inner = (r_halo - rel_width * 0.5).max(0.0);
                    let outer = r_halo + rel_width * 0.5;
                    let draw_outer = outer + blur_expand;
                    let mid = (inner + outer) * 0.5;
                    layer.ring(sx, sy, inner, mid, outer, draw_outer, halo_color, halo_a);
                }
            }
        }
    }

    layer.blur3();
    layer.screen_over(&mut rgb);

    // Write the eight-bit result back as float, as the engine does.
    let ch = img.channels();
    let plane = w * h;
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 3;
            let r = rgb[o] as f32 / 255.0;
            let g = rgb[o + 1] as f32 / 255.0;
            let b = rgb[o + 2] as f32 / 255.0;
            let i = y * w + x;
            if ch >= 3 {
                img.data_mut()[i] = r;
                img.data_mut()[plane + i] = g;
                img.data_mut()[2 * plane + i] = b;
            } else if ch == 1 {
                img.data_mut()[i] = LUMA_R * r + LUMA_G * g + LUMA_B * b;
            }
        }
    }
    drawn
}

/// Detect, filter and render in one call, the way the dialog applies its result.
///
/// `add` holds the stars placed by hand on the canvas (`x`, `y` in image pixels and the radius
/// of the "Size" slider of the reference dialog); `erase` holds the points the eraser brushed, which drop every
/// detected star inside `erase_radius` pixels. A star placed by hand takes the colour and the
/// brightness of the pixel under the click, so its sprite follows the star it replaces.
pub fn apply_with_edits(
    img: &mut Image,
    cfg: &SpikeConfig,
    add: &[(f32, f32, f32)],
    erase: &[(f32, f32)],
    erase_radius: f32,
) -> Result<usize> {
    let mut stars = filter_stars(&detect_stars(img), cfg.threshold);
    if !erase.is_empty() {
        let r = erase_radius.max(0.0);
        stars.retain(|s| !erase.iter().any(|&(x, y)| ((s.x - x).powi(2) + (s.y - y).powi(2)).sqrt() <= r));
    }
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    for &(x, y, radius) in add {
        // The eraser brushes the whole list: a star placed on a stroke is removed as well.
        if erase.iter().any(|&(ex, ey)| ((x - ex).powi(2) + (y - ey).powi(2)).sqrt() <= erase_radius.max(0.0)) {
            continue;
        }
        let (px, py) = (x.round().max(0.0) as usize, y.round().max(0.0) as usize);
        if px >= w || py >= h {
            continue;
        }
        let sample = |c: usize| img.get(px, py, c.min(ch.saturating_sub(1))).unwrap_or(1.0).clamp(0.0, 1.0);
        let (r, g, b) = if ch >= 3 { (sample(0), sample(1), sample(2)) } else { (sample(0), sample(0), sample(0)) };
        let brightness = (r.max(g).max(b)).max(0.3);
        stars.push(SpikeStar {
            x,
            y,
            brightness,
            radius: radius.max(0.5),
            color: [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8],
        });
    }
    if stars.is_empty() {
        return Ok(0);
    }
    Ok(render_spikes(img, &stars, cfg))
}

/// Detect, filter and render in one call, the way the dialog applies its result.
pub fn apply(img: &mut Image, cfg: &SpikeConfig) -> Result<usize> {
    let stars = filter_stars(&detect_stars(img), cfg.threshold);
    if stars.is_empty() {
        return Ok(0);
    }
    Ok(render_spikes(img, &stars, cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn star_field(w: usize, h: usize) -> Image {
        let mut img = Image::new(w, h, 3).unwrap_or_else(|_| Image::filled(1, 1, 3, 0.0).unwrap_or_else(|_| unreachable!()));
        for y in 0..h {
            for x in 0..w {
                let mut v = 0.02;
                for (cx, cy, amp, s) in [(20.0f32, 20.0f32, 1.0f32, 1.6f32), (60.0, 40.0, 0.7, 2.0), (40.0, 8.0, 0.5, 1.2)] {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    v += amp * (-(dx * dx + dy * dy) / (2.0 * s * s)).exp();
                }
                let v = v.clamp(0.0, 1.0);
                let _ = img.set(x, y, 0, v);
                let _ = img.set(x, y, 1, v * 0.9);
                let _ = img.set(x, y, 2, v * 0.8);
            }
        }
        img
    }

    #[test]
    fn detects_the_three_stars() {
        let img = star_field(80, 60);
        let stars = detect_stars(&img);
        assert!(stars.len() >= 3, "found {}", stars.len());
        let near = |cx: f32, cy: f32| stars.iter().any(|s| (s.x - cx).abs() < 1.5 && (s.y - cy).abs() < 1.5);
        assert!(near(20.0, 20.0), "{stars:?}");
        assert!(near(60.0, 40.0), "{stars:?}");
        let brightest = stars[0];
        assert!(brightest.brightness >= stars[1].brightness);
    }

    #[test]
    fn threshold_filter_maps_the_slider() {
        let stars = vec![
            SpikeStar { x: 1.0, y: 1.0, brightness: 0.1, radius: 2.0, color: [255, 255, 255] },
            SpikeStar { x: 5.0, y: 5.0, brightness: 0.95, radius: 2.0, color: [255, 255, 255] },
        ];
        assert_eq!(filter_stars(&stars, 1.0).len(), 2);
        assert_eq!(filter_stars(&stars, 80.0).len(), 1);
        assert_eq!(filter_stars(&stars, 100.0).len(), 1);
    }

    #[test]
    fn rendering_leaves_untouched_pixels_and_is_deterministic() {
        let mut a = star_field(80, 60);
        let cfg = SpikeConfig::default();
        let stars = filter_stars(&detect_stars(&a), cfg.threshold);
        assert!(!stars.is_empty());
        let drawn = render_spikes(&mut a, &stars, &cfg);
        assert_eq!(drawn, stars.len());
        let mut b = star_field(80, 60);
        let stars_b = filter_stars(&detect_stars(&b), cfg.threshold);
        let _ = render_spikes(&mut b, &stars_b, &cfg);
        assert_eq!(a.data(), b.data());
        // A corner far from every star keeps its original brightness.
        let corner = a.get(2, 58, 0).unwrap_or(-1.0);
        assert!((corner - 0.02).abs() < 0.01, "corner {corner}");
        // The spike layer brightens pixels along the 45 degree ray of the brightest star.
        let s = stars[0];
        let px = (s.x + 6.0) as usize;
        let py = (s.y + 6.0) as usize;
        assert!(a.get(px, py, 0).unwrap_or(0.0) > 0.05, "ray pixel {}", a.get(px, py, 0).unwrap_or(-1.0));
    }

    #[test]
    fn quantity_and_intensity_change_the_output() {
        let base = star_field(80, 60);
        let stars = detect_stars(&base);
        assert!(!stars.is_empty());
        let mut four = base.clone();
        let mut cfg4 = SpikeConfig { soft_flare_intensity: 0.0, secondary_intensity: 0.0, ..SpikeConfig::default() };
        cfg4.quantity = 4.0;
        let _ = render_spikes(&mut four, &stars, &cfg4);
        let mut eight = base.clone();
        let mut cfg8 = cfg4.clone();
        cfg8.quantity = 8.0;
        let _ = render_spikes(&mut eight, &stars, &cfg8);
        assert_ne!(four.data(), eight.data());
        // With every effect off the layer is empty, and the engine's write-back only quantises
        // the eight-bit display image: no pixel may change beyond that quantisation.
        let mut none = base.clone();
        let mut cfg0 = cfg4;
        cfg0.intensity = 0.0;
        cfg0.color_saturation = 1.0;
        let _ = render_spikes(&mut none, &stars, &cfg0);
        for (o, b) in none.data().iter().zip(base.data()) {
            let quantised = ((b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8) as f32 / 255.0;
            assert!((o - quantised).abs() < 1e-6, "{o} vs {quantised}");
        }
    }

    /// The canvas of the dialog: a hand-placed star is drawn even where nothing was detected, and
    /// the eraser removes the detected stars inside its radius.
    #[test]
    fn hand_placed_stars_are_drawn_and_the_eraser_removes_the_detected_ones() {
        let cfg = SpikeConfig { threshold: 20.0, ..SpikeConfig::default() };
        let base = star_field(80, 60);
        let detected = filter_stars(&detect_stars(&base), cfg.threshold);
        assert!(detected.len() >= 3, "{}", detected.len());
        // Erasing over the first star leaves the others untouched.
        let mut erased = base.clone();
        let first = detected[0];
        let drawn = apply_with_edits(&mut erased, &cfg, &[], &[(first.x, first.y)], 6.0).expect("the erased render");
        assert_eq!(drawn, detected.len() - 1, "only the erased star is dropped");
        // A star placed in the dark corner draws a sprite where detection found nothing.
        let mut placed = Image::filled(80, 60, 3, 0.02).unwrap_or_else(|_| unreachable!());
        let none = apply_with_edits(&mut placed, &SpikeConfig::default(), &[], &[], 0.0).expect("no star");
        assert_eq!(none, 0);
        let drawn = apply_with_edits(&mut placed, &SpikeConfig::default(), &[(40.0, 30.0, 2.0)], &[], 0.0).expect("the placed star");
        assert_eq!(drawn, 1);
        assert!(placed.get(46, 36, 0).unwrap_or(0.0) > 0.05, "the sprite is drawn along the ray");
        // A click outside the frame is ignored instead of panicking.
        let empty = apply_with_edits(&mut placed, &SpikeConfig::default(), &[(400.0, 400.0, 2.0)], &[], 0.0);
        assert!(empty.is_ok());
    }

    #[test]
    fn mono_images_stay_mono() {
        let mut img = Image::new(64, 64, 1).unwrap_or_else(|_| Image::filled(1, 1, 1, 0.0).unwrap_or_else(|_| unreachable!()));
        for y in 0..64 {
            for x in 0..64 {
                let dx = x as f32 - 32.0;
                let dy = y as f32 - 32.0;
                let _ = img.set(x, y, 0, (-(dx * dx + dy * dy) / 8.0).exp());
            }
        }
        let stars = detect_stars(&img);
        assert!(!stars.is_empty());
        let _ = render_spikes(&mut img, &stars, &SpikeConfig::default());
        for &v in img.data() {
            assert!(v.is_finite() && (0.0..=1.0).contains(&v));
        }
    }
}
