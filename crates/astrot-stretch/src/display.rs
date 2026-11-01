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

use astrot_core::Image;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::stf::{tstar_channel_stats, tstar_mtf};

/// TStar `ImageBuffer::DisplayMode` (toolbar combo order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DisplayMode {
    #[default]
    Linear,
    AutoStretch,
    Histogram,
    ArcSinh,
    Sqrt,
    Log,
}

impl DisplayMode {
    /// All modes in TStar toolbar order, with their TStar labels.
    pub const ALL: [(DisplayMode, &'static str); 6] = [
        (DisplayMode::Linear, "Linear"),
        (DisplayMode::AutoStretch, "Auto Stretch"),
        (DisplayMode::Histogram, "Histogram"),
        (DisplayMode::ArcSinh, "ArcSinh"),
        (DisplayMode::Sqrt, "Square Root"),
        (DisplayMode::Log, "Logarithmic"),
    ];

    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|(m, _)| *m == self).map(|(_, l)| *l).unwrap_or("Linear")
    }
}

/// TStar `ImageBuffer::ChannelView`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelView {
    #[default]
    Rgb,
    R,
    G,
    B,
}

/// Viewer options (TStar toolbar state).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DisplayOptions {
    pub mode: DisplayMode,
    /// Link the three channels for AutoStretch (TStar "Link channels" toggle).
    pub linked: bool,
    /// AutoStretch target median (TStar median button: 0.10 to 0.35, default 0.25).
    pub target_median: f32,
    pub inverted: bool,
    pub false_color: bool,
    pub channel_view: ChannelView,
    /// Maximum output size; 0 means unlimited.
    pub max_width: usize,
    pub max_height: usize,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        Self {
            mode: DisplayMode::AutoStretch,
            linked: true,
            target_median: 0.25,
            inverted: false,
            false_color: false,
            channel_view: ChannelView::Rgb,
            max_width: 0,
            max_height: 0,
        }
    }
}

/// 8-bit RGBA picture (alpha always 255), row-major, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayImage {
    pub width: usize,
    pub height: usize,
    /// Integer downsampling step used (1 = full resolution).
    pub step: usize,
    pub rgba: Vec<u8>,
}

const LUT_SIZE: usize = 65536;

/// TStar `safeClamp01`: NaN -> 0, values above 1 -> 1.
fn safe_clamp01(v: f32) -> f32 {
    if v.is_nan() || v < 0.0 {
        return 0.0;
    }
    if v > 1.0 { 1.0 } else { v }
}

/// TStar `hsvToRgb` (float variant used by the 24-bit path).
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    if s <= 0.0 {
        return (v, v, v);
    }
    let hh = if h < 360.0 { h } else { 0.0 } / 60.0;
    let i = hh as i32;
    let ff = hh - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * ff);
    let t = v * (1.0 - s * (1.0 - ff));
    match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

/// TStar `hsvToRgb` (uchar variant used by the LUT path: truncating `* 255`).
fn hsv_to_rgb_u8(h: f32, s: f32, v: f32) -> [u8; 3] {
    if s <= 0.0 {
        let g = (v * 255.0) as u8;
        return [g, g, g];
    }
    let mut hh = h;
    if hh >= 360.0 {
        hh = 0.0;
    }
    hh /= 60.0;
    let i = hh as i32;
    let ff = hh - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * ff);
    let t = v * (1.0 - s * (1.0 - ff));
    let (r, g, b) = match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

fn false_color_intensity(channels: usize, r: f32, g: f32, b: f32) -> f32 {
    let i = if channels == 3 { 0.2989 * r + 0.5870 * g + 0.1140 * b } else { r };
    i.clamp(0.0, 1.0)
}

fn step_for(img: &Image, opt: &DisplayOptions) -> usize {
    let (w, h) = (img.width(), img.height());
    let sx = if opt.max_width > 0 && w > opt.max_width { w / opt.max_width } else { 1 };
    let sy = if opt.max_height > 0 && h > opt.max_height { h / opt.max_height } else { 1 };
    sx.max(sy).max(1)
}

/// Per-channel MTF parameters of the 24-bit AutoStretch path: (shadow, midtone, norm).
fn auto_params(img: &Image, linked: bool, target_bg: f32) -> [(f32, f32, f32); 3] {
    const SHADOW_CLIP: f32 = -2.8;
    let nc = img.channels();
    let stats: Vec<(f32, f32)> = (0..nc).into_par_iter().map(|c| tstar_channel_stats(img, c)).collect();
    let one = |med: f32, mad: f32| {
        let mut shadow = (med + SHADOW_CLIP * mad).max(0.0);
        if shadow >= med {
            shadow = (med - 0.001).max(0.0);
        }
        let mut mid = med - shadow;
        if mid <= 0.0 {
            mid = 0.5;
        }
        let m = tstar_mtf(target_bg, mid);
        let norm = 1.0 / (1.0 - shadow + 1e-9);
        (shadow, m, norm)
    };
    let mut out = [(0.0f32, 0.0f32, 0.0f32); 3];
    if linked && nc == 3 {
        let (mut am, mut ad, mut active) = (0.0f32, 0.0f32, 0);
        for &(m, d) in &stats {
            if m > 1e-9 || d > 1e-9 {
                am += m;
                ad += d;
                active += 1;
            }
        }
        if active > 0 {
            am /= active as f32;
            ad /= active as f32;
        } else {
            am = (stats[0].0 + stats[1].0 + stats[2].0) / 3.0;
            ad = (stats[0].1 + stats[1].1 + stats[2].1) / 3.0;
        }
        let p = one(am, ad);
        out = [p, p, p];
    } else {
        for (c, &(m, d)) in stats.iter().enumerate().take(3) {
            out[c] = one(m, d);
        }
    }
    out
}

