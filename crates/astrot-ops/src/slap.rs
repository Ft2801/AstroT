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
// The monotone cubic interpolation of the colour curve reproduces
// `scipy.interpolate.PchipInterpolator` of SciPy (https://scipy.org), which is
// licensed under BSD-3-Clause, Copyright (C) 2001-2002 Enthought, Inc. and
// others; the end point derivative rule is the one of Fritsch and Carlson as
// SciPy implements it.
// -----------------------------------------------------------------------------

pub const PALETTES: [(&str, f64, f64, f64); 9] = [
    ("White Light Solar (warm yellow)", 1.00, 0.85, 0.55),
    ("Hα Solar (deep red)", 1.00, 0.25, 0.10),
    ("Ca-K Solar (violet)", 0.55, 0.55, 1.00),
    ("He I 10830 (teal)", 0.30, 0.90, 0.80),
    ("Lunar (natural grey)", 1.00, 0.97, 0.90),
    ("Lunar (false colour)", 0.75, 0.85, 1.00),
    ("Planetary (natural)", 1.00, 1.00, 1.00),
    ("Jupiter (warm)", 1.00, 0.92, 0.78),
    ("Mars (rust)", 1.00, 0.60, 0.35),
];

/// The weights of a palette by its name, or of the given weights when the name
/// is not one of the nine.
pub fn palette_weights(name: &str) -> Option<(f64, f64, f64)> {
    PALETTES.iter().find(|(n, _, _, _)| *n == name).map(|(_, r, g, b)| (*r, *g, *b))
}

/// One cubic Hermite piece of the curve, on `t` in `0..=1`.
fn hermite(t: f64, y0: f64, y1: f64, m0: f64, m1: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    (2.0 * t3 - 3.0 * t2 + 1.0) * y0 + (t3 - 2.0 * t2 + t) * m0 + (-2.0 * t3 + 3.0 * t2) * y1 + (t3 - t2) * m1
}

/// The derivative SciPy gives the two ends of a PCHIP with one interior point.
fn edge_slope(delta0: f64, delta1: f64, own: f64, other: f64) -> f64 {
    let mut d = 1.5 * own - 0.5 * other;
    let _ = (delta0, delta1);
    if d * own <= 0.0 {
        d = 0.0;
    } else if own * other < 0.0 && d.abs() >= 3.0 * own.abs() {
        d = 3.0 * own;
    }
    d
}

/// The 65 536 sample curve of one channel weight, as the colourise step builds it.
pub fn weight_lut(weight: f64, size: usize) -> Vec<f32> {
    let size = size.max(2);
    let y0 = 0.0;
    let y1 = 0.5 * weight;
    let y2 = weight.min(1.0);
    let (y1, y2) = (y1.clamp(0.0, 1.0), y2.clamp(0.0, 1.0));
    let h = 0.5;
    let delta0 = (y1 - y0) / h;
    let delta1 = (y2 - y1) / h;
    let m0 = edge_slope(delta0, delta1, delta0, delta1);
    let m1_mid = if delta0 * delta1 <= 0.0 {
        0.0
    } else {
        let w1 = 2.0 * h + h;
        let w2 = h + 2.0 * h;
        (w1 + w2) / (w1 / delta0 + w2 / delta1)
    };
    let m2 = edge_slope(delta1, delta0, delta1, delta0);
    let mut out = Vec::with_capacity(size);
    for i in 0..size {
        let x = i as f64 / (size - 1) as f64;
        let v = if x <= h {
            hermite(x / h, y0, y1, m0 * h, m1_mid * h)
        } else {
            let t = (x - h) / h;
            hermite(t, y1, y2, m1_mid * h, m2 * h)
        };
        out.push(v.clamp(0.0, 1.0) as f32);
    }
    out
}

