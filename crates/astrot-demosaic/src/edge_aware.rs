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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

use crate::Rgb;

/// TStar `Debayer::getPatternOffsets`: `(red_row, red_col, blue_row, blue_col)`.
fn pattern_offsets(pattern: &str) -> (usize, usize, usize, usize) {
    match pattern {
        "BGGR" => (1, 1, 0, 0),
        "GBRG" => (1, 0, 0, 1),
        "GRBG" => (0, 1, 1, 0),
        // RGGB and the C `default:` branch.
        _ => (0, 0, 1, 1),
    }
}

/// TStar `Debayer::isRed` / `isBlue`.
#[inline]
fn is_at(x: usize, y: usize, row: usize, col: usize) -> bool {
    y % 2 == row && x % 2 == col
}

/// The four 4-connected neighbours, in TStar's accumulation order (left, right, up, down).
#[inline]
fn cross(raw: &[f32], w: usize, h: usize, x: usize, y: usize) -> f32 {
    let mut sum = 0f32;
    let mut n = 0f32;
    if x > 0 {
        sum += raw[y * w + x - 1];
        n += 1.0;
    }
    if x < w - 1 {
        sum += raw[y * w + x + 1];
        n += 1.0;
    }
    if y > 0 {
        sum += raw[(y - 1) * w + x];
        n += 1.0;
    }
    if y < h - 1 {
        sum += raw[(y + 1) * w + x];
        n += 1.0;
    }
    if n > 0.0 { sum / n } else { 0.0 }
}

/// The four diagonal neighbours, in TStar's accumulation order.
#[inline]
fn diagonals(raw: &[f32], w: usize, h: usize, x: usize, y: usize) -> f32 {
    let mut sum = 0f32;
    let mut n = 0f32;
    if x > 0 && y > 0 {
        sum += raw[(y - 1) * w + x - 1];
        n += 1.0;
    }
    if x < w - 1 && y > 0 {
        sum += raw[(y - 1) * w + x + 1];
        n += 1.0;
    }
    if x > 0 && y < h - 1 {
        sum += raw[(y + 1) * w + x - 1];
        n += 1.0;
    }
    if x < w - 1 && y < h - 1 {
        sum += raw[(y + 1) * w + x + 1];
        n += 1.0;
    }
    if n > 0.0 { sum / n } else { 0.0 }
}

/// The two horizontal neighbours (`left, right`), in TStar's accumulation order.
#[inline]
fn horizontal(raw: &[f32], w: usize, x: usize, y: usize) -> f32 {
    let mut sum = 0f32;
    let mut n = 0f32;
    if x > 0 {
        sum += raw[y * w + x - 1];
        n += 1.0;
    }
    if x < w - 1 {
        sum += raw[y * w + x + 1];
        n += 1.0;
    }
    if n > 0.0 { sum / n } else { 0.0 }
}

/// The two vertical neighbours (`up, down`), in TStar's accumulation order.
#[inline]
fn vertical(raw: &[f32], w: usize, h: usize, x: usize, y: usize) -> f32 {
    let mut sum = 0f32;
    let mut n = 0f32;
    if y > 0 {
        sum += raw[(y - 1) * w + x];
        n += 1.0;
    }
    if y < h - 1 {
        sum += raw[(y + 1) * w + x];
        n += 1.0;
    }
    if n > 0.0 { sum / n } else { 0.0 }
}

/// TStar `Debayer::bilinear`: at a red or blue site the missing green is the mean of the
/// 4-connected neighbours and the opposite colour the mean of the four diagonals; at a green
/// site red and blue are the means of the two neighbours on the row or the column that holds
/// them. `None` when the buffer is not `width * height` samples.
pub fn bilinear(width: usize, height: usize, raw: &[f32], pattern: &str) -> Option<Rgb> {
    if width == 0 || height == 0 || raw.len() != width * height {
        return None;
    }
    let (rr, rc, br, bc) = pattern_offsets(pattern);
    let mut out = Rgb::new(width, height);
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width {
                let val = raw[y * width + x];
                let (r, g, b) = if is_at(x, y, rr, rc) {
                    (val, cross(raw, width, height, x, y), diagonals(raw, width, height, x, y))
                } else if is_at(x, y, br, bc) {
                    (diagonals(raw, width, height, x, y), cross(raw, width, height, x, y), val)
                } else {
                    // Green site: which colour shares the row (`redHorizontal = y % 2 == redRow`).
                    if y % 2 == rr {
                        (horizontal(raw, width, x, y), val, vertical(raw, width, height, x, y))
                    } else {
                        (vertical(raw, width, height, x, y), val, horizontal(raw, width, x, y))
                    }
                };
                let i = y * width + x;
                out.red[i] = r;
                out.green[i] = g;
                out.blue[i] = b;
            }
        }
    });
    Some(out)
}

