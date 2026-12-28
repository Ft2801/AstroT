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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The rectangle of an image that holds data on every side: the frame of a stack whose
//! registered frames did not all cover the canvas (maximized framing, field rotation, a mosaic)
//! has empty borders, zero or not a number. The empty pixels connected to the edge of the frame
//! are the borders; the largest axis-aligned rectangle without any of them is what is kept.
//! Empty pixels inside the data (a clipped sample, a dead column) touch no edge and never shrink
//! the rectangle.

use astrot_core::{Image, Rect};

/// A pixel with no data: every channel zero or not finite.
fn empty_mask(img: &Image) -> Vec<bool> {
    let (w, h) = (img.width(), img.height());
    let planes: Vec<&[f32]> = img.planes().collect();
    let rows = crate::par::collect(h, |y| {
        (0..w).map(|x| planes.iter().all(|p| p[y * w + x] == 0.0 || !p[y * w + x].is_finite())).collect::<Vec<bool>>()
    });
    rows.concat()
}

/// The empty pixels reached from the edge of the frame through empty neighbours (4-connected).
fn border_region(empty: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut outside = vec![false; w * h];
    let mut stack = Vec::new();
    let seed = |i: usize, outside: &mut [bool], stack: &mut Vec<usize>| {
        if empty[i] && !outside[i] {
            outside[i] = true;
            stack.push(i);
        }
    };
    for x in 0..w {
        seed(x, &mut outside, &mut stack);
        seed((h - 1) * w + x, &mut outside, &mut stack);
    }
    for y in 0..h {
        seed(y * w, &mut outside, &mut stack);
        seed(y * w + w - 1, &mut outside, &mut stack);
    }
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        if x > 0 {
            seed(i - 1, &mut outside, &mut stack);
        }
        if x + 1 < w {
            seed(i + 1, &mut outside, &mut stack);
        }
        if y > 0 {
            seed(i - w, &mut outside, &mut stack);
        }
        if y + 1 < h {
            seed(i + w, &mut outside, &mut stack);
        }
    }
    outside
}

/// The largest rectangle of `inside` pixels: the histogram of the run of inside pixels above
/// every column, row after row, and the largest rectangle under each histogram (a stack of
/// increasing bars). The first of several equal rectangles is kept.
pub(crate) fn largest_rectangle(inside: impl Fn(usize) -> bool, w: usize, h: usize) -> Option<Rect> {
    let mut heights = vec![0usize; w];
    let mut best: Option<(usize, Rect)> = None;
    let mut stack: Vec<usize> = Vec::with_capacity(w + 1);
    for y in 0..h {
        for (x, hx) in heights.iter_mut().enumerate() {
            *hx = if inside(y * w + x) { *hx + 1 } else { 0 };
        }
        stack.clear();
        for x in 0..=w {
            let cur = if x < w { heights[x] } else { 0 };
            while let Some(&top) = stack.last() {
                if heights[top] < cur {
                    break;
                }
                stack.pop();
                let bar = heights[top];
                let left = stack.last().map_or(0, |&l| l + 1);
                let area = bar * (x - left);
                if bar > 0 && best.as_ref().is_none_or(|(a, _)| area > *a) {
                    best = Some((area, Rect::new(left, y + 1 - bar, x - left, bar)));
                }
            }
            stack.push(x);
        }
    }
    best.map(|(_, r)| r)
}