/// Whether the palette leaves the frame unchanged (all three weights one).
pub fn is_neutral(weights: (f64, f64, f64)) -> bool {
    (weights.0 - 1.0).abs() < 0.01 && (weights.1 - 1.0).abs() < 0.01 && (weights.2 - 1.0).abs() < 0.01
}

/// Colourise the planar frame with the weights of a palette, in place. The frame must have three
/// channels; a one channel frame is replicated to three first by the caller, as the toolkit does
/// when it converts the monochrome frame before it colours it.
pub fn colorize(data: &mut [f32], w: usize, h: usize, channels: usize, weights: (f64, f64, f64)) -> bool {
    if channels < 3 || w == 0 || h == 0 || data.len() < w * h * channels {
        return false;
    }
    if is_neutral(weights) {
        return false;
    }
    let luts = [weight_lut(weights.0, 65536), weight_lut(weights.1, 65536), weight_lut(weights.2, 65536)];
    let n = w * h;
    for (c, lut) in luts.iter().enumerate() {
        let size = lut.len();
        let base = c * n;
        let scale = (size - 1) as f32;
        crate::parx::each_mut(&mut data[base..base + n], |v| {
            // The reference multiplies in single precision before it truncates to an index.
            let scaled = *v * scale;
            let idx = if scaled < 0.0 { 0 } else { scaled as usize };
            let idx = idx.min(size - 1);
            *v = lut[idx];
        });
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_passes_through_its_three_nodes() {
        for w in [0.1f64, 0.25, 0.55, 0.85, 1.0] {
            let lut = weight_lut(w, 1025);
            assert!(lut[0].abs() < 1e-6, "w {w} start");
            let mid = lut[512];
            assert!((mid - (0.5 * w) as f32).abs() < 2e-5, "w {w} middle {mid}");
            let end = lut[1024];
            assert!((end - w.min(1.0) as f32).abs() < 2e-5, "w {w} end {end}");
        }
    }

    #[test]
    fn the_curve_never_goes_backwards() {
        for w in [0.1f64, 0.5, 0.9] {
            let lut = weight_lut(w, 4096);
            assert!(lut.windows(2).all(|p| p[1] >= p[0] - 1e-7), "w {w}");
            assert!(lut.iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }

    #[test]
    fn a_neutral_palette_leaves_the_frame_alone() {
        let (w, h) = (4usize, 4usize);
        let mut data: Vec<f32> = (0..w * h * 3).map(|i| i as f32 / (w * h * 3) as f32).collect();
        let before = data.clone();
        assert!(!colorize(&mut data, w, h, 3, (1.0, 1.0, 1.0)));
        assert_eq!(data, before);
        assert!(is_neutral(palette_weights("Planetary (natural)").unwrap_or((0.0, 0.0, 0.0))));
    }

    #[test]
    fn the_warm_palette_cools_the_blue_channel() {
        let (w, h) = (2usize, 2usize);
        let mut data = vec![0.5f32; w * h * 3];
        let weights = palette_weights("White Light Solar (warm yellow)").expect("the palette");
        assert!(colorize(&mut data, w, h, 3, weights));
        let n = w * h;
        assert!((data[0] - 0.5).abs() < 1e-5, "red {}", data[0]);
        assert!((data[n] - 0.425).abs() < 1e-4, "green {}", data[n]);
        assert!((data[2 * n] - 0.275).abs() < 1e-4, "blue {}", data[2 * n]);
    }

    #[test]
    fn a_mono_frame_is_refused() {
        let mut data = vec![0.5f32; 16];
        assert!(!colorize(&mut data, 4, 4, 1, (1.0, 0.5, 0.5)));
    }

    #[test]
    fn the_nine_palettes_are_all_readable() {
        assert_eq!(PALETTES.len(), 9);
        for (name, r, g, b) in PALETTES {
            assert_eq!(palette_weights(name), Some((r, g, b)));
        }
        assert_eq!(palette_weights("Mars (rust)"), Some((1.0, 0.60, 0.35)));
        assert_eq!(palette_weights("nope"), None);
    }
}
