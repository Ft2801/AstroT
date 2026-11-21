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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

//! `cv::HoughLinesP` of OpenCV 4.5.3, the probabilistic Hough transform behind the satellite
//! streak detection of the engine (`opencv/tracks.cpp` calls it on the thresholded frame).
//!
//! The accumulator, the random order of the seed points (`cv::RNG` seeded with `(uint64)-1`),
//! the fixed point walk along the found direction and the `max_gap` tolerance are reproduced as
//! they are written in `modules/imgproc/src/hough.cpp`, so a frame gives the same segments in the
//! same order. What OpenCV does not specify but the C code relies on is kept too: the accumulator
//! is decremented only for the segments that pass the length test, and a pixel that belongs to a
//! segment is taken out of the mask so that no two segments share it.
//!
//! Provenance (Apache-2.0, compatible with the GPL-3.0-or-later of AstroT): OpenCV 4.5.3
//! `modules/imgproc/src/hough.cpp`, `HoughLinesProbabilistic` and `HoughLinesP`.

use crate::ocv::cv_round;
use crate::rng::Rng;

/// `shift` of the fixed point arithmetic of the walk along a line.
const SHIFT: i32 = 16;

/// `HoughLinesP(image, lines, rho, theta, threshold, minLineLength, maxGap)` for a single channel
/// eight-bit image held row major, row 0 on top as OpenCV holds it.
///
/// `threshold` is the number of votes a pixel needs to start a segment, `min_line_length` is the
/// smallest extent, in pixels, that makes the walk a segment and `max_gap` is how many pixels
/// without a vote the walk may cross before it stops. The segments come back as
/// `[x1, y1, x2, y2]`.
#[allow(clippy::too_many_arguments)]
pub fn hough_lines_p(
    binary: &[u8],
    width: usize,
    height: usize,
    rho: f64,
    theta: f64,
    threshold: i32,
    min_line_length: i32,
    max_gap: i32,
) -> Vec<[i32; 4]> {
    let mut lines = Vec::new();
    if width == 0 || height == 0 || binary.len() < width * height || rho <= 0.0 || theta <= 0.0 {
        return lines;
    }
    let irho = (1.0 / rho) as f32;
    let numangle = cv_round(std::f64::consts::PI / theta).max(1) as usize;
    let numrho = cv_round((((width + height) * 2 + 1) as f64) / rho).max(1) as usize;

    let mut accum = vec![0i32; numangle * numrho];
    let mut trigtab = vec![0f32; numangle * 2];
    for n in 0..numangle {
        let angle = n as f64 * theta;
        trigtab[n * 2] = (angle.cos() * f64::from(irho)) as f32;
        trigtab[n * 2 + 1] = (angle.sin() * f64::from(irho)) as f32;
    }

    // stage 1: the points to vote from, in image order, and the mask the walk erases.
    let mut mask = vec![0u8; width * height];
    let mut nzloc: Vec<(usize, usize)> = Vec::new();
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width {
                if binary[y * width + x] != 0 {
                    mask[y * width + x] = 1;
                    nzloc.push((x, y));
                }
            }
        }
    });

    let mut rng = Rng::new(u64::MAX);
    let mut count = nzloc.len() as i32;
    while count > 0 {
        if let Some(line) = extract_line(
            &mut accum,
            &mut mask,
            &mut nzloc,
            count,
            &trigtab,
            numangle,
            numrho,
            width,
            height,
            threshold,
            min_line_length,
            max_gap,
            &mut rng,
        ) {
            lines.push(line);
        }
        count -= 1;
    }
    lines
}