/// The rectangle to keep, in the rows as stored (row 0 first), `margin` pixels inside the data on
/// every side. `None` when the frame has no empty border (nothing to crop) or no data at all, or
/// when the margin leaves nothing.
pub fn covered_rect(img: &Image, margin: usize) -> Option<Rect> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let empty = empty_mask(img);
    let outside = border_region(&empty, w, h);
    if !outside.iter().any(|&o| o) {
        return None;
    }
    let r = largest_rectangle(|i| !outside[i], w, h)?;
    if r.width <= 2 * margin || r.height <= 2 * margin {
        return None;
    }
    Some(Rect::new(r.x + margin, r.y + margin, r.width - 2 * margin, r.height - 2 * margin))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize, data: impl Fn(usize, usize) -> bool) -> Image {
        let mut v = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                if data(x, y) {
                    v[y * w + x] = 0.25 + (x * 7 + y * 3) as f32 * 1e-4;
                }
            }
        }
        Image::from_planar(w, h, 1, v).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_shifted_frame_keeps_its_covered_part() {
        // data from column 5 to 39 and rows 3 to 26, empty borders around
        let img = frame(40, 30, |x, y| x >= 5 && (3..=26).contains(&y));
        let r = covered_rect(&img, 0).unwrap_or_else(|| panic!("a rectangle"));
        assert_eq!((r.x, r.y, r.width, r.height), (5, 3, 35, 24));
        let r = covered_rect(&img, 2).unwrap_or_else(|| panic!("a rectangle"));
        assert_eq!((r.x, r.y, r.width, r.height), (7, 5, 31, 20));
    }

    #[test]
    fn holes_inside_the_data_do_not_shrink_the_rectangle() {
        let img =
            frame(50, 40, |x, y| (4..46).contains(&x) && (2..38).contains(&y) && !(x == 20 && (10..30).contains(&y)) && (x, y) != (30, 5));
        let r = covered_rect(&img, 0).unwrap_or_else(|| panic!("a rectangle"));
        assert_eq!((r.x, r.y, r.width, r.height), (4, 2, 42, 36));
    }

    #[test]
    fn a_turned_frame_gives_the_largest_upright_rectangle() {
        // a square turned by 30 degrees in the middle of the canvas
        let (w, h, c, a) = (120usize, 120usize, 60.0f64, 30f64.to_radians());
        let img = frame(w, h, |x, y| {
            let (dx, dy) = (x as f64 + 0.5 - c, y as f64 + 0.5 - c);
            let (u, v) = (dx * a.cos() + dy * a.sin(), -dx * a.sin() + dy * a.cos());
            u.abs() < 40.0 && v.abs() < 40.0
        });
        let r = covered_rect(&img, 0).unwrap_or_else(|| panic!("a rectangle"));
        // every pixel of the rectangle holds data, and it is close to the inscribed square
        for y in r.y..r.y + r.height {
            for x in r.x..r.x + r.width {
                assert!(img.get(x, y, 0).is_some_and(|v| v > 0.0), "empty pixel {x},{y} in {r:?}");
            }
        }
        let side = 80.0 / (a.cos() + a.sin());
        assert!((r.width as f64 - side).abs() < 4.0 && (r.height as f64 - side).abs() < 4.0, "{r:?} vs {side}");
    }

    #[test]
    fn an_l_shaped_mosaic_keeps_its_larger_arm() {
        let img = frame(60, 60, |x, y| (x < 50 && y < 20) || (x < 20 && y < 50));
        let r = covered_rect(&img, 0).unwrap_or_else(|| panic!("a rectangle"));
        assert_eq!((r.x, r.y, r.width, r.height), (0, 0, 50, 20));
    }

    #[test]
    fn a_full_or_an_empty_frame_has_nothing_to_crop() {
        assert!(covered_rect(&frame(10, 8, |_, _| true), 0).is_none());
        assert!(covered_rect(&frame(10, 8, |_, _| false), 0).is_none());
        assert!(covered_rect(&frame(10, 8, |x, _| x > 2), 5).is_none());
    }

    #[test]
    fn a_pixel_is_empty_only_when_every_channel_is() {
        let mut v = vec![0.5f32; 3 * 20 * 10];
        for y in 0..10 {
            for x in 0..4 {
                v[y * 20 + x] = 0.0; // red only: still data
                for c in 0..3 {
                    v[c * 200 + y * 20 + x + 16] = f32::NAN;
                }
            }
        }
        let img = Image::from_planar(20, 10, 3, v).unwrap_or_else(|e| panic!("{e}"));
        let r = covered_rect(&img, 0).unwrap_or_else(|| panic!("a rectangle"));
        assert_eq!((r.x, r.y, r.width, r.height), (0, 0, 16, 10));
    }
}
