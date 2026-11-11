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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

pub fn dilate_rect_u8(src: &[u8], width: usize, height: usize, k: usize) -> Vec<u8> {
    let mut dst = vec![0u8; src.len()];
    if k <= 1 || width == 0 || height == 0 {
        dst.copy_from_slice(src);
        return dst;
    }
    let anchor = (k / 2) as isize;
    crate::parx::chunks_mut_enum(&mut (dst)[..], width, |y, row_out| {
        if y >= height {
            return;
        }
        for x in 0..width {
            let mut best = 0u8;
            for dy in 0..k as isize {
                let yy = y as isize + dy - anchor;
                if yy < 0 || yy >= height as isize {
                    continue;
                }
                let row = yy as usize * width;
                for dx in 0..k as isize {
                    let xx = x as isize + dx - anchor;
                    if xx < 0 || xx >= width as isize {
                        continue;
                    }
                    let v = src[row + xx as usize];
                    if v > best {
                        best = v;
                    }
                }
            }
            row_out[x] = best;
        }
    });
    dst
}

/// The band of pixels within `thickness / 2` of the segment `(sx, sy) - (ex, ey)`, all of them
/// with value 255, in FITS row order (row 0 at the bottom).
#[allow(clippy::too_many_arguments)] // the segment and the frame, as the caller has them
pub fn fill_segment_band_u8(mask: &mut [u8], width: usize, height: usize, sx: f64, sy: f64, ex: f64, ey: f64, thickness: f64) {
    if width == 0 || height == 0 {
        return;
    }
    let radius = (thickness.max(0.0) - 1.0) / 2.0;
    let (dx, dy) = (ex - sx, ey - sy);
    let len2 = dx * dx + dy * dy;
    let xmin = (sx.min(ex) - radius).floor().max(0.0) as usize;
    let xmax = ((sx.max(ex) + radius).ceil() as isize).clamp(0, width as isize - 1) as usize;
    let ymin = (sy.min(ey) - radius).floor().max(0.0) as usize;
    let ymax = ((sy.max(ey) + radius).ceil() as isize).clamp(0, height as isize - 1) as usize;
    for y in ymin..=ymax {
        for x in xmin..=xmax {
            let (px, py) = (x as f64, y as f64);
            let t = if len2 > 0.0 { (((px - sx) * dx + (py - sy) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let (qx, qy) = (sx + dx * t, sy + dy * t);
            let dist = ((px - qx) * (px - qx) + (py - qy) * (py - qy)).sqrt();
            if dist <= radius.max(0.5) {
                mask[y * width + x] = 255;
            }
        }
    }
}

/// `create_streak_masks(rx, ry, sx, sy, ex, ey, fwhm, &aperture_mask, &background_mask)`: the band
/// of the streak and the ring of background around it, both in FITS row order. The coordinates are
/// display coordinates, as the tracks of the detection are.
///
/// The band is `3 fwhm` wide; the background is what is left of the same band grown by
/// `6 fwhm` (`6` at least) once it is grown by `3 fwhm` (`3` at least), which is how the C code
/// subtracts the two dilations.
pub fn create_streak_masks(rx: usize, ry: usize, sx: i32, sy: i32, ex: i32, ey: i32, fwhm: f32) -> (Vec<u8>, Vec<u8>) {
    let mut aperture = vec![0u8; rx * ry];
    let thickness = (3.0f32 * fwhm).round() as f64;
    // display to FITS y, as `Point(sx, ry - sy)` does.
    let fx0 = sx as f64;
    let fy0 = (ry as i32 - sy) as f64;
    let fx1 = ex as f64;
    let fy1 = (ry as i32 - ey) as f64;
    fill_segment_band_u8(&mut aperture, rx, ry, fx0, fy0, fx1, fy1, thickness);

    let grow1 = (3).max(thickness.round() as usize);
    let grow2 = 6usize.max((6.0f32 * fwhm).round() as usize);
    let inner = dilate_rect_u8(&aperture, rx, ry, grow1);
    let outer = dilate_rect_u8(&aperture, rx, ry, grow2);
    let background: Vec<u8> = outer.iter().zip(&inner).map(|(o, i)| o.saturating_sub(*i)).collect();
    (aperture, background)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A horizontal band is as wide as it was asked to be, and the background is the ring around
    /// it, never overlapping the band.
    #[test]
    fn the_band_and_the_ring_have_the_expected_width() {
        let (rx, ry) = (61, 61);
        let (ap, bg) = create_streak_masks(rx, ry, 10, 30, 50, 30, 2.0);
        // thickness 6: the count of the band is about 41 * 6.
        let ap_count = ap.iter().filter(|v| **v != 0).count();
        assert!((41 * 5..=41 * 7).contains(&ap_count), "{ap_count}");
        let bg_count = bg.iter().filter(|v| **v != 0).count();
        assert!(bg_count > ap_count, "{bg_count} {ap_count}");
        for (i, v) in ap.iter().enumerate() {
            if *v != 0 {
                assert_eq!(bg[i], 0, "a pixel in both masks at {i}");
            }
        }
    }

    /// The band is in FITS row order: a streak given in display coordinates a little below the
    /// middle lands a little below the middle of the array too.
    #[test]
    fn the_band_is_written_in_fits_rows() {
        let (rx, ry) = (40, 40);
        let (ap, _) = create_streak_masks(rx, ry, 10, 10, 30, 10, 1.0);
        let row = |y: usize| ap[y * rx..(y + 1) * rx].iter().filter(|v| **v != 0).count();
        // display y = 10 is FITS row 30.
        assert!(row(30) > 0, "the streak is not on row 30");
        assert_eq!(row(10), 0);
    }

    /// The dilation takes the largest sample of the anchored rectangle and ignores the outside.
    #[test]
    fn the_rectangular_dilation_grows_one_pixel_each_side() {
        let (w, h) = (5, 5);
        let mut m = vec![0u8; w * h];
        m[2 * w + 2] = 255;
        let d = dilate_rect_u8(&m, w, h, 3);
        let lit: Vec<usize> = d.iter().enumerate().filter(|(_, v)| **v != 0).map(|(i, _)| i).collect();
        assert_eq!(lit.len(), 9, "{lit:?}");
    }
}