/// One pass of the `for( ; count > 0; count-- )` loop of `HoughLinesProbabilistic`: the seed
/// point at a random position of the still possible ones, the line it votes the most for and the
/// two walks that measure the segment. `None` when the seed brought no segment.
#[allow(clippy::too_many_arguments)]
fn extract_line(
    accum: &mut [i32],
    mask: &mut [u8],
    nzloc: &mut [(usize, usize)],
    count: i32,
    trigtab: &[f32],
    numangle: usize,
    numrho: usize,
    width: usize,
    height: usize,
    threshold: i32,
    min_line_length: i32,
    max_gap: i32,
    rng: &mut Rng,
) -> Option<[i32; 4]> {
    let idx = rng.uniform(0, count) as usize;
    let (j, i) = nzloc[idx];
    let mut max_val = threshold - 1;
    let mut max_n = 0usize;
    // "remove" the point by overriding it with the last one of the list.
    nzloc[idx] = nzloc[(count - 1) as usize];
    if mask[i * width + j] == 0 {
        return None;
    }

    for n in 0..numangle {
        let r = cv_round(f64::from((j as f32) * trigtab[n * 2] + (i as f32) * trigtab[n * 2 + 1])) + (numrho as i32 - 1) / 2;
        let slot = accum.get_mut(n * numrho + r as usize)?;
        *slot += 1;
        let v = *slot;
        if max_val < v {
            max_val = v;
            max_n = n;
        }
    }
    if max_val < threshold {
        return None;
    }

    // the direction of the line through the seed point.
    let a = -trigtab[max_n * 2 + 1];
    let b = trigtab[max_n * 2];
    let (xflag, dx0, dy0);
    let mut x0 = j as i32;
    let mut y0 = i as i32;
    if a.abs() > b.abs() {
        xflag = true;
        dx0 = if a > 0.0 { 1 } else { -1 };
        dy0 = cv_round(f64::from(b * ((1i32 << SHIFT) as f32)) / f64::from(a).abs());
        y0 = (y0 << SHIFT) + (1 << (SHIFT - 1));
    } else {
        xflag = false;
        dy0 = if b > 0.0 { 1 } else { -1 };
        dx0 = cv_round(f64::from(a * ((1i32 << SHIFT) as f32)) / f64::from(b).abs());
        x0 = (x0 << SHIFT) + (1 << (SHIFT - 1));
    }

    // the two walks, one per direction: the last pixel that votes on each side.
    let mut line_end = [(j as i32, i as i32); 2];
    for (k, end) in line_end.iter_mut().enumerate() {
        let mut gap = 0;
        let mut x = x0;
        let mut y = y0;
        let mut dx = dx0;
        let mut dy = dy0;
        if k > 0 {
            dx = -dx;
            dy = -dy;
        }
        loop {
            let (j1, i1) = if xflag { (x, y >> SHIFT) } else { (x >> SHIFT, y) };
            if j1 < 0 || j1 >= width as i32 || i1 < 0 || i1 >= height as i32 {
                break;
            }
            if mask[i1 as usize * width + j1 as usize] != 0 {
                gap = 0;
                *end = (j1, i1);
            } else {
                gap += 1;
                if gap > max_gap {
                    break;
                }
            }
            x += dx;
            y += dy;
        }
    }

    let good_line = (line_end[1].0 - line_end[0].0).abs() >= min_line_length || (line_end[1].1 - line_end[0].1).abs() >= min_line_length;

    // second walk: the pixels of the segment leave the mask, and when the segment is long enough
    // its votes leave the accumulator too.
    for (k, end) in line_end.iter().enumerate() {
        let mut x = x0;
        let mut y = y0;
        let mut dx = dx0;
        let mut dy = dy0;
        if k > 0 {
            dx = -dx;
            dy = -dy;
        }
        loop {
            let (j1, i1) = if xflag { (x, y >> SHIFT) } else { (x >> SHIFT, y) };
            let slot = match (j1 >= 0 && j1 < width as i32 && i1 >= 0 && i1 < height as i32).then(|| i1 as usize * width + j1 as usize) {
                Some(s) => s,
                None => break,
            };
            if mask[slot] != 0 {
                if good_line {
                    for n in 0..numangle {
                        let r =
                            cv_round(f64::from((j1 as f32) * trigtab[n * 2] + (i1 as f32) * trigtab[n * 2 + 1])) + (numrho as i32 - 1) / 2;
                        if let Some(cell) = accum.get_mut(n * numrho + r as usize) {
                            *cell -= 1;
                        }
                    }
                }
                mask[slot] = 0;
            }
            if i1 == end.1 && j1 == end.0 {
                break;
            }
            x += dx;
            y += dy;
        }
    }

    good_line.then(|| [line_end[0].0, line_end[0].1, line_end[1].0, line_end[1].1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(mask: &mut [u8], w: usize, x0: i32, y0: i32, x1: i32, y1: i32) {
        // Bresenham, enough to build the fixtures.
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            mask[y as usize * w + x as usize] = 255;
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// A horizontal line of a hundred and twenty pixels comes back as one segment that long.
    #[test]
    fn a_straight_line_is_one_segment() {
        let (w, h) = (200, 200);
        let mut m = vec![0u8; w * h];
        draw(&mut m, w, 40, 100, 159, 100);
        let lines = hough_lines_p(&m, w, h, 1.0, std::f64::consts::PI / 540.0, 50, 50, 20);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let l = lines[0];
        assert_eq!(l[1], 100);
        assert_eq!(l[3], 100);
        assert_eq!((l[0].min(l[2]), l[0].max(l[2])), (40, 159));
    }

    /// A segment shorter than the requested length is not reported, and neither is a frame with
    /// nothing above the threshold.
    #[test]
    fn short_segments_and_empty_frames_are_refused() {
        let (w, h) = (200, 200);
        let mut m = vec![0u8; w * h];
        draw(&mut m, w, 40, 100, 60, 100);
        assert!(hough_lines_p(&m, w, h, 1.0, std::f64::consts::PI / 540.0, 40, 50, 20).is_empty());
        let empty = vec![0u8; w * h];
        assert!(hough_lines_p(&empty, w, h, 1.0, std::f64::consts::PI / 540.0, 1, 1, 1).is_empty());
    }

    /// Two crossing lines are two segments, and the second one does not reuse the pixels of the
    /// first: the mask is cleared as the walk goes.
    #[test]
    fn two_lines_give_two_segments_that_do_not_share_pixels() {
        let (w, h) = (300, 300);
        let mut m = vec![0u8; w * h];
        draw(&mut m, w, 30, 60, 269, 60);
        draw(&mut m, w, 30, 240, 269, 240);
        let lines = hough_lines_p(&m, w, h, 1.0, std::f64::consts::PI / 540.0, 60, 60, 20);
        assert_eq!(lines.len(), 2, "{lines:?}");
        let rows: Vec<i32> = lines.iter().map(|l| l[1]).collect();
        assert!(rows.contains(&60) && rows.contains(&240), "{lines:?}");
    }

    /// The random seed is the one of OpenCV, so the same frame always gives the same segments.
    #[test]
    fn the_result_is_deterministic() {
        let (w, h) = (120, 120);
        let mut m = vec![0u8; w * h];
        draw(&mut m, w, 10, 30, 109, 33);
        draw(&mut m, w, 12, 90, 100, 87);
        let a = hough_lines_p(&m, w, h, 1.0, std::f64::consts::PI / 540.0, 40, 40, 20);
        let b = hough_lines_p(&m, w, h, 1.0, std::f64::consts::PI / 540.0, 40, 40, 20);
        assert_eq!(a, b);
        assert_eq!(a.len(), 2, "{a:?}");
    }
}
