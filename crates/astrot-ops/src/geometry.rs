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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

use crate::cvresize::{CvDepth, CvInterp, cv_resize};
use astrot_core::{Error, Image, Rect, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Crop to a rectangle (the reference frame).
pub fn crop(img: &Image, r: Rect) -> Result<Image> {
    img.sub_image(r)
}

/// Flip top <-> bottom (the engine `mirrorx`: mirror about the horizontal axis).
pub fn mirror_x(img: &mut Image) {
    let w = img.width();
    let h = img.height();
    if w == 0 {
        return;
    }
    for plane in img.planes_mut() {
        // row y and row h-1-y trade places, the pairs on every core; an odd middle row stays
        let half = h / 2;
        let (top, rest) = plane.split_at_mut(half * w);
        let bottom = &mut rest[(h - 2 * half) * w..];
        top.par_chunks_mut(w).zip(bottom.par_chunks_mut(w).rev()).for_each(|(a, b)| a.swap_with_slice(b));
    }
}

/// Flip left <-> right (the engine `mirrory`: mirror about the vertical axis).
pub fn mirror_y(img: &mut Image) {
    let w = img.width();
    for plane in img.planes_mut() {
        crate::parx::chunks_exact_mut(&mut (plane)[..], w, |row| {
            row.reverse();
        });
    }
}

/// Rotate 180°.
pub fn rotate180(img: &mut Image) {
    for plane in img.planes_mut() {
        // the reversal of the plane, its two halves swapped on every core
        let half = plane.len() / 2;
        let (a, rest) = plane.split_at_mut(half);
        let skip = rest.len() - half;
        let b = &mut rest[skip..];
        a.par_chunks_mut(1 << 14).zip(b.par_rchunks_mut(1 << 14)).for_each(|(x, y)| {
            for (p, q) in x.iter_mut().zip(y.iter_mut().rev()) {
                std::mem::swap(p, q);
            }
        });
    }
}

fn rotate90(img: &Image, clockwise: bool) -> Result<Image> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let np = w * h;
    let mut out = vec![0.0f32; np * c];
    for (ch, plane) in img.planes().enumerate() {
        let dst = &mut out[ch * np..(ch + 1) * np];
        // New image is h wide, w tall.
        crate::parx::chunks_mut_enum(dst, h.max(1), |ny, row| {
            if clockwise {
                let x = ny;
                for nx in 0..h {
                    let y = h - 1 - nx;
                    row[nx] = plane[y * w + x];
                }
            } else {
                let x = w - 1 - ny;
                for nx in 0..h {
                    row[nx] = plane[nx * w + x];
                }
            }
        });
    }
    img.with_data(h, w, c, out)
}

/// Rotate 90° clockwise as seen in the reference viewer (top-down display).
pub fn rotate90_cw(img: &Image) -> Result<Image> {
    rotate90(img, true)
}

/// Rotate 90° counter-clockwise as seen in the reference viewer.
pub fn rotate90_ccw(img: &Image) -> Result<Image> {
    rotate90(img, false)
}

/// `ImageBuffer::crop` (src/ImageBuffer.cpp): the rectangle is clamped to the image
/// instead of being refused, and a rectangle with no area leaves the image alone.
pub fn crop_clamped(img: &Image, left: i64, top: i64, width: i64, height: i64) -> Result<Image> {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (mut x, mut y, mut rw, mut rh) = (left, top, width, height);
    if x < 0 {
        rw += x;
        x = 0;
    }
    if y < 0 {
        rh += y;
        y = 0;
    }
    if x + rw > w {
        rw = w - x;
    }
    if y + rh > h {
        rh = h - y;
    }
    if rw <= 0 || rh <= 0 {
        return Ok(img.clone());
    }
    img.sub_image(Rect::new(x as usize, y as usize, rw as usize, rh as usize))
}