/// TStar `Debayer::edgeAware`: interpolate each missing colour with the local neighbours
/// weighted by `1 / (1 + 10 * |centre - neighbour|)`. The source clamps each neighbour
/// coordinate to the image boundary, including at corners and along the last row/column.
/// `None` when the buffer is not `width * height` samples.
#[allow(clippy::too_many_arguments)]
#[inline]
fn clamped_pixel(raw: &[f32], width: usize, height: usize, x: isize, y: isize) -> f32 {
    let x = x.clamp(0, (width - 1) as isize) as usize;
    let y = y.clamp(0, (height - 1) as isize) as usize;
    raw[y * width + x]
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn edge_weight(raw: &[f32], width: usize, height: usize, x: isize, y: isize, nx: isize, ny: isize) -> f32 {
    let diff = (clamped_pixel(raw, width, height, x, y) - clamped_pixel(raw, width, height, nx, ny)).abs();
    1.0f32 / (1.0f32 + diff * 10.0f32)
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn weighted_four(v0: f32, w0: f32, v1: f32, w1: f32, v2: f32, w2: f32, v3: f32, w3: f32) -> f32 {
    (v0 * w0 + v1 * w1 + v2 * w2 + v3 * w3) / (w0 + w1 + w2 + w3)
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn weighted_pair(v0: f32, w0: f32, v1: f32, w1: f32) -> f32 {
    (v0 * w0 + v1 * w1) / (w0 + w1)
}

/// TStar `Debayer::edgeAware`: the measured colour is copied; every missing colour is a
/// weighted mean of its two or four nearest CFA-compatible neighbours. This intentionally
/// reproduces TStar's simple per-pixel gradient weighting rather than substituting RCD/AHD.
pub fn edge_aware(width: usize, height: usize, raw: &[f32], pattern: &str) -> Option<Rgb> {
    if width == 0 || height == 0 || raw.len() != width * height {
        return None;
    }
    let (rr, rc, br, bc) = pattern_offsets(pattern);
    let mut out = Rgb::new(width, height);
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width {
                let (ix, iy) = (x as isize, y as isize);
                let at = |px, py| clamped_pixel(raw, width, height, px, py);
                let weight = |nx, ny| edge_weight(raw, width, height, ix, iy, nx, ny);
                let center = raw[y * width + x];
                let (r, g, b) = if is_at(x, y, rr, rc) {
                    let (w1, w2, w3, w4) = (weight(ix - 1, iy), weight(ix + 1, iy), weight(ix, iy - 1), weight(ix, iy + 1));
                    let g = weighted_four(at(ix - 1, iy), w1, at(ix + 1, iy), w2, at(ix, iy - 1), w3, at(ix, iy + 1), w4);
                    let (w1, w2, w3, w4) = (weight(ix - 1, iy - 1), weight(ix + 1, iy - 1), weight(ix - 1, iy + 1), weight(ix + 1, iy + 1));
                    let b = weighted_four(at(ix - 1, iy - 1), w1, at(ix + 1, iy - 1), w2, at(ix - 1, iy + 1), w3, at(ix + 1, iy + 1), w4);
                    (center, g, b)
                } else if is_at(x, y, br, bc) {
                    let (w1, w2, w3, w4) = (weight(ix - 1, iy), weight(ix + 1, iy), weight(ix, iy - 1), weight(ix, iy + 1));
                    let g = weighted_four(at(ix - 1, iy), w1, at(ix + 1, iy), w2, at(ix, iy - 1), w3, at(ix, iy + 1), w4);
                    let (w1, w2, w3, w4) = (weight(ix - 1, iy - 1), weight(ix + 1, iy - 1), weight(ix - 1, iy + 1), weight(ix + 1, iy + 1));
                    let r = weighted_four(at(ix - 1, iy - 1), w1, at(ix + 1, iy - 1), w2, at(ix - 1, iy + 1), w3, at(ix + 1, iy + 1), w4);
                    (r, g, center)
                } else if y % 2 == rr {
                    let (w1, w2) = (weight(ix - 1, iy), weight(ix + 1, iy));
                    let r = weighted_pair(at(ix - 1, iy), w1, at(ix + 1, iy), w2);
                    let (w1, w2) = (weight(ix, iy - 1), weight(ix, iy + 1));
                    let b = weighted_pair(at(ix, iy - 1), w1, at(ix, iy + 1), w2);
                    (r, center, b)
                } else {
                    let (w1, w2) = (weight(ix - 1, iy), weight(ix + 1, iy));
                    let b = weighted_pair(at(ix - 1, iy), w1, at(ix + 1, iy), w2);
                    let (w1, w2) = (weight(ix, iy - 1), weight(ix, iy + 1));
                    let r = weighted_pair(at(ix, iy - 1), w1, at(ix, iy + 1), w2);
                    (r, center, b)
                };
                let i = y * width + x;
                out.red[i] = r;
                out.green[i] = g;
                out.blue[i] = b;
            }
        }
    });
    Some(out)
}

