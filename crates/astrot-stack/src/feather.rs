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

use std::sync::OnceLock;

pub const RAMP_PACE: usize = 1000;
/// `MASK_SCALE`: the distance masks are computed and stored at a tenth of the frame size.
const MASK_SCALE: f64 = 0.1;
const MORPH_SIZE: usize = 3;

fn ramp_table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let norm = 1.0f32 / RAMP_PACE as f32;
        (0..=RAMP_PACE)
            .map(|i| {
                let r = i as f32 * norm;
                r * r * r * (6.0 * r * r - 15.0 * r + 10.0)
            })
            .collect()
    })
}

/// `get_ramped_value`: smootherstep of the truncated table index.
pub fn get_ramped_value(val: f32) -> f32 {
    ramp_table()[((val * RAMP_PACE as f32) as usize).min(RAMP_PACE)]
}

/// `compute_downscaled_mask_size`.
pub fn downscaled_size(rx: usize, ry: usize) -> (usize, usize) {
    ((rx as f64 * MASK_SCALE) as usize, (ry as f64 * MASK_SCALE) as usize)
}

/// One pass of `cv::dilate` (`target` 255) or `cv::erode` (`target` 0) with the 7x7 rectangle:
/// what lies outside the frame never counts, as with the default border value of OpenCV.
fn morph_rect(mask: &mut [u8], w: usize, h: usize, target: u8) {
    let other = 255 - target;
    let mut tmp = vec![other; w * h];
    for (src, dst) in mask.chunks_exact(w).zip(tmp.chunks_exact_mut(w)) {
        let mut count = src[..(MORPH_SIZE).min(w)].iter().filter(|&&v| v == target).count();
        for (x, d) in dst.iter_mut().enumerate() {
            if x + MORPH_SIZE < w && src[x + MORPH_SIZE] == target {
                count += 1;
            }
            if x > MORPH_SIZE && src[x - MORPH_SIZE - 1] == target {
                count -= 1;
            }
            if count > 0 {
                *d = target;
            }
        }
    }
    let mut counts = vec![0u32; w];
    for row in tmp.chunks_exact(w).take(MORPH_SIZE.min(h)) {
        crate::parx::each_mut_zip(&mut (counts)[..], row, |c, &v| {
            *c += u32::from(v == target);
        });
    }
    crate::parx::simd(|| {
        for y in 0..h {
            if y + MORPH_SIZE < h {
                let row = &tmp[(y + MORPH_SIZE) * w..(y + MORPH_SIZE + 1) * w];
                crate::parx::each_mut_zip(&mut (counts)[..], row, |c, &v| {
                    *c += u32::from(v == target);
                });
            }
            if y > MORPH_SIZE {
                let row = &tmp[(y - MORPH_SIZE - 1) * w..(y - MORPH_SIZE) * w];
                crate::parx::each_mut_zip(&mut (counts)[..], row, |c, &v| {
                    *c -= u32::from(v == target);
                });
            }
            for (d, &c) in mask[y * w..(y + 1) * w].iter_mut().zip(&counts) {
                *d = if c > 0 { target } else { other };
            }
        }
    });
}

/// The offsets and the fractions of `cv::resize` INTER_LINEAR along the width, and from which
/// column on the source pixel is taken as it is (`xmax`).
fn linear_columns(sw: usize, dw: usize) -> (Vec<usize>, Vec<f32>, usize) {
    let scale = 1.0 / (dw as f64 / sw as f64);
    let (mut ofs, mut fr, mut xmax) = (Vec::with_capacity(dw), Vec::with_capacity(dw), dw);
    for dx in 0..dw {
        let mut fx = ((dx as f64 + 0.5) * scale - 0.5) as f32;
        let mut sx = fx.floor() as i64;
        fx -= sx as f32;
        if sx < 0 {
            fx = 0.0;
            sx = 0;
        }
        if sx + 1 >= sw as i64 {
            xmax = xmax.min(dx);
            if sx >= sw as i64 - 1 {
                fx = 0.0;
                sx = sw as i64 - 1;
            }
        }
        ofs.push(sx as usize);
        fr.push(fx);
    }
    (ofs, fr, xmax)
}