/// `ImageBuffer::rotate` (src/ImageBuffer.cpp): an arbitrary rotation in single precision
/// with bilinear interpolation. The angle is clockwise in the reference frame (the sign is flipped
/// before the trigonometric functions), the result is framed by the bounding box of the four
/// rotated corners, and the samples that fall outside the source, or on its last row and
/// column, stay at zero. Angles below a tenth of a degree leave the image alone.
pub fn rotate_bilinear(img: &Image, angle_degrees: f32) -> Result<Image> {
    // A quarter turn takes pixels onto pixels.
    if angle_degrees % 90.0 == 0.0 {
        return match (angle_degrees / 90.0).rem_euclid(4.0) as u8 {
            0 => Ok(img.clone()),
            1 => rotate90_ccw(img),
            2 => {
                let mut out = img.clone();
                rotate180(&mut out);
                Ok(out)
            }
            _ => rotate90_cw(img),
        };
    }
    if angle_degrees.abs() < 0.1 {
        return Ok(img.clone());
    }
    let (w, h, c) = (img.width(), img.height(), img.channels());
    // The reference's own constant (`3.14159265f` in src/ImageBuffer.cpp), whose nearest float is pi.
    let theta = -angle_degrees * std::f32::consts::PI / 180.0_f32;
    let (cos_t, sin_t) = (theta.cos(), theta.sin());
    let fw = w as f32;
    let fh = h as f32;
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for (x, y) in [(0.0_f32, 0.0_f32), (fw, 0.0), (0.0, fh), (fw, fh)] {
        let (rx, ry) = (x * cos_t - y * sin_t, x * sin_t + y * cos_t);
        min_x = min_x.min(rx);
        max_x = max_x.max(rx);
        min_y = min_y.min(ry);
        max_y = max_y.max(ry);
    }
    let (nw, nh) = ((max_x - min_x).ceil() as i64, (max_y - min_y).ceil() as i64);
    if nw < 1 || nh < 1 {
        return Err(Error::param("angle", "the rotated image has no area"));
    }
    let (nw, nh) = (nw as usize, nh as usize);
    // The centres are halves of integer sizes, and the inverse rotation is taken with the
    // trigonometric functions of the opposite angle, exactly as the upstream loop does.
    let (center_x, center_y) = (fw / 2.0_f32, fh / 2.0_f32);
    let (new_center_x, new_center_y) = (nw as f32 / 2.0_f32, nh as f32 / 2.0_f32);
    let (cos_i, sin_i) = ((-theta).cos(), (-theta).sin());
    let limit_x = (w - 1) as f32;
    let limit_y = (h - 1) as f32;
    let planes: Vec<&[f32]> = img.planes().collect();
    let np = nw * nh;
    let mut out = vec![0.0_f32; np * c];
    for (ch, plane) in planes.iter().enumerate() {
        let dst = &mut out[ch * np..(ch + 1) * np];
        crate::parx::chunks_mut_enum(dst, nw, |y, drow| {
            let dy = y as f32 - new_center_y;
            for x in 0..nw {
                let dx = x as f32 - new_center_x;
                let src_x = dx * cos_i - dy * sin_i + center_x;
                let src_y = dx * sin_i + dy * cos_i + center_y;
                if !(src_x >= 0.0 && src_x < limit_x && src_y >= 0.0 && src_y < limit_y) {
                    continue;
                }
                let (px, py) = (src_x as usize, src_y as usize);
                let (fx, fy) = (src_x - px as f32, src_y - py as f32);
                let i00 = py * w + px;
                let (i01, i10, i11) = (i00 + 1, i00 + w, i00 + w + 1);
                let (v00, v01, v10, v11) = (plane[i00], plane[i01], plane[i10], plane[i11]);
                let top = v00 * (1.0_f32 - fx) + v01 * fx;
                let bot = v10 * (1.0_f32 - fx) + v11 * fx;
                drow[x] = top * (1.0_f32 - fy) + bot * fy;
            }
        });
    }
    img.with_data(nw, nh, c, out)
}

/// The crop `(cx, cy, w, h, angle)` in whole pixels: the size is the one of the result, and a
/// rectangle that is not turned, or by quarters, lies on the pixels, which are copied as they are.
pub fn whole_crop(cx: f64, cy: f64, crop_w: f64, crop_h: f64, angle_degrees: f64) -> (f64, f64, f64, f64, f64) {
    let (w, h) = (crop_w.round(), crop_h.round());
    let angle = if angle_degrees.abs() < 1e-3 { 0.0 } else { angle_degrees };
    if angle % 90.0 != 0.0 {
        return (cx, cy, w, h, angle);
    }
    let (across, down) = if angle % 180.0 == 0.0 { (w, h) } else { (h, w) };
    ((cx - across / 2.0).round() + across / 2.0, (cy - down / 2.0).round() + down / 2.0, w, h, angle)
}