/// TStar `Debayer::superpixel`: 2x2 binning, so the output is half the size (odd last row and
/// column dropped). `None` when the buffer is not `width * height` samples.
pub fn superpixel(width: usize, height: usize, raw: &[f32], pattern: &str) -> Option<Rgb> {
    if width == 0 || height == 0 || raw.len() != width * height {
        return None;
    }
    let (ow, oh) = (width / 2, height / 2);
    let mut out = Rgb::new(ow, oh);
    if ow == 0 || oh == 0 {
        return Some(out);
    }
    for y in 0..oh {
        for x in 0..ow {
            let (sx, sy) = (x * 2, y * 2);
            let p00 = raw[sy * width + sx];
            let p10 = raw[sy * width + sx + 1];
            let p01 = raw[(sy + 1) * width + sx];
            let p11 = raw[(sy + 1) * width + sx + 1];
            let (r, g, b) = match pattern {
                "RGGB" => (p00, (p10 + p01) * 0.5, p11),
                "BGGR" => (p11, (p10 + p01) * 0.5, p00),
                "GBRG" => (p01, (p00 + p11) * 0.5, p10),
                "GRBG" => (p10, (p00 + p11) * 0.5, p01),
                // The C `default:` branch: the mean of the whole cell.
                _ => {
                    let m = (p00 + p10 + p01 + p11) * 0.25;
                    (m, m, m)
                }
            };
            let i = y * ow + x;
            out.red[i] = r;
            out.green[i] = g;
            out.blue[i] = b;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilinear_interpolates_the_missing_colours() {
        // 2x2 RGGB cell: r g / g b, every missing value is the mean of its neighbours.
        let raw = [0.1f32, 0.2, 0.3, 0.4];
        let o = bilinear(2, 2, &raw, "RGGB").unwrap_or_else(|| Rgb::new(0, 0));
        // (0,0) red: g = mean of the two in-range 4-connected, b = the only diagonal.
        assert_eq!(o.red, vec![0.1, 0.1, 0.1, 0.1]);
        assert_eq!(o.green, vec![0.25, 0.2, 0.3, 0.25]);
        assert_eq!(o.blue, vec![0.4, 0.4, 0.4, 0.4]);
    }

    #[test]
    fn edge_aware_weights_neighbours_and_clamps_at_image_edges() {
        let raw = [0.1f32, 0.2, 0.3, 0.4];
        let out = edge_aware(2, 2, &raw, "RGGB").unwrap_or_else(|| Rgb::new(0, 0));
        assert_eq!(out.red[0], 0.1);
        // At the top-left corner, the missing left/up samples are clamped to the centre.
        assert!((out.green[0] - 0.14117648).abs() < 1e-6);
        assert!((out.blue[0] - 0.192).abs() < 1e-6);
        assert!(edge_aware(0, 2, &[], "RGGB").is_none());
        assert!(edge_aware(2, 2, &[0.0], "RGGB").is_none());
    }

    #[test]
    fn edge_aware_preserves_a_constant_field_for_all_bayer_patterns() {
        let raw = vec![0.375f32; 15];
        for pattern in ["RGGB", "BGGR", "GRBG", "GBRG"] {
            let out = edge_aware(5, 3, &raw, pattern).unwrap_or_else(|| Rgb::new(0, 0));
            assert!(out.red.iter().chain(&out.green).chain(&out.blue).all(|&v| v == 0.375));
        }
    }

    #[test]
    fn superpixel_bins_two_by_two() {
        let raw = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0];
        let o = superpixel(4, 4, &raw, "RGGB").unwrap_or_else(|| Rgb::new(0, 0));
        assert_eq!((o.width, o.height), (2, 2));
        // cell (0,0): r = raw[0] = 1, g = (2 + 5)/2, b = raw[5] = 6
        assert_eq!((o.red[0], o.green[0], o.blue[0]), (1.0, 3.5, 6.0));
        // cell (1,1): r = raw[10] = 11, g = (12 + 15)/2, b = raw[15] = 16
        assert_eq!((o.red[3], o.green[3], o.blue[3]), (11.0, 13.5, 16.0));
        assert!(superpixel(2, 2, &[0.0], "RGGB").is_none());
    }
}