/// The source rows and the fraction of `cv::resize` INTER_LINEAR for an output row: the rows are
/// clipped, the fraction is not.
fn linear_row(dy: usize, sh: usize, scale: f64) -> (usize, usize, f32) {
    let fy = ((dy as f64 + 0.5) * scale - 0.5) as f32;
    let sy = fy.floor() as i64;
    let clip = |v: i64| v.clamp(0, sh as i64 - 1) as usize;
    (clip(sy), clip(sy + 1), fy - sy as f32)
}

fn fixed_coef(v: f32) -> i32 {
    (v * 2048.0).round_ties_even() as i32
}

/// `cv::resize` INTER_LINEAR on CV_8U: fixed point coefficients, and the rounding of the vector
/// loop of `VResizeLinearVec_32s8u` on the columns it covers (eight at a time).
fn resize_linear_u8(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    let (ofs, fr, xmax) = linear_columns(sw, dw);
    let a: Vec<(i32, i32)> = crate::parx::map_collect(&fr[..], |&f| (fixed_coef(1.0 - f), fixed_coef(f)));
    let scale_y = 1.0 / (dh as f64 / sh as f64);
    let hresize = |row: usize, out: &mut [i32]| {
        let s = &src[row * sw..(row + 1) * sw];
        for dx in 0..xmax {
            let sx = ofs[dx];
            out[dx] = i32::from(s[sx]) * a[dx].0 + i32::from(s[sx + 1]) * a[dx].1;
        }
        for dx in xmax..dw {
            out[dx] = i32::from(s[ofs[dx]]) * 2048;
        }
    };
    let (mut r0, mut r1) = (vec![0i32; dw], vec![0i32; dw]);
    let mut dst = vec![0u8; dw * dh];
    let vector_end = dw / 8 * 8;
    for (dy, out) in dst.chunks_exact_mut(dw).enumerate() {
        let (s0, s1, fy) = linear_row(dy, sh, scale_y);
        let (b0, b1) = (fixed_coef(1.0 - fy), fixed_coef(fy));
        hresize(s0, &mut r0);
        hresize(s1, &mut r1);
        for x in 0..dw {
            let v = if x < vector_end {
                let hi = |s: i32, b: i32| ((s >> 4).clamp(-32768, 32767) * b) >> 16;
                (hi(r0[x], b0) + hi(r1[x], b1) + 2) >> 2
            } else {
                (r0[x] * b0 + r1[x] * b1 + (1 << 21)) >> 22
            };
            out[x] = v.clamp(0, 255) as u8;
        }
    }
    dst
}

/// `cv::resize` INTER_LINEAR on CV_32F.
fn resize_linear_f32(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    let (ofs, fr, xmax) = linear_columns(sw, dw);
    let scale_y = 1.0 / (dh as f64 / sh as f64);
    let hresize = |row: usize, out: &mut [f32]| {
        let s = &src[row * sw..(row + 1) * sw];
        for dx in 0..xmax {
            let sx = ofs[dx];
            out[dx] = s[sx] * (1.0 - fr[dx]) + s[sx + 1] * fr[dx];
        }
        for dx in xmax..dw {
            out[dx] = s[ofs[dx]];
        }
    };
    let (mut r0, mut r1) = (vec![0f32; dw], vec![0f32; dw]);
    let (mut have0, mut have1) = (usize::MAX, usize::MAX);
    let mut dst = vec![0f32; dw * dh];
    for (dy, out) in dst.chunks_exact_mut(dw).enumerate() {
        let (s0, s1, fy) = linear_row(dy, sh, scale_y);
        if have0 != s0 {
            if have1 == s0 {
                r0.copy_from_slice(&r1);
            } else {
                hresize(s0, &mut r0);
            }
            have0 = s0;
        }
        if have1 != s1 {
            if s1 == s0 {
                r1.copy_from_slice(&r0);
            } else {
                hresize(s1, &mut r1);
            }
            have1 = s1;
        }
        let (b0, b1) = (1.0 - fy, fy);
        for ((o, &a), &b) in out.iter_mut().zip(&r0).zip(&r1) {
            *o = a * b0 + b * b1;
        }
    }
    dst
}