/// A crop of `width` x `height` pixels centred on `(cx, cy)` and turned by `angle_degrees`: the
/// rectangle of the crop tool of the viewer (`ImageBuffer::cropRotated`, the same single
/// precision steps): the middle of each output pixel `(x, y)` maps back through `x + 1/2 - w/2`,
/// `y + 1/2 - h/2` and the rotation to `cx + dx cos - dy sin`, `cy + dx sin + dy cos`, the middle of
/// the pixel half a pixel before, sampled bilinearly; a sample whose
/// position falls outside `[0, w - 1] x [0, h - 1]` of the source is zero, one that falls on a pixel
/// is that pixel.
pub fn crop_rotated(img: &Image, cx: f64, cy: f64, crop_w: f64, crop_h: f64, angle_degrees: f64) -> Result<Image> {
    // `cropRotated(float cx, float cy, float w, float h, float angle)`: the size is a float, the
    // output takes its integer part and the half sizes keep the fraction
    let (fw, fh) = (crop_w as f32, crop_h as f32);
    if fw <= 1.0 || fh <= 1.0 {
        return Err(Error::param("width", "the crop has no area"));
    }
    let (width, height) = (fw as i32 as usize, fh as i32 as usize);
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let (cx, cy, angle) = (cx as f32, cy as f32, angle_degrees as f32);
    // `3.14159265f` of the reference is the nearest float to pi.
    let theta = angle * std::f32::consts::PI / 180.0;
    let (mut cos_t, mut sin_t) = (theta.cos(), theta.sin());
    if angle % 90.0 == 0.0 {
        (cos_t, sin_t) = (cos_t.round(), sin_t.round());
    }
    // from the middle of the pixels to their indices
    let (cx, cy) = (cx - 0.5, cy - 0.5);
    let (half_w, half_h) = (fw / 2.0 - 0.5, fh / 2.0 - 0.5);
    let (lim_x, lim_y) = ((w as i64 - 1) as f32, (h as i64 - 1) as f32);
    let planes: Vec<&[f32]> = img.planes().collect();
    let np = width * height;
    let mut out = vec![0.0_f32; np * c];
    for (ch, plane) in planes.iter().enumerate() {
        let dst = &mut out[ch * np..(ch + 1) * np];
        crate::parx::chunks_mut_enum(dst, width, |y, drow| {
            let dy = y as f32 - half_h;
            for x in 0..width {
                let dx = x as f32 - half_w;
                let src_x = cx + (dx * cos_t - dy * sin_t);
                let src_y = cy + (dx * sin_t + dy * cos_t);
                if !(src_x >= 0.0 && src_x <= lim_x && src_y >= 0.0 && src_y <= lim_y) {
                    continue;
                }
                let (px, py) = (src_x as usize, src_y as usize);
                let (fx, fy) = (src_x - px as f32, src_y - py as f32);
                let i00 = py * w + px;
                if fx == 0.0 && fy == 0.0 {
                    drow[x] = plane[i00];
                    continue;
                }
                let (right, below) = (usize::from(px + 1 < w), if py + 1 < h { w } else { 0 });
                let top = plane[i00] * (1.0 - fx) + plane[i00 + right] * fx;
                let bot = plane[i00 + below] * (1.0 - fx) + plane[i00 + below + right] * fx;
                drow[x] = top * (1.0 - fy) + bot * fy;
            }
        });
    }
    img.with_data(width, height, c, out)
}

/// Software binning by an integer factor (the engine `binxy`): mean by default, sum with `sum`.
/// Trailing rows/columns that do not fill a whole bin are dropped (the engine behaviour).
pub fn bin(img: &Image, factor: usize, sum: bool) -> Result<Image> {
    bin_impl(img, factor, sum, false)
}

/// The engine `fits_binning_ushort` on images held as 16-bit (`adu / 65535` samples): integer
/// sums, integer division for the mean, `truncate_to_WORD`.
pub fn bin_u16(img: &Image, factor: usize, sum: bool) -> Result<Image> {
    bin_impl(img, factor, sum, true)
}

/// The engine `fits_binning_float` / `fits_binning_ushort`: every `factor`x`factor` block is summed
/// column by column (x outer, y inner), in single precision for float data, then divided by
/// the number of samples for the mean.
fn bin_impl(img: &Image, factor: usize, sum: bool, ushort: bool) -> Result<Image> {
    if factor < 1 {
        return Err(Error::param("factor", "must be >= 1"));
    }
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let (nw, nh) = (w / factor, h / factor);
    if nw == 0 || nh == 0 {
        return Err(Error::param("factor", "larger than the image"));
    }
    let np = nw * nh;
    let mut out = vec![0.0f32; np * c];
    for (ch, plane) in img.planes().enumerate() {
        let dst = &mut out[ch * np..(ch + 1) * np];
        crate::parx::chunks_mut_enum(dst, nw, |by, drow| {
            let row = by * factor;
            for bx in 0..nw {
                let col = bx * factor;
                if ushort {
                    let mut tmp: i64 = 0;
                    let mut n: i64 = 0;
                    for i in 0..factor {
                        for j in 0..factor {
                            tmp += i64::from((f64::from(plane[i + col + (j + row) * w]) * 65535.0).round().clamp(0.0, 65535.0) as u16);
                            n += 1;
                        }
                    }
                    if !sum {
                        tmp /= n;
                    }
                    drow[bx] = tmp.clamp(0, 65535) as f32 / 65535.0;
                } else {
                    let mut acc = 0.0f32;
                    let mut n = 0i32;
                    for i in 0..factor {
                        for j in 0..factor {
                            acc += plane[i + col + (j + row) * w];
                            n += 1;
                        }
                    }
                    if !sum {
                        acc /= n as f32;
                    }
                    drow[bx] = acc;
                }
            }
        });
    }
    img.with_data(nw, nh, c, out)
}

