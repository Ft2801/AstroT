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

fn cv_floor(v: f32) -> i32 {
    let i = v as i32;
    i - i32::from(i as f32 > v)
}

/// Bilinear resize of a row-major `sw x sh` double array to `dw x dh` (the `cvResizeArray`
/// helper of the engine: `resize(in, out, out.size(), 0, 0)`).
pub fn resize_linear_f64(src: &[f64], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f64> {
    let mut dst = vec![0.0f64; dw * dh];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || src.len() < sw * sh {
        return dst;
    }
    let inv_scale_x = dw as f64 / sw as f64;
    let inv_scale_y = dh as f64 / sh as f64;
    let scale_x = 1.0 / inv_scale_x;
    let scale_y = 1.0 / inv_scale_y;
    let (swi, shi) = (sw as i32, sh as i32);
    let mut xofs = vec![0usize; dw];
    let mut alpha = vec![0f32; dw * 2];
    let mut xmax = dw;
    for dx in 0..dw {
        let mut fx = ((dx as f64 + 0.5) * scale_x - 0.5) as f32;
        let mut sx = cv_floor(fx);
        fx -= sx as f32;
        if sx < 0 {
            fx = 0.0;
            sx = 0;
        }
        if sx + 1 >= swi {
            xmax = xmax.min(dx);
            if sx >= swi - 1 {
                fx = 0.0;
                sx = swi - 1;
            }
        }
        xofs[dx] = sx as usize;
        alpha[dx * 2] = 1.0 - fx;
        alpha[dx * 2 + 1] = fx;
    }
    let hresize = |row: &[f64], out: &mut [f64]| {
        for dx in 0..xmax {
            let sx = xofs[dx];
            let (a0, a1) = (f64::from(alpha[dx * 2]), f64::from(alpha[dx * 2 + 1]));
            out[dx] = row[sx] * a0 + row[sx + 1] * a1;
        }
        for dx in xmax..dw {
            out[dx] = row[xofs[dx]];
        }
    };
    let clip = |v: i32| -> usize {
        if v < 0 {
            0
        } else if v < shi {
            v as usize
        } else {
            sh - 1
        }
    };
    let mut needed = vec![false; sh];
    let mut yinfo = Vec::with_capacity(dh);
    for dy in 0..dh {
        let mut fy = ((dy as f64 + 0.5) * scale_y - 0.5) as f32;
        let sy = cv_floor(fy);
        fy -= sy as f32;
        let (b0, b1) = (f64::from(1.0f32 - fy), f64::from(fy));
        let (y0, y1) = (clip(sy), clip(sy + 1));
        needed[y0] = true;
        needed[y1] = true;
        yinfo.push((y0, y1, b0, b1));
    }
    let mut hrows = vec![0.0f64; sh * dw];
    crate::parx::chunks_mut_enum(&mut hrows, dw, |sy, row_out| {
        if needed[sy] {
            hresize(&src[sy * sw..(sy + 1) * sw], row_out);
        }
    });
    crate::parx::chunks_mut_enum(&mut dst, dw, |dy, out| {
        let (y0, y1, b0, b1) = yinfo[dy];
        let r0 = &hrows[y0 * dw..(y0 + 1) * dw];
        let r1 = &hrows[y1 * dw..(y1 + 1) * dw];
        for x in 0..dw {
            out[x] = r0[x] * b0 + r1[x] * b1;
        }
    });
    dst
}

#[cfg(test)]
mod tests {
    use super::resize_linear_f64;

    #[test]
    fn constant_stays_constant_and_corners_copy() {
        let src = vec![0.25f64; 6 * 4];
        let out = resize_linear_f64(&src, 6, 4, 24, 16);
        assert!(out.iter().all(|&v| v == 0.25));
        let ramp: Vec<f64> = (0..6 * 4).map(|i| f64::from(i % 6)).collect();
        let out = resize_linear_f64(&ramp, 6, 4, 24, 16);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[23], 5.0);
    }
}
