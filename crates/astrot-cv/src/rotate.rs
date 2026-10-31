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

use crate::linalg::{gemm33, solve3x3};

/// The 3x3 identity, row-major.
const IDENTITY: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// OpenCV `RotatedRect::points` followed by `RotatedRect::boundingRect2f`: the size of the
/// axis-aligned bounding box of an `image_w` x `image_h` frame rotated by `angle` degrees about
/// `center`. The four corners are built in single precision (the halves of the cosine and sine
/// are `float`) and the box is the float difference of the extremes.
///
/// `cvGetBoundingRectSize` stores the `Rect2f` in a `Rect` (`Rect2i`), and that conversion
/// saturates each member with `saturate_cast<int>`, i.e. OpenCV `cvRound`: the extents are
/// rounded to the nearest integer, not truncated.
pub fn bounding_rect_size(image_w: usize, image_h: usize, center_x: f64, center_y: f64, angle: f64) -> (usize, usize) {
    let radians = angle * std::f64::consts::PI / 180.0;
    let b = (radians.cos() * 0.5) as f32;
    let a = (radians.sin() * 0.5) as f32;
    let (cx, cy) = (center_x as f32, center_y as f32);
    let (sw, sh) = (image_w as f32, image_h as f32);
    let (x0, y0) = (cx - a * sh - b * sw, cy + b * sh - a * sw);
    let (x1, y1) = (cx + a * sh - b * sw, cy - b * sh - a * sw);
    // The opposite corners are the point reflections through the centre, not new products.
    let (x2, y2) = (2.0 * cx - x0, 2.0 * cy - y0);
    let (x3, y3) = (2.0 * cx - x1, 2.0 * cy - y1);
    let min_x = x0.min(x1).min(x2).min(x3);
    let max_x = x0.max(x1).max(x2).max(x3);
    let min_y = y0.min(y1).min(y2).min(y3);
    let max_y = y0.max(y1).max(y2).max(y3);
    ((max_x - min_x).round() as usize, (max_y - min_y).round() as usize)
}

/// the engine `cvGetMatrixReframe`: the homography, in display convention, of a rotation by `angle`
/// degrees about the centre of the `w` x `h` window whose top-left corner is (`x`, `y`).
///
/// The matrix is `((S * R) * S2)^-1`, `R` being OpenCV `getRotationMatrix2D((0,0), angle, 1)` -
/// `[cos, sin, 0; -sin, cos, 0]` - `S` the shift to the centre of the window and `S2` the shift
/// that brings its top-left corner back to the origin. `Mat::inv()`, which defaults to
/// `DECOMP_LU`, inverts the product; [`solve3x3`] is the same LU solve against the identity.
pub fn matrix_reframe(x: f64, y: f64, w: usize, h: usize, angle: f64) -> [f64; 9] {
    let mut s = IDENTITY;
    s[2] = x + w as f64 * 0.5;
    s[5] = y + h as f64 * 0.5;
    let mut s2 = IDENTITY;
    s2[2] = -(w as f64 * 0.5);
    s2[5] = -(h as f64 * 0.5);
    let radians = angle * std::f64::consts::PI / 180.0;
    let (alpha, beta) = (radians.cos(), radians.sin());
    let mut rot = IDENTITY;
    rot[0] = alpha;
    rot[1] = beta;
    rot[3] = -beta;
    rot[4] = alpha;
    let m = gemm33(&gemm33(&s, &rot), &s2);
    solve3x3(&m, &IDENTITY)
}

/// the engine `cvdisplay2ocv`: `T(-0.5, -0.5) * H * T(0.5, 0.5)`, the half-pixel shift that turns a
/// homography written in display convention into the pixel convention of `warpPerspective`.
pub fn display_to_ocv(h: &[f64; 9]) -> [f64; 9] {
    let mut s1 = IDENTITY;
    s1[2] = 0.5;
    s1[5] = 0.5;
    gemm33(&solve3x3(&s1, h), &s1)
}

/// the engine static `GetMatrixReframe` (`src/algos/geometry.c`): the target size and the homography
/// of `verbose_rotate_image`. Cropped, the frame keeps the size of `area` (the default, and the
/// only case with a selection); otherwise it grows to the bounding box of the rotated image
/// ([`bounding_rect_size`] on the whole frame) and is recentred on the source, the offsets being
/// the halves of integer differences.
pub fn reframe(image_w: usize, image_h: usize, area: (usize, usize, usize, usize), angle: f64, cropped: bool) -> (usize, usize, [f64; 9]) {
    let (x, y, w, h) = area;
    let (mut target_w, mut target_h) = (w, h);
    let (mut orig_x, mut orig_y) = (x as f64, y as f64);
    if !cropped {
        let (center_x, center_y) = (orig_x + target_w as f64 * 0.5, orig_y + target_h as f64 * 0.5);
        (target_w, target_h) = bounding_rect_size(image_w, image_h, center_x, center_y, angle);
        orig_x = (image_w as i64 - target_w as i64) as f64 * 0.5;
        orig_y = (image_h as i64 - target_h as i64) as f64 * 0.5;
    }
    let homography = matrix_reframe(orig_x, orig_y, target_w, target_h, angle);
    (target_w, target_h, homography)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corners of a square rotated by 45 degrees span sqrt(2) times its side: 141 for 100.
    #[test]
    fn a_square_rotated_by_45_degrees_spans_its_diagonal() {
        let (w, h) = bounding_rect_size(100, 100, 50.0, 50.0, 45.0);
        assert_eq!((w, h), (141, 141));
    }

    /// A quarter turn of a 4x2 frame gives a 2x4 bounding box.
    #[test]
    fn a_quarter_turn_swaps_the_extents() {
        let (w, h) = bounding_rect_size(4, 2, 2.0, 1.0, 90.0);
        assert_eq!((w, h), (2, 4));
    }

    /// Cropped reframing keeps the size of the window and rotates about its centre: the centre
    /// of the source is the fixed point of the transform.
    #[test]
    fn the_centre_of_the_window_is_the_fixed_point() {
        let (tw, th, m) = reframe(64, 32, (0, 0, 64, 32), 37.0, true);
        assert_eq!((tw, th), (64, 32));
        let (cx, cy) = (32.0, 16.0);
        let w = m[6] * cx + m[7] * cy + m[8];
        let x = (m[0] * cx + m[1] * cy + m[2]) / w;
        let y = (m[3] * cx + m[4] * cy + m[5]) / w;
        assert!((x - cx).abs() < 1e-9, "x {x}");
        assert!((y - cy).abs() < 1e-9, "y {y}");
    }

    /// `cvdisplay2ocv` leaves the identity alone: the two half-pixel shifts cancel out.
    #[test]
    fn the_display_shift_cancels_on_the_identity() {
        let m = display_to_ocv(&IDENTITY);
        for (a, b) in m.iter().zip(&IDENTITY) {
            assert!((a - b).abs() < 1e-15, "{a} != {b}");
        }
    }

    /// Uncropped reframing of a square by 45 degrees: the bounding box (and not the source size)
    /// is what the caller must allocate.
    #[test]
    fn uncropped_reframing_grows_the_frame() {
        let (tw, th, _) = reframe(100, 100, (0, 0, 100, 100), 45.0, false);
        assert_eq!((tw, th), (141, 141));
    }
}