/// `distanceTransform_3x3` of OpenCV (`DIST_L2`, mask size 3): the two passes of the chamfer
/// distance, in 16.16 fixed point.
fn distance_transform_3x3(src: &[u8], w: usize, h: usize) -> Vec<f32> {
    const MAX: u32 = i32::MAX as u32;
    let hv = (0.955f32 * 65536.0).round_ties_even() as u32;
    let diag = (1.3693f32 * 65536.0).round_ties_even() as u32;
    let scale = 1.0f32 / 65536.0;
    let step = w + 2;
    let mut t = vec![MAX; step * (h + 2)];
    crate::parx::simd(|| {
        for y in 0..h {
            let i0 = (y + 1) * step + 1;
            for x in 0..w {
                let i = i0 + x;
                if src[y * w + x] == 0 {
                    t[i] = 0;
                } else {
                    let best = (t[i - step - 1] + diag).min(t[i - step] + hv).min(t[i - step + 1] + diag).min(t[i - 1] + hv);
                    t[i] = best.min(MAX);
                }
            }
        }
    });
    let mut d = vec![0f32; w * h];
    for y in (0..h).rev() {
        let i0 = (y + 1) * step + 1;
        for x in (0..w).rev() {
            let i = i0 + x;
            let mut v = t[i];
            if v > hv {
                v = v.min(t[i + step + 1] + diag).min(t[i + step] + hv).min(t[i + step - 1] + diag).min(t[i + 1] + hv);
                t[i] = v;
            }
            d[y * w + x] = v.min(MAX) as f32 * scale;
        }
    }
    d
}

/// `cvDownscaleBlendMask`: the holes closed, the frame at a tenth of its size inside a black
/// border of one pixel, the distances to black. The rows stay in the order of the file.
pub fn downscale_blend_mask(mask: &mut [u8], rx: usize, ry: usize, out_rx: usize, out_ry: usize) -> Vec<f32> {
    morph_rect(mask, rx, ry, 255);
    morph_rect(mask, rx, ry, 0);
    let inner = resize_linear_u8(mask, rx, ry, out_rx, out_ry);
    let (pw, ph) = (out_rx + 2, out_ry + 2);
    let mut padded = vec![0u8; pw * ph];
    for (y, row) in inner.chunks_exact(out_rx).enumerate() {
        padded[(y + 1) * pw + 1..(y + 1) * pw + 1 + out_rx].copy_from_slice(row);
    }
    let dist = distance_transform_3x3(&padded, pw, ph);
    let mut out = Vec::with_capacity(out_rx * out_ry);
    for y in 0..out_ry {
        out.extend_from_slice(&dist[(y + 1) * pw + 1..(y + 1) * pw + 1 + out_rx]);
    }
    out
}

/// The ramped mask of a frame on the rows of the stack, counted from the top: rows outside it and
/// columns past its width weigh nothing.
#[derive(Debug, Clone, Default)]
pub struct FrameMask {
    first_row: usize,
    rows: usize,
    width: usize,
    data: Vec<f32>,
}

impl FrameMask {
    /// The weight of the frame at a row of the stack (from the top) and a column of the frame.
    pub fn get(&self, row: usize, col: usize) -> f32 {
        if row < self.first_row || row >= self.first_row + self.rows || col >= self.width {
            return 0.0;
        }
        self.data[(row - self.first_row) * self.width + col]
    }
}