/// Binning of a mosaic of 2x2 colour filters: each pixel merges the `factor`x`factor` nearest
/// samples of its own colour, so the frame is still a mosaic with the same pattern. `ushort` keeps
/// the integer arithmetic of [`bin_u16`]. The rows and columns that do not fill a whole group of
/// filters are dropped.
pub fn bin_mosaic(img: &Image, factor: usize, sum: bool, ushort: bool) -> Result<Image> {
    if factor < 1 {
        return Err(Error::param("factor", "must be >= 1"));
    }
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let step = 2 * factor;
    let (nw, nh) = (w / step * 2, h / step * 2);
    if nw == 0 || nh == 0 {
        return Err(Error::param("factor", "larger than the image"));
    }
    let np = nw * nh;
    let n = (factor * factor) as f64;
    let mut out = vec![0.0f32; np * c];
    for (ch, plane) in img.planes().enumerate() {
        let dst = &mut out[ch * np..(ch + 1) * np];
        crate::parx::chunks_mut_enum(dst, nw, |y, drow| {
            let row = y / 2 * step + y % 2;
            for (x, px) in drow.iter_mut().enumerate() {
                let col = x / 2 * step + x % 2;
                let mut acc = 0.0f64;
                for j in 0..factor {
                    for i in 0..factor {
                        let v = f64::from(plane[(row + 2 * j) * w + col + 2 * i]);
                        acc += if ushort { (v * 65535.0).round().clamp(0.0, 65535.0) } else { v };
                    }
                }
                if !sum {
                    acc /= n;
                }
                *px = if ushort { acc.trunc().min(65535.0) as f32 / 65535.0 } else { acc as f32 };
            }
        });
    }
    img.with_data(nw, nh, c, out)
}

/// `ImageBuffer::bin` (`src/ImageBuffer.cpp`): the mean of each `factor` x `factor` block,
/// the sum accumulated in double precision and scaled by the single-precision
/// `1/(factor * factor)`; the trailing rows and columns that do not fill a whole block are
/// dropped, and a factor below two leaves the image alone. the engine `binxy` differs: it divides the
/// sum of the block by the number of samples in the sample type itself.
pub fn bin_block(img: &Image, factor: usize) -> Result<Image> {
    if factor < 2 {
        return Ok(img.clone());
    }
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let (nw, nh) = (w / factor, h / factor);
    if nw == 0 || nh == 0 {
        return Ok(img.clone());
    }
    let scale = 1.0f32 / (factor * factor) as f32;
    let np = nw * nh;
    let mut out = vec![0.0f32; np * c];
    for (ch, plane) in img.planes().enumerate() {
        let dst = &mut out[ch * np..(ch + 1) * np];
        crate::parx::chunks_mut_enum(dst, nw, |by, drow| {
            for bx in 0..nw {
                let mut sum = 0.0f64;
                for dy in 0..factor {
                    for dx in 0..factor {
                        sum += f64::from(plane[(by * factor + dy) * w + bx * factor + dx]);
                    }
                }
                drow[bx] = (sum * f64::from(scale)) as f32;
            }
        });
    }
    img.with_data(nw, nh, c, out)
}

/// Resampling kernels (OpenCV `resize` semantics, as used by the engine and the reference).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Interpolation {
    // The windows name the kernels in lower case.
    #[serde(alias = "nearest", alias = "none")]
    Nearest,
    #[serde(alias = "bilinear", alias = "linear")]
    Bilinear,
    #[default]
    #[serde(alias = "bicubic", alias = "cubic")]
    Bicubic,
    /// Pixel-area averaging (exact for integer downscales).
    #[serde(alias = "area")]
    Area,
    /// OpenCV Lanczos4 (8x8 taps), the engine's default for `resample` and `rotate`.
    #[serde(alias = "lanczos4", alias = "lanczos")]
    Lanczos4,
}

impl Interpolation {
    /// Parse the engine's `-interp=` values (two-letter prefixes).
    pub fn parse(s: &str) -> Option<Self> {
        let l = s.to_ascii_lowercase();
        match l.get(..2) {
            Some("ne") | Some("no") => Some(Self::Nearest),
            Some("li") | Some("bi") => Some(Self::Bilinear),
            Some("cu") => Some(Self::Bicubic),
            Some("ar") => Some(Self::Area),
            Some("la") => Some(Self::Lanczos4),
            _ => None,
        }
    }
}

