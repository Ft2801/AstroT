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

/// `CLAHE_Impl::apply` on `CV_8UC1`: the same filter on the 256-bin table. OpenCV runs it on
/// 8-bit planes (`CLAHE_CalcLut_Body<uchar, 256, 0>`), so an eight-bit frame of the engine is
/// equalised through this table and not through the 65536-bin one.
pub fn clahe_8u(
    src: &[u8],
    dst: &mut [u8],
    width: usize,
    height: usize,
    clip_limit: f64,
    tiles_x: usize,
    tiles_y: usize,
) -> std::result::Result<(), &'static str> {
    let src16: Vec<u16> = src.iter().map(|&v| u16::from(v)).collect();
    let mut dst16 = vec![0u16; dst.len()];
    clahe_16u(&src16, &mut dst16, width, height, clip_limit, tiles_x, tiles_y, 256)?;
    for (d, s) in dst.iter_mut().zip(dst16.iter()) {
        *d = (*s).min(255) as u8;
    }
    Ok(())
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
    // a grid of 128 by 128, the largest of the dialogs
    const MAX_GRID_TILES: usize = 128 * 128;
    let hist = hist.max(2);
    let (tiles_x, tiles_y) = (tiles_x.max(1), tiles_y.max(1));
    let pixels = width.checked_mul(height).ok_or("image dimensions overflow")?;
    if width == 0 || height == 0 || src.len() != pixels || dst.len() != pixels {
        return Err("source/destination dimensions do not match the image");
    }
    let grid_tiles = tiles_x.checked_mul(tiles_y).ok_or("tile grid is too large")?;
    if grid_tiles > MAX_GRID_TILES {
        return Err("tile grid exceeds the limit of 16384 tiles");
    }

    let (pad_w, pad_h) = if width.is_multiple_of(tiles_x) && height.is_multiple_of(tiles_y) {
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
    // The tables of two rows of tiles at a time are enough for the rows of the picture between
    // them; the tiles and the rows run on every core, with the arithmetic of OpenCV.
    let tables = |ty: usize| -> Vec<u16> {
        let mut lut = vec![0u16; tiles_x * hist];
        crate::parx::chunks_mut_enum(&mut lut[..], hist, |tx, table| {
            tile_lut(&padded, pad_w, tx * tw, ty * th, tw, th, clip, hist, table);
        });
        lut
    };
    let band_of = |y: usize| cv_floor(y as f32 * inv_th - 0.5f32);
    let mut kept: Vec<(usize, Vec<u16>)> = Vec::new();
    let mut y0 = 0usize;
    while y0 < height {
        let t1 = band_of(y0);
        let mut y1 = y0 + 1;
        while y1 < height && band_of(y1) == t1 {
            y1 += 1;
        }
        let (ty1, ty2) = (t1.max(0) as usize, (t1 + 1).min(tiles_y as i64 - 1) as usize);
        kept.retain(|(k, _)| *k == ty1 || *k == ty2);
        for ty in [ty1, ty2] {
            if !kept.iter().any(|(k, _)| *k == ty) {
                kept.push((ty, tables(ty)));
            }
        }
        let find = |ty: usize| kept.iter().find(|(k, _)| *k == ty).map_or(&[][..], |(_, l)| &l[..]);
        let (l1, l2) = (find(ty1), find(ty2));
        crate::parx::chunks_mut_enum(&mut dst[y0 * width..y1 * width], width, |r, out| {
            let y = y0 + r;
            let ya = y as f32 * inv_th - 0.5f32 - t1 as f32;
            let ya1 = 1.0f32 - ya;
            for x in 0..width {
                let v = src[y * width + x] as usize;
                let (a1, a2) = (x_lo[x], x_hi[x]);
                let (p11, p12) = (l1[a1 * hist + v], l1[a2 * hist + v]);
                let (p21, p22) = (l2[a1 * hist + v], l2[a2 * hist + v]);
                let xa1 = 1.0f32 - xa[x];
                let res = (f32::from(p11) * xa1 + f32::from(p12) * xa[x]) * ya1 + (f32::from(p21) * xa1 + f32::from(p22) * xa[x]) * ya;
                out[x] = saturate_word(res);
            }
        });
        y0 = y1;
    }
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
        assert!(err.contains("16384 tiles"), "{err}");
    }
}
