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

use crate::smooth::reflect101;

/// `saturate_cast<ushort>(float)`: `cvRound`, which rounds half to even, then the clamp.
fn saturate_word(v: f32) -> u16 {
    let r = v.round_ties_even();
    if r <= 0.0 {
        0
    } else if r >= 65535.0 {
        65535
    } else {
        r as u16
    }
}

/// `cvFloor(float)`: the greatest integer not greater than `v`.
fn cv_floor(v: f32) -> i64 {
    v.floor() as i64
}

/// One tile: the histogram of its samples, clipped and redistributed, then the table.
///
/// `hist` is 65536 bins, `lut` the 65536 entries of this tile. The samples are read from
/// `src`, a `width` by `height` image of 16-bit samples, starting at `(x0, y0)`.
#[allow(clippy::needless_range_loop, clippy::too_many_arguments)]
fn tile_lut(src: &[u16], width: usize, x0: usize, y0: usize, tw: usize, th: usize, clip: i32, hist: usize, lut: &mut [u16]) {
    let mut h = vec![0i32; hist];
    for y in y0..y0 + th {
        let row = &src[y * width..y * width + width];
        for &v in &row[x0..x0 + tw] {
            h[v as usize] += 1;
        }
    }
    if clip > 0 {
        let mut clipped = 0i32;
        for c in h.iter_mut() {
            if *c > clip {
                clipped += *c - clip;
                *c = clip;
            }
        }
        let batch = clipped / hist as i32;
        let mut residual = clipped - batch * hist as i32;
        crate::parx::each_mut(&mut (h)[..], |c| {
            *c += batch;
        });
        if residual != 0 {
            let step = (hist as i32 / residual).max(1) as usize;
            let mut i = 0usize;
            while i < hist && residual > 0 {
                h[i] += 1;
                i += step;
                residual -= 1;
            }
        }
    }
    let scale = (hist - 1) as f32 / (tw * th) as f32;
    let mut sum = 0i32;
    for (i, c) in h.iter().enumerate() {
        sum += *c;
        lut[i] = saturate_word(sum as f32 * scale);
    }
}