fn build_luts(img: &Image, mode: DisplayMode) -> Vec<Vec<f32>> {
    let nc = img.channels();
    let n = nc.max(3);
    let ident = |i: usize| i as f32 / (LUT_SIZE - 1) as f32;
    let mut luts = vec![vec![0.0f32; LUT_SIZE]; n];
    match mode {
        DisplayMode::ArcSinh => {
            let strength = 100.0f32;
            for lut in luts.iter_mut().take(nc) {
                for (i, v) in lut.iter_mut().enumerate() {
                    *v = (ident(i) * strength).asinh() / strength.asinh();
                }
            }
        }
        DisplayMode::Sqrt => {
            for lut in luts.iter_mut().take(nc) {
                for (i, v) in lut.iter_mut().enumerate() {
                    *v = ident(i).sqrt();
                }
            }
        }
        DisplayMode::Log => {
            let scale = 65535.0f32 / 10.0;
            let norm = 1.0 / scale.ln();
            let min_val = 10.0f32 / 65535.0;
            for lut in luts.iter_mut().take(nc) {
                for (i, v) in lut.iter_mut().enumerate() {
                    let x = ident(i);
                    *v = if x < min_val { 0.0 } else { (x * scale).ln() * norm };
                }
            }
        }
        DisplayMode::Histogram => {
            let (w, h) = (img.width(), img.height());
            let total = w * h * nc;
            let skip = if total > 2_000_000 { 4 } else { 1 };
            let mut hists = vec![vec![0i64; LUT_SIZE]; nc];
            // TStar walks the interleaved buffer with stride skip * channels: pixel p, p + skip...
            let mut p = 0usize;
            while p < w * h {
                for (c, hist) in hists.iter_mut().enumerate() {
                    let v = img.plane(c).map(|pl| pl[p]).unwrap_or(0.0);
                    let idx = ((v * (LUT_SIZE - 1) as f32) as i64).clamp(0, LUT_SIZE as i64 - 1) as usize;
                    hist[idx] += 1;
                }
                p += skip;
            }
            for (c, hist) in hists.iter().enumerate() {
                let n_total: i64 = hist.iter().sum();
                let min_cdf = hist.iter().copied().find(|&x| x > 0).unwrap_or(0);
                let mut cdf = 0i64;
                for (i, v) in luts[c].iter_mut().enumerate() {
                    cdf += hist[i];
                    let val = if n_total > min_cdf { (cdf - min_cdf) as f32 / (n_total - min_cdf) as f32 } else { ident(i) };
                    *v = val.clamp(0.0, 1.0);
                }
            }
        }
        DisplayMode::Linear | DisplayMode::AutoStretch => {
            for lut in luts.iter_mut().take(nc) {
                for (i, v) in lut.iter_mut().enumerate() {
                    *v = ident(i);
                }
            }
        }
    }
    luts
}