impl Interpolation {
    fn cv(self) -> CvInterp {
        match self {
            Self::Nearest => CvInterp::Nearest,
            Self::Bilinear => CvInterp::Linear,
            Self::Bicubic => CvInterp::Cubic,
            Self::Area => CvInterp::Area,
            Self::Lanczos4 => CvInterp::Lanczos4,
        }
    }
}

/// Resize to `nw`x`nh` exactly as the engine does for float images (`cvResizeGaussian` with
/// OpenCV 4.5.3 `resize`, see [`crate::cvresize`]). `clamp` (cubic and Lanczos4) applies
/// the engine's de-ringing: an area-resized guide replaces pixels where `out < 0.98 * guide`, the
/// mask being dilated with a 3x3 cross.
pub fn resample(img: &Image, nw: usize, nh: usize, interp: Interpolation, clamp: bool) -> Result<Image> {
    if nw == 0 || nh == 0 {
        return Err(Error::param("size", "target size must be > 0"));
    }
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let planes: Vec<&[f32]> = img.planes().collect();
    let res = cv_resize(&planes, w, h, nw, nh, interp.cv(), CvDepth::F32, clamp);
    img.with_data(nw, nh, c, crate::parx::concat(&res))
}

/// The same on `CV_16U` data, the path the engine takes for images it holds as 16-bit integers.
/// Samples are `adu / 65535` on input and output; the kernels see the integer values.
pub fn resample_u16(img: &Image, nw: usize, nh: usize, interp: Interpolation, clamp: bool) -> Result<Image> {
    if nw == 0 || nh == 0 {
        return Err(Error::param("size", "target size must be > 0"));
    }
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let adu: Vec<Vec<f32>> =
        img.planes().map(|p| crate::parx::map_collect(p, |&v| (f64::from(v) * 65535.0).round().clamp(0.0, 65535.0) as f32)).collect();
    let planes: Vec<&[f32]> = adu.iter().map(Vec::as_slice).collect();
    let res = cv_resize(&planes, w, h, nw, nh, interp.cv(), CvDepth::U16, clamp);
    img.with_data(nw, nh, c, crate::parx::map_collect(&crate::parx::concat(&res), |x| x / 65535.0))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn grid(w: usize, h: usize) -> Image {
        Image::from_planar(w, h, 1, (0..w * h).map(|v| v as f32).collect()).unwrap()
    }

    /// The flips worked out on every core move every sample where the plain loop puts it, for
    /// even and odd sizes and frames larger than one block.
    #[test]
    fn the_parallel_flips_are_the_plain_ones() {
        for (w, h, c) in [(1, 1, 1), (3, 2, 1), (5, 7, 3), (333, 201, 3), (1000, 77, 1)] {
            let img = Image::from_planar(w, h, c, (0..w * h * c).map(|v| v as f32).collect()).unwrap();
            let mut flipped = img.clone();
            mirror_x(&mut flipped);
            let mut turned = img.clone();
            rotate180(&mut turned);
            for (ch, (plane, (f, t))) in img.planes().zip(flipped.planes().zip(turned.planes())).enumerate() {
                for y in 0..h {
                    for x in 0..w {
                        assert_eq!(f[(h - 1 - y) * w + x], plane[y * w + x], "mirror {w}x{h} channel {ch}");
                        assert_eq!(t[(h - 1 - y) * w + (w - 1 - x)], plane[y * w + x], "rotate {w}x{h} channel {ch}");
                    }
                }
            }
        }
    }

    #[test]
    fn mirrors_and_rotations() {
        let mut a = grid(3, 2); // [0 1 2; 3 4 5]
        mirror_x(&mut a);
        assert_eq!(a.data(), &[3.0, 4.0, 5.0, 0.0, 1.0, 2.0]);
        let mut b = grid(3, 2);
        mirror_y(&mut b);
        assert_eq!(b.data(), &[2.0, 1.0, 0.0, 5.0, 4.0, 3.0]);
        let cw = rotate90_cw(&grid(3, 2)).unwrap(); // 2 wide, 3 tall: [3 0; 4 1; 5 2]
        assert_eq!((cw.width(), cw.height()), (2, 3));
        assert_eq!(cw.data(), &[3.0, 0.0, 4.0, 1.0, 5.0, 2.0]);
        let ccw = rotate90_ccw(&grid(3, 2)).unwrap(); // [2 5; 1 4; 0 3]
        assert_eq!(ccw.data(), &[2.0, 5.0, 1.0, 4.0, 0.0, 3.0]);
        let mut r = grid(3, 2);
        rotate180(&mut r);
        assert_eq!(r.data(), &[5.0, 4.0, 3.0, 2.0, 1.0, 0.0]);
        // four quarter turns are the identity
        let mut q = grid(4, 3);
        for _ in 0..4 {
            q = rotate90_cw(&q).unwrap();
        }
        assert_eq!(q, grid(4, 3));
    }

    #[test]
    fn binning_mean_and_sum() {
        let img = grid(5, 4);
        let m = bin(&img, 2, false).unwrap();
        assert_eq!((m.width(), m.height()), (2, 2));
        assert_eq!(m.data()[0], (0.0 + 1.0 + 5.0 + 6.0) / 4.0);
        let s = bin(&img, 2, true).unwrap();
        assert_eq!(s.data()[3], 12.0 + 13.0 + 17.0 + 18.0);
        assert!(bin(&img, 6, false).is_err());
    }

    #[test]
    fn resample_identity_and_constant() {
        let img = grid(6, 4);
        for interp in [Interpolation::Nearest, Interpolation::Bilinear, Interpolation::Bicubic, Interpolation::Area] {
            let same = resample(&img, 6, 4, interp, true).unwrap();
            let err = same.data().iter().zip(img.data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(err < 1e-4, "{interp:?} {err}");
            let k = Image::filled(7, 5, 1, 0.3).unwrap();
            let up = resample(&k, 13, 9, interp, false).unwrap();
            assert!(up.data().iter().all(|v| (v - 0.3).abs() < 1e-6), "{interp:?}");
        }
        let half = resample(&grid(4, 4), 2, 2, Interpolation::Area, false).unwrap();
        assert_eq!(half.data(), &[2.5, 4.5, 10.5, 12.5]);
    }
}

/// The anchor of `ResizeCanvasDialog`: the side of the frame that stays where it is while the
/// canvas grows or shrinks around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasAnchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl CanvasAnchor {
    /// The names of `_anchor_offsets`, plus the short forms of the dialog buttons.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "top-left" | "topleft" | "tl" => Some(Self::TopLeft),
            "top" | "t" => Some(Self::Top),
            "top-right" | "topright" | "tr" => Some(Self::TopRight),
            "left" | "l" => Some(Self::Left),
            "center" | "centre" | "c" => Some(Self::Center),
            "right" | "r" => Some(Self::Right),
            "bottom-left" | "bottomleft" | "bl" => Some(Self::BottomLeft),
            "bottom" | "b" => Some(Self::Bottom),
            "bottom-right" | "bottomright" | "br" => Some(Self::BottomRight),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::Top => "top",
            Self::TopRight => "top-right",
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
            Self::BottomLeft => "bottom-left",
            Self::Bottom => "bottom",
            Self::BottomRight => "bottom-right",
        }
    }
}