/// `CLAHE_Impl::apply` on `CV_16UC1`: adaptive histogram equalisation of `src` into `dst`.
///
/// `clip_limit` is the contrast limit OpenCV is built with (the engine passes the command argument
/// unchanged), `tiles_x` by `tiles_y` the grid. When the width or the height is not a multiple
/// of the grid, OpenCV pads the image with `BORDER_REFLECT_101` before it computes the tables,
/// but it interpolates the tables over the original image, so the padding only moves the grid.
#[allow(clippy::too_many_arguments)]
pub fn clahe_16u(
    src: &[u16],
    dst: &mut [u16],
    width: usize,
    height: usize,
    clip_limit: f64,
    tiles_x: usize,
    tiles_y: usize,
    hist: usize,
) -> std::result::Result<(), &'static str> {
    const MAX_LUT_BYTES: usize = 128 * 1024 * 1024;
    const MAX_GRID_TILES: usize = 4096;
    let hist = hist.max(2);
    let (tiles_x, tiles_y) = (tiles_x.max(1), tiles_y.max(1));
    let pixels = width.checked_mul(height).ok_or("image dimensions overflow")?;
    if width == 0 || height == 0 || src.len() != pixels || dst.len() != pixels {
        return Err("source/destination dimensions do not match the image");
    }
    let grid_tiles = tiles_x.checked_mul(tiles_y).ok_or("tile grid is too large")?;
    if grid_tiles > MAX_GRID_TILES {
        return Err("tile grid exceeds the safe limit of 4096 tiles");
    }
    let lut_bytes =
        grid_tiles.checked_mul(hist).and_then(|n| n.checked_mul(std::mem::size_of::<u16>())).ok_or("histogram table size overflows")?;
    if lut_bytes > MAX_LUT_BYTES {
        return Err("histogram tables exceed the safe 128 MiB limit");
    }

    let (pad_w, pad_h) = if width % tiles_x == 0 && height % tiles_y == 0 {
        (width, height)
    } else {
        let pad_right = tiles_x - width % tiles_x;
        let pad_bottom = tiles_y - height % tiles_y;
        (
            width.checked_add(pad_right).ok_or("padded image width overflows")?,
            height.checked_add(pad_bottom).ok_or("padded image height overflows")?,
        )
    };
    let padded_pixels = pad_w.checked_mul(pad_h).ok_or("padded image size overflows")?;
    let (tw, th) = (pad_w / tiles_x, pad_h / tiles_y);
    let padded = if pad_w == width && pad_h == height {
        src.to_vec()
    } else {
        let mut p = vec![0u16; padded_pixels];
        crate::parx::chunks_mut_enum(&mut (p)[..], pad_w, |y, row_out| {
            if y >= pad_h {
                return;
            }
            for x in 0..pad_w {
                row_out[x] = src[reflect101(y as i64, height) * width + reflect101(x as i64, width)];
            }
        });
        p
    };

    let clip = if clip_limit > 0.0 { ((clip_limit * (tw * th) as f64 / hist as f64) as i32).max(1) } else { 0 };

    // The tiles have a table each and every output row its own pixels: both loops run on every
    // core, as OpenCV splits them over its threads, with the same arithmetic.
    use rayon::prelude::*;
    let mut lut = vec![0u16; tiles_x * tiles_y * hist];
    lut.par_chunks_mut(hist).enumerate().for_each(|(t, table)| {
        let (tx, ty) = (t % tiles_x, t / tiles_x);
        tile_lut(&padded, pad_w, tx * tw, ty * th, tw, th, clip, hist, table);
    });

    // Interpolation weights: `x / tileWidth - 0.5` split into the tile below and the tile
    // above, with the fractional part kept as the weight of the upper one.
    let inv_tw = 1.0f32 / tw as f32;
    let inv_th = 1.0f32 / th as f32;
    let mut x_lo = vec![0usize; width];
    let mut x_hi = vec![0usize; width];
    let mut xa = vec![0.0f32; width];
    for x in 0..width {
        let txf = x as f32 * inv_tw - 0.5f32;
        let t1 = cv_floor(txf);
        xa[x] = txf - t1 as f32;
        x_lo[x] = t1.max(0) as usize;
        x_hi[x] = (t1 + 1).min(tiles_x as i64 - 1) as usize;
    }
    dst.par_chunks_mut(width).enumerate().for_each(|(y, out)| {
        let tyf = y as f32 * inv_th - 0.5f32;
        let t1 = cv_floor(tyf);
        let ya = tyf - t1 as f32;
        let ya1 = 1.0f32 - ya;
        let (ty1, ty2) = (t1.max(0) as usize, (t1 + 1).min(tiles_y as i64 - 1) as usize);
        let row1 = ty1 * tiles_x;
        let row2 = ty2 * tiles_x;
        for x in 0..width {
            let v = src[y * width + x] as usize;
            let (a1, a2) = (x_lo[x], x_hi[x]);
            let (p11, p12) = (lut[(row1 + a1) * hist + v], lut[(row1 + a2) * hist + v]);
            let (p21, p22) = (lut[(row2 + a1) * hist + v], lut[(row2 + a2) * hist + v]);
            let xa1 = 1.0f32 - xa[x];
            let res = (f32::from(p11) * xa1 + f32::from(p12) * xa[x]) * ya1 + (f32::from(p21) * xa1 + f32::from(p22) * xa[x]) * ya;
            out[x] = saturate_word(res);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::clahe_16u;

    #[test]
    fn eight_bit_histograms_use_the_requested_table_stride() {
        let src = [0_u16, 64, 128, 255];
        let mut dst = [0_u16; 4];
        clahe_16u(&src, &mut dst, 2, 2, 2.0, 2, 2, 256).expect("the compact histogram grid");
        assert!(dst.iter().any(|&sample| sample != 0));
    }

    #[test]
    fn padding_adds_a_full_tile_to_the_other_divisible_axis() {
        // OpenCV pads both axes when either one is not divisible by the grid. These expected
        // outputs are from `createCLAHE(1.0, Size(2, 2))` on CV_16UC1.
        let src = [0_u16, 1000, 2000, 3000, 4000, 5000];
        let mut dst = [0_u16; 6];
        clahe_16u(&src, &mut dst, 2, 3, 1.0, 2, 2, 65_536).expect("the padded grid is valid");
        assert_eq!(dst, [16384, 32768, 49151, 65535, 57343, 65535]);

        let src = [0_u16, 1000, 2000, 3000, 4000, 5000];
        let mut dst = [0_u16; 6];
        clahe_16u(&src, &mut dst, 3, 2, 1.0, 2, 2, 65_536).expect("the padded grid is valid");
        assert_eq!(dst, [16384, 32768, 32768, 49151, 65535, 65535]);
    }

    #[test]
    fn a_pathological_grid_is_refused_before_allocation() {
        let src = [0_u16];
        let mut dst = [0_u16];
        let err = clahe_16u(&src, &mut dst, 1, 1, 2.0, 270, 270, 65_536).expect_err("the grid exceeds the memory bound");
        assert!(err.contains("safe limit") || err.contains("128 MiB"), "{err}");
    }
}