/// Render the display picture of `img` with TStar's viewer semantics.
pub fn render(img: &Image, opt: &DisplayOptions) -> DisplayImage {
    let (w, h, nc) = (img.width(), img.height(), img.channels());
    let step = step_for(img, opt);
    let (ow, oh) = (w / step, h / step);
    let mut rgba = vec![255u8; ow * oh * 4];
    if ow == 0 || oh == 0 || nc == 0 {
        return DisplayImage { width: ow, height: oh, step, rgba };
    }
    let planes: Vec<&[f32]> = img.planes().collect();
    let sample = |c: usize, x: usize, y: usize| -> f32 {
        let (sx, sy) = ((x * step).min(w - 1), (y * step).min(h - 1));
        planes.get(c).map(|p| p[sy * w + sx]).unwrap_or(0.0)
    };
    let gray = nc == 1 && !opt.false_color;
    if opt.mode == DisplayMode::AutoStretch {
        let params = auto_params(img, opt.linked, opt.target_median);
        // Rows are independent: they are rendered on every core.
        rgba.par_chunks_mut(ow * 4).enumerate().for_each(|(y, row)| {
            for x in 0..ow {
                let mut v = [0.0f32; 3];
                for (c, vc) in v.iter_mut().enumerate() {
                    let raw = if c < nc { sample(c, x, y) } else { 0.0 };
                    let (shadow, m, norm) = params[c];
                    let mut t = safe_clamp01(raw);
                    t = (t - shadow) * norm;
                    t = tstar_mtf(m, safe_clamp01(t));
                    if opt.inverted {
                        t = 1.0 - t;
                    }
                    *vc = safe_clamp01(t);
                }
                let (mut r, mut g, mut b) = (v[0], v[1], v[2]);
                if opt.false_color {
                    let hue = (1.0 - false_color_intensity(nc, r, g, b)) * 300.0;
                    (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
                }
                let o = x * 4;
                if gray {
                    let q = (r * 255.0 + 0.5) as u8;
                    row[o..o + 3].copy_from_slice(&[q, q, q]);
                } else {
                    row[o] = (r * 255.0 + 0.5) as u8;
                    row[o + 1] = (g * 255.0 + 0.5) as u8;
                    row[o + 2] = (b * 255.0 + 0.5) as u8;
                }
            }
        });
    } else {
        let luts = build_luts(img, opt.mode);
        let idx = |v: f32| (v * (LUT_SIZE - 1) as f32) as usize;
        rgba.par_chunks_mut(ow * 4).enumerate().for_each(|(y, row)| {
            for x in 0..ow {
                let o = x * 4;
                let (r, g, b) = if nc == 1 {
                    let mut out = luts[0][idx(safe_clamp01(sample(0, x, y)))];
                    if opt.inverted {
                        out = 1.0 - out;
                    }
                    (out, out, out)
                } else {
                    let mut c3 = [0.0f32; 3];
                    for (c, cv) in c3.iter_mut().enumerate() {
                        let raw = if c < nc { sample(c, x, y) } else { 0.0 };
                        *cv = luts[c][idx(safe_clamp01(raw))];
                        if opt.inverted {
                            *cv = 1.0 - *cv;
                        }
                    }
                    (c3[0], c3[1], c3[2])
                };
                if opt.false_color {
                    let hue = (1.0 - false_color_intensity(nc, r, g, b)) * 300.0;
                    row[o..o + 3].copy_from_slice(&hsv_to_rgb_u8(hue, 1.0, 1.0));
                } else {
                    row[o] = (r.clamp(0.0, 1.0) * 255.0) as u8;
                    row[o + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
                    row[o + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
                }
            }
        });
    }
    if nc == 3 && !gray && opt.channel_view != ChannelView::Rgb {
        let ch = match opt.channel_view {
            ChannelView::G => 1,
            ChannelView::B => 2,
            _ => 0,
        };
        rgba.par_chunks_exact_mut(4).for_each(|px| {
            let v = px[ch];
            px[0] = v;
            px[1] = v;
            px[2] = v;
        });
    }
    DisplayImage { width: ow, height: oh, step, rgba }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ramp(w: usize, h: usize, c: usize) -> Image {
        let n = w * h;
        let data: Vec<f32> = (0..n * c).map(|i| ((i % n) as f32 / n as f32) * 0.5 + 0.01 * (i / n) as f32).collect();
        Image::from_planar(w, h, c, data).unwrap()
    }

    #[test]
    fn linear_is_truncated_identity() {
        let img = Image::from_planar(2, 1, 1, vec![0.5, 1.0]).unwrap();
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Linear, ..Default::default() });
        // trunc(0.5 * 65535) / 65535 * 255 = 127.498 -> 127 (truncation, TStar LUT path)
        assert_eq!(&d.rgba[..4], &[127, 127, 127, 255]);
        assert_eq!(&d.rgba[4..8], &[255, 255, 255, 255]);
    }

    #[test]
    fn nan_and_out_of_range_are_safe() {
        let img = Image::from_planar(3, 1, 1, vec![f32::NAN, -1.0, 7.0]).unwrap();
        for (mode, _) in DisplayMode::ALL {
            for fc in [false, true] {
                let d = render(&img, &DisplayOptions { mode, false_color: fc, ..Default::default() });
                assert_eq!(d.rgba.len(), 12);
            }
        }
    }

    #[test]
    fn downsampling_uses_integer_step() {
        let img = ramp(100, 50, 3);
        let d = render(&img, &DisplayOptions { max_width: 30, max_height: 30, ..Default::default() });
        assert_eq!((d.step, d.width, d.height), (3, 33, 16));
    }

    #[test]
    fn channel_view_replicates_channel() {
        let img = ramp(8, 8, 3);
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Linear, channel_view: ChannelView::G, ..Default::default() });
        assert!(d.rgba.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]));
    }

    #[test]
    fn invert_flips_linear() {
        let img = Image::from_planar(1, 1, 1, vec![0.0]).unwrap();
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Linear, inverted: true, ..Default::default() });
        assert_eq!(&d.rgba[..3], &[255, 255, 255]);
    }

    #[test]
    fn false_color_extremes() {
        // intensity 1 -> hue 0 (red); intensity 0 -> hue 300 (magenta)
        let img = Image::from_planar(2, 1, 1, vec![1.0, 0.0]).unwrap();
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Linear, false_color: true, ..Default::default() });
        assert_eq!(&d.rgba[..3], &[255, 0, 0]);
        assert_eq!(&d.rgba[4..7], &[255, 0, 255]);
    }
}