/// `_anchor_offsets`: where the source pixel (0, 0) lands in the new canvas, in rows and
/// columns of the displayed frame. A negative offset means the new canvas is a crop window.
pub fn anchor_offsets(old_w: usize, old_h: usize, new_w: usize, new_h: usize, anchor: CanvasAnchor) -> (i64, i64) {
    let dw = new_w as i64 - old_w as i64;
    let dh = new_h as i64 - old_h as i64;
    // `(new - old) // 2` of Python rounds down: -167 // 2 is -84, where `/` would give -83
    let (dw2, dh2) = (dw.div_euclid(2), dh.div_euclid(2));
    match anchor {
        CanvasAnchor::TopLeft => (0, 0),
        CanvasAnchor::Top => (dw2, 0),
        CanvasAnchor::TopRight => (dw, 0),
        CanvasAnchor::Left => (0, dh2),
        CanvasAnchor::Center => (dw2, dh2),
        CanvasAnchor::Right => (dw, dh2),
        CanvasAnchor::BottomLeft => (0, dh),
        CanvasAnchor::Bottom => (dw2, dh),
        CanvasAnchor::BottomRight => (dw, dh),
    }
}

/// `_apply_geom_resize_canvas_to_doc`: a new canvas of the requested size, the old frame
/// pasted at the offset of its anchor and the rest filled with `fill`. The rows of the frame
/// are the rows of the image as stored; a bottom-up image anchors on the side the viewer sees.
pub fn resize_canvas(img: &Image, new_w: usize, new_h: usize, anchor: CanvasAnchor, fill: f32) -> Result<Image> {
    if new_w == 0 || new_h == 0 {
        return Err(Error::param("resize_canvas", "Canvas size must be positive"));
    }
    let (old_w, old_h) = (img.width(), img.height());
    if old_w == new_w && old_h == new_h {
        return Ok(img.clone());
    }
    // The offsets are applied to the rows as they are stored: the anchor names follow the stored
    // order (the engine command turns them for a frame held bottom up).
    let (dx, dy) = anchor_offsets(old_w, old_h, new_w, new_h, anchor);
    resize_canvas_at(img, new_w, new_h, dx, dy, fill)
}