/// `stack_read_block_data`: per block of the stack, the part of the stored mask that covers the
/// block is enlarged to the size of the frame, flipped to follow the rows of the stack, and
/// ramped over `feather` pixels. The enlargement works block by block, so the block layout is part
/// of the result. `shifty` is the vertical shift of the frame, from the top.
#[allow(clippy::too_many_arguments)]
pub fn frame_mask(
    stored: &[f32],
    (scaled_rx, scaled_ry): (usize, usize),
    (rx, ry): (usize, usize),
    canvas_h: usize,
    blocks: &[(usize, usize)],
    shifty: i64,
    feather: u32,
) -> FrameMask {
    let (irx, iry) = (rx as i64, ry as i64);
    let first = (-shifty).max(0);
    let last = (iry - shifty).min(canvas_h as i64);
    let rows = (last - first).max(0) as usize;
    let mut out = FrameMask { first_row: first as usize, rows, width: rx, data: vec![0.0; rows * rx] };
    if rows == 0 || scaled_rx == 0 || scaled_ry == 0 || irx == 0 {
        return out;
    }
    let fy = scaled_ry as f64 / ry as f64;
    let distf = feather as f32;
    let invdistf = 1.0f32 / distf;
    for &(start, height) in blocks {
        let (mut y, mut h, mut offset) = (start as i64, height as i64, 0i64);
        if y + h + shifty <= 0 || y + shifty >= iry {
            continue;
        } else if y + shifty < 0 {
            h += y + shifty;
            h = h.min(iry);
            offset = -(y + shifty);
            y = 0;
        } else if y + h + shifty >= iry {
            y += shifty;
            h += iry - (y + h);
        } else {
            y += shifty;
        }
        if h <= 0 {
            continue;
        }
        let (my, mh) = ((fy * y as f64) as usize, (fy * h as f64) as usize);
        if mh == 0 {
            continue;
        }
        let first_file_row = scaled_ry - my - mh;
        let part = &stored[first_file_row * scaled_rx..(first_file_row + mh) * scaled_rx];
        let large = resize_linear_f32(part, scaled_rx, mh, rx, h as usize);
        for (r, row) in large.chunks_exact(rx).rev().enumerate() {
            let target = start as i64 + offset + r as i64 - first;
            if target < 0 || target >= rows as i64 {
                continue;
            }
            let dst = &mut out.data[target as usize * rx..(target as usize + 1) * rx];
            crate::parx::each_mut_zip(&mut (dst)[..], row, |d, &v| {
                *d = if v != 0.0 { if v > distf { 1.0 } else { get_ramped_value(v * invdistf) } } else { 0.0 };
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ramp_is_the_smootherstep_lookup() {
        assert_eq!(get_ramped_value(0.0), 0.0);
        assert_eq!(get_ramped_value(1.0), 1.0);
        assert_eq!(get_ramped_value(0.5), 0.5);
        assert!(get_ramped_value(0.1) < get_ramped_value(0.2));
    }

    #[test]
    fn the_masks_are_a_tenth_of_the_frame() {
        assert_eq!(downscaled_size(5498, 3672), (549, 367));
    }

    #[test]
    fn the_chamfer_distances_are_those_of_opencv() {
        // A black border and white inside: one step straight weighs 0.955, one diagonal 1.3693.
        let mut src = vec![255u8; 25];
        for i in 0..5 {
            src[i] = 0;
            src[20 + i] = 0;
            src[i * 5] = 0;
            src[i * 5 + 4] = 0;
        }
        let d = distance_transform_3x3(&src, 5, 5);
        let hv = 62587.0 / 65536.0;
        assert_eq!(d[0], 0.0);
        assert!((d[6] - hv).abs() < 1e-6, "{}", d[6]);
        assert!((d[12] - 2.0 * hv).abs() < 1e-5 || (d[12] - 89739.0 / 65536.0).abs() < 1e-5, "{}", d[12]);
    }

    #[test]
    fn the_rectangle_closes_small_holes_only() {
        let (w, h) = (40, 40);
        let mut m = vec![255u8; w * h];
        m[20 * w + 20] = 0;
        for x in 0..10 {
            for y in 0..h {
                m[y * w + x] = 0;
            }
        }
        morph_rect(&mut m, w, h, 255);
        morph_rect(&mut m, w, h, 0);
        assert_eq!(m[20 * w + 20], 255, "the hole is closed");
        assert_eq!(m[20 * w + 9], 0, "the black band stays");
        assert_eq!(m[20 * w + 10], 255, "and keeps its edge");
    }

    #[test]
    fn a_flat_mask_is_kept_flat_by_the_enlargement() {
        let src = vec![7.0f32; 12];
        assert!(resize_linear_f32(&src, 4, 3, 40, 30).iter().all(|&v| (v - 7.0).abs() < 1e-5));
    }

    #[test]
    fn a_frame_shifted_down_leaves_its_rows_empty() {
        let stored = vec![100.0f32; 16];
        let m = frame_mask(&stored, (4, 4), (40, 40), 60, &[(0, 30), (30, 30)], -20, 10);
        assert_eq!(m.get(19, 5), 0.0);
        assert_eq!(m.get(20, 5), 1.0);
        assert_eq!(m.get(59, 39), 1.0);
        assert_eq!(m.get(30, 40), 0.0);
    }
}
