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
// -----------------------------------------------------------------------------

pub const MIN_PIXELS: usize = 50;

/// Threshold for float data (`THRESHOLD_FLOAT`).
pub const THRESHOLD_FLOAT: f32 = 0.156863;

/// Result of the barycentre scan: `Ok((x, y))` in the engine display coordinates or `Err(count)`
/// when fewer than [`MIN_PIXELS`] pixels qualify.
pub fn barycentre<T: Copy + PartialOrd>(plane: &[T], rx: usize, ry: usize, threshold: T) -> Result<(f32, f32), usize> {
    if rx < 3 || ry < 3 || plane.len() < rx * ry {
        return Err(0);
    }
    let (mut x1, mut y1, mut x2, mut y2) = (2i64, 0i64, rx as i64 - 3, ry as i64 - 1);
    let (w, h) = (rx as i64, ry as i64);
    if x1 < 1 {
        x1 = 1;
    }
    if y1 < 1 {
        y1 = 1;
    }
    if x2 >= w - 1 {
        x2 = w - 2;
    }
    if y2 >= h - 1 {
        y2 = h - 2;
    }
    let (mut xt, mut yt) = (0f32, 0f32);
    let mut count: i32 = 0;
    for y in y1..=y2 {
        for x in x1..=x2 {
            let i = (y * w + x) as usize;
            let t = threshold;
            if plane[i] >= t && plane[i - 1] >= t && plane[i + 1] >= t && plane[i - rx] >= t && plane[i + rx] >= t {
                xt += x as f32;
                yt += y as f32;
                count += 1;
            }
        }
    }
    if (count as usize) < MIN_PIXELS {
        return Err(count.max(0) as usize);
    }
    let xa = xt / count as f32 + 0.5;
    let ya = yt / count as f32 + 0.5;
    Ok((xa, ry as f32 - ya))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bright_square_centre() {
        let (w, h) = (40usize, 30usize);
        let mut p = vec![0f32; w * h];
        for y in 10..20 {
            for x in 15..25 {
                p[y * w + x] = 0.8;
            }
        }
        let (x, y) = barycentre(&p, w, h, THRESHOLD_FLOAT).unwrap_or((0.0, 0.0));
        assert_eq!(x, 20.0);
        assert_eq!(y, 30.0 - 15.0);
        assert_eq!(barycentre(&vec![0f32; w * h], w, h, THRESHOLD_FLOAT), Err(0));
    }
}