/// The canvas of `new_w` x `new_h` with the old frame placed at `(dx, dy)` (negative offsets crop
/// it), the rest filled with `fill`, the reference pixel of the world coordinates moved with it.
/// The padding of given widths on each side is `resize_canvas_at(img, w + l + r, h + t + b, l, t)`.
pub fn resize_canvas_at(img: &Image, new_w: usize, new_h: usize, dx: i64, dy: i64, fill: f32) -> Result<Image> {
    if new_w == 0 || new_h == 0 {
        return Err(Error::param("resize_canvas", "Canvas size must be positive"));
    }
    let (old_w, old_h) = (img.width(), img.height());
    let mut out = Image::filled(new_w, new_h, img.channels(), fill)?;
    out.meta = img.meta.clone();
    let src_x0 = (-dx).max(0) as usize;
    let src_y0 = (-dy).max(0) as usize;
    let dst_x0 = dx.max(0) as usize;
    let dst_y0 = dy.max(0) as usize;
    let copy_w = (old_w as i64 - src_x0 as i64).min(new_w as i64 - dst_x0 as i64).max(0) as usize;
    let copy_h = (old_h as i64 - src_y0 as i64).min(new_h as i64 - dst_y0 as i64).max(0) as usize;
    if copy_w > 0 && copy_h > 0 {
        let src_n = old_w * old_h;
        let src = img.data();
        // Every row of every plane is a copy of its own, on every core.
        crate::parx::chunks_mut_enum(out.data_mut(), new_w, |r, row| {
            let (c, y) = (r / new_h, r % new_h);
            if y >= dst_y0 && y < dst_y0 + copy_h {
                let sy = src_y0 + y - dst_y0;
                let from = c * src_n + sy * old_w + src_x0;
                row[dst_x0..dst_x0 + copy_w].copy_from_slice(&src[from..from + copy_w]);
            }
        });
    }
    // The world coordinates of the pixel grid move with the frame.
    if let Some(crpix1) = img.meta.card("CRPIX1").and_then(|c| c.value.as_f64()) {
        out.meta.set("CRPIX1", astrot_core::CardValue::Real(crpix1 + dx as f64), "Reference pixel axis 1");
    }
    if let Some(crpix2) = img.meta.card("CRPIX2").and_then(|c| c.value.as_f64()) {
        out.meta.set("CRPIX2", astrot_core::CardValue::Real(crpix2 + dy as f64), "Reference pixel axis 2");
    }
    Ok(out)
}

#[cfg(test)]
mod canvas_tests {
    use super::*;

    #[test]
    fn the_anchor_offsets_follow_the_dialog_table() {
        // Growing a 10x10 canvas to 20x14: the pinned side keeps its place.
        assert_eq!(anchor_offsets(10, 10, 20, 14, CanvasAnchor::TopLeft), (0, 0));
        assert_eq!(anchor_offsets(10, 10, 20, 14, CanvasAnchor::Center), (5, 2));
        assert_eq!(anchor_offsets(10, 10, 20, 14, CanvasAnchor::BottomRight), (10, 4));
        assert_eq!(anchor_offsets(10, 10, 20, 14, CanvasAnchor::Right), (10, 2));
        assert_eq!(anchor_offsets(10, 10, 20, 14, CanvasAnchor::Top), (5, 0));
        // Shrinking gives the negative offsets of a crop window.
        assert_eq!(anchor_offsets(20, 20, 10, 10, CanvasAnchor::Center), (-5, -5));
        assert_eq!(anchor_offsets(20, 20, 10, 10, CanvasAnchor::BottomRight), (-10, -10));
        assert_eq!(CanvasAnchor::parse("Bottom_Left"), Some(CanvasAnchor::BottomLeft));
        assert_eq!(CanvasAnchor::parse("centre"), Some(CanvasAnchor::Center));
        assert_eq!(CanvasAnchor::parse("nowhere"), None);
    }

    #[test]
    fn the_canvas_grows_and_crops_around_the_anchor() {
        let mut img = Image::new(6, 4, 1).expect("the frame");
        for y in 0..4 {
            for x in 0..6 {
                let _ = img.set(x, y, 0, (y * 6 + x) as f32);
            }
        }
        img.meta.display_top_down = true;
        img.meta.set("CRPIX1", astrot_core::CardValue::Real(3.0), "");
        img.meta.set("CRPIX2", astrot_core::CardValue::Real(4.0), "");
        // A larger canvas with the top left pinned keeps the frame where it was.
        let grown = resize_canvas(&img, 10, 6, CanvasAnchor::TopLeft, -1.0).expect("the growth");
        assert_eq!((grown.width(), grown.height()), (10, 6));
        assert_eq!(grown.get(0, 0, 0), Some(0.0));
        assert_eq!(grown.get(5, 3, 0), Some(23.0));
        assert_eq!(grown.get(9, 5, 0), Some(-1.0), "the new canvas is the fill value");
        // The centre anchor splits the new canvas on both sides.
        let centred = resize_canvas(&img, 10, 8, CanvasAnchor::Center, 0.0).expect("the growth");
        assert_eq!(centred.get(2, 2, 0), Some(0.0));
        assert_eq!(centred.get(7, 5, 0), Some(23.0));
        // A smaller canvas crops away from the anchor.
        let cropped = resize_canvas(&img, 3, 2, CanvasAnchor::BottomRight, 0.0).expect("the crop");
        assert_eq!(cropped.get(0, 0, 0), Some(15.0));
        assert_eq!(cropped.get(2, 1, 0), Some(23.0));
        // The reference pixel follows the frame.
        assert_eq!(grown.meta.card("CRPIX1").and_then(|c| c.value.as_f64()), Some(3.0));
        assert_eq!(centred.meta.card("CRPIX1").and_then(|c| c.value.as_f64()), Some(5.0));
        assert_eq!(centred.meta.card("CRPIX2").and_then(|c| c.value.as_f64()), Some(6.0));
        // The same size writes nothing new.
        let same = resize_canvas(&img, 6, 4, CanvasAnchor::TopLeft, 0.0).expect("the same frame");
        assert_eq!(same.data(), img.data());
        assert!(resize_canvas(&img, 0, 4, CanvasAnchor::TopLeft, 0.0).is_err());
    }
}

#[cfg(test)]
mod crop_rotated_tests {
    use super::*;

    #[test]
    fn a_turned_crop_samples_the_rotated_rectangle() {
        // a horizontal ramp: turned by 90 degrees the crop shows it along the other axis.
        let (w, h) = (64usize, 64usize);
        let data: Vec<f32> = (0..w * h).map(|i| (i % w) as f32).collect();
        let img = Image::from_planar(w, h, 1, data).unwrap();
        let out = crop_rotated(&img, 32.0, 32.0, 20.0, 20.0, 90.0).unwrap();
        let p = out.planes().next().unwrap();
        assert!(p[0] > 0.0 && (p[19 * 20] - p[0]).abs() > 10.0, "the ramp runs down the columns: {} {}", p[0], p[19 * 20]);
        assert!((p[0] - p[19]).abs() < 1.0, "and is flat along a row");
        let flat = crop_rotated(&img, 32.0, 32.0, 20.0, 20.0, 0.0).unwrap();
        assert_eq!((flat.width(), flat.height()), (20, 20));
    }

    /// Drawn by hand, a box lies between the pixels: without a turn the crop copies them all the
    /// same, up to the last row and column.
    #[test]
    fn a_crop_without_a_turn_copies_the_pixels() {
        let (w, h) = (30usize, 20usize);
        let data: Vec<f32> = (0..w * h).map(|i| 0.1 + ((i * 7919) % 101) as f32 / 200.0).collect();
        let img = Image::from_planar(w, h, 1, data).unwrap();
        for (drawn, [x, y, cw, ch]) in [
            ((15.37, 10.61, 10.5, 8.3), [10, 7, 11, 8]),
            ((15.0, 10.0, 30.0, 20.0), [0, 0, 30, 20]),
            ((24.9, 14.8, 10.2, 10.4), [20, 10, 10, 10]),
        ] {
            let (cx, cy, fw, fh, angle) = whole_crop(drawn.0, drawn.1, drawn.2, drawn.3, 0.0);
            let out = crop_rotated(&img, cx, cy, fw, fh, angle).unwrap();
            assert_eq!(out.data(), img.sub_image(Rect::new(x, y, cw, ch)).unwrap().data(), "{drawn:?}");
        }
        // the whole frame by quarters: turned pixel by pixel, none missing
        for (angle, cw, ch, turned) in [
            (90.0, 20.0, 30.0, rotate90_ccw(&img).unwrap()),
            (-90.0, 20.0, 30.0, rotate90_cw(&img).unwrap()),
            (180.0, 30.0, 20.0, {
                let mut r = img.clone();
                rotate180(&mut r);
                r
            }),
        ] {
            let (cx, cy, fw, fh, angle) = whole_crop(15.0, 10.0, cw, ch, angle);
            assert_eq!(crop_rotated(&img, cx, cy, fw, fh, angle).unwrap().data(), turned.data(), "{angle}");
        }
        assert_eq!(whole_crop(5.5, 5.5, 4.4, 3.6, 10.0), (5.5, 5.5, 4.0, 4.0, 10.0));
    }
}
