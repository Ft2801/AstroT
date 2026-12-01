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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

use crate::border::bayerborder_demosaic;
use crate::{CfArray, Error, Rgb, cmax, cmin, fc, validate_bayer_cfa};

#[rustfmt::skip]
const TERMS: [i16; 384] = [
    -2, -2, 0, -1, 0, 0x01, -2, -2, 0, 0, 1, 0x01, -2, -1, -1, 0, 0, 0x01,
    -2, -1, 0, -1, 0, 0x02, -2, -1, 0, 0, 0, 0x03, -2, -1, 0, 1, 1, 0x01,
    -2, 0, 0, -1, 0, 0x06, -2, 0, 0, 0, 1, 0x02, -2, 0, 0, 1, 0, 0x03,
    -2, 1, -1, 0, 0, 0x04, -2, 1, 0, -1, 1, 0x04, -2, 1, 0, 0, 0, 0x06,
    -2, 1, 0, 1, 0, 0x02, -2, 2, 0, 0, 1, 0x04, -2, 2, 0, 1, 0, 0x04,
    -1, -2, -1, 0, 0, 0x80, -1, -2, 0, -1, 0, 0x01, -1, -2, 1, -1, 0, 0x01,
    -1, -2, 1, 0, 1, 0x01, -1, -1, -1, 1, 0, 0x88, -1, -1, 1, -2, 0, 0x40,
    -1, -1, 1, -1, 0, 0x22, -1, -1, 1, 0, 0, 0x33, -1, -1, 1, 1, 1, 0x11,
    -1, 0, -1, 2, 0, 0x08, -1, 0, 0, -1, 0, 0x44, -1, 0, 0, 1, 0, 0x11,
    -1, 0, 1, -2, 1, 0x40, -1, 0, 1, -1, 0, 0x66, -1, 0, 1, 0, 1, 0x22,
    -1, 0, 1, 1, 0, 0x33, -1, 0, 1, 2, 1, 0x10, -1, 1, 1, -1, 1, 0x44,
    -1, 1, 1, 0, 0, 0x66, -1, 1, 1, 1, 0, 0x22, -1, 1, 1, 2, 0, 0x10,
    -1, 2, 0, 1, 0, 0x04, -1, 2, 1, 0, 1, 0x04, -1, 2, 1, 1, 0, 0x04,
    0, -2, 0, 0, 1, 0x80, 0, -1, 0, 1, 1, 0x88, 0, -1, 1, -2, 0, 0x40,
    0, -1, 1, 0, 0, 0x11, 0, -1, 2, -2, 0, 0x40, 0, -1, 2, -1, 0, 0x20,
    0, -1, 2, 0, 0, 0x30, 0, -1, 2, 1, 1, 0x10, 0, 0, 0, 2, 1, 0x08,
    0, 0, 2, -2, 1, 0x40, 0, 0, 2, -1, 0, 0x60, 0, 0, 2, 0, 1, 0x20,
    0, 0, 2, 1, 0, 0x30, 0, 0, 2, 2, 1, 0x10, 0, 1, 1, 0, 0, 0x44,
    0, 1, 1, 2, 0, 0x10, 0, 1, 2, -1, 1, 0x40, 0, 1, 2, 0, 0, 0x60,
    0, 1, 2, 1, 0, 0x20, 0, 1, 2, 2, 0, 0x10, 1, -2, 1, 0, 0, 0x80,
    1, -1, 1, 1, 0, 0x88, 1, 0, 1, 2, 0, 0x08, 1, 0, 2, -1, 0, 0x40,
    1, 0, 2, 1, 0, 0x10,
];

const CHOOD: [isize; 16] = [-1, -1, -1, 0, -1, 1, 0, 1, 1, 1, 1, 0, 1, -1, 0, -1];

/// librtprocess `interpolate_row_redblue` (bayerhelper.h): red and blue of row `i` from the raw
/// data and the green of rows `i - 1`, `i`, `i + 1`, for columns 3 to `width - 4`.
pub(crate) fn interpolate_row_redblue_slices(
    raw: &[f32],
    green: &[f32],
    cfa: &CfArray,
    red_row: &mut [f32],
    blue_row: &mut [f32],
    i: isize,
    width: usize,
) {
    let w = width as isize;
    let u = |k: isize| k as usize;
    let swap = fc(cfa, i, 0) == 2 || fc(cfa, i, 1) == 2;
    let r = |ii: isize, j: isize| raw[u(ii * w + j)];
    for j in 3..w - 3 {
        let pg = |jj: isize| green[u((i - 1) * w + jj)];
        let cg = |jj: isize| green[u(i * w + jj)];
        let ng = |jj: isize| green[u((i + 1) * w + jj)];
        let (ar, ab);
        if fc(cfa, i, j) & 1 == 0 {
            ar = r(i, j);
            let mut rb = r(i - 1, j - 1) - pg(j - 1) + r(i + 1, j - 1) - ng(j - 1);
            rb += r(i - 1, j + 1) - pg(j + 1) + r(i + 1, j + 1) - ng(j + 1);
            ab = cg(j) + rb * 0.25;
        } else {
            ar = cg(j) + (r(i, j - 1) - cg(j - 1) + r(i, j + 1) - cg(j + 1)) / 2.0;
            ab = cg(j) + (r(i - 1, j) - pg(j) + r(i + 1, j) - ng(j)) / 2.0;
        }
        let col = j as usize;
        if swap {
            blue_row[col] = ar;
            red_row[col] = ab;
        } else {
            red_row[col] = ar;
            blue_row[col] = ab;
        }
    }
}

/// Parallel red/blue interpolation across rows `row_start..row_end` (exclusive).
pub(crate) fn interpolate_rows_redblue(raw: &[f32], cfa: &CfArray, out: &mut Rgb, row_start: usize, row_end: usize) {
    let width = out.width;
    if row_start >= row_end || width <= 6 {
        return;
    }
    let start = row_start * width;
    let end = row_end * width;
    let red = &mut out.red[start..end];
    let blue = &mut out.blue[start..end];
    let green = &out.green;
    if red.len() < crate::parx::MIN_LEN {
        crate::parx::simd(|| {
            for (k, (rrow, brow)) in red.chunks_exact_mut(width).zip(blue.chunks_exact_mut(width)).enumerate() {
                interpolate_row_redblue_slices(raw, green, cfa, rrow, brow, (row_start + k) as isize, width);
            }
        });
    } else {
        use rayon::prelude::*;
        red.par_chunks_exact_mut(width).zip(blue.par_chunks_exact_mut(width)).enumerate().for_each(|(k, (rrow, brow))| {
            crate::parx::simd(|| {
                interpolate_row_redblue_slices(raw, green, cfa, rrow, brow, (row_start + k) as isize, width);
            });
        });
    }
}

/// Demosaic `raw` (values in [0, 65535]) with VNG4; `cfarray` is the four colour array.
pub fn vng4_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(4, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let (w, h) = (width as isize, height as isize);
    let u = |k: isize| k as usize;
    const COLORS: u32 = 4;
    let mut image = vec![0.0f32; width * height * 4];

    // First linear interpolation: per (row & 15, col & 15) neighbour offsets and weights.
    let mut lcode = vec![[0isize; 32]; 256];
    let mut mul = vec![[0.0f32; 8]; 256];
    let mut csum = vec![[0.0f32; 3]; 256];
    for row in 0..16isize {
        for col in 0..16isize {
            let t = u(row * 16 + col);
            let mut ip = 0usize;
            let mut mulcount = 0usize;
            let mut sum = [0.0f32; 4];
            for y in -1..=1isize {
                for x in -1..=1isize {
                    let shift = i32::from(y == 0) + i32::from(x == 0);
                    if shift == 2 {
                        continue;
                    }
                    let color = fc(cfarray, row + y, col + x);
                    lcode[t][ip] = (w * y + x) * 4 + color as isize;
                    ip += 1;
                    mul[t][mulcount] = (1 << shift) as f32;
                    lcode[t][ip] = color as isize;
                    ip += 1;
                    sum[color as usize] += (1 << shift) as f32;
                    mulcount += 1;
                }
            }
            let mut colcount = 0usize;
            for c in 0..COLORS {
                if c != fc(cfarray, row, col) {
                    lcode[t][ip] = c as isize;
                    ip += 1;
                    csum[t][colcount] = 1.0 / sum[c as usize];
                    colcount += 1;
                }
            }
        }
    }

    // Scatter raw samples and linearly interpolate missing colours per row: `lin` only reads the
    // native CFA sample of its 3x3 neighbours (which equals `raw`), so every row is independent.
    crate::parx::chunks_mut_enum(&mut image, width * 4, |ii_u, irow| {
        let ii = ii_u as isize;
        for jj in 0..w {
            irow[u(jj * 4) + fc(cfarray, ii, jj) as usize] = raw[u(ii * w + jj)];
        }
        if ii >= 1 && ii < h - 1 {
            for col in 1..w - 1 {
                let t = u((ii & 15) * 16 + (col & 15));
                let ip = &lcode[t];
                let mut sum = [0.0f32; 4];
                let base_pix = ii * w + col;
                for i in 0..8 {
                    let nb_off = ip[2 * i] >> 2;
                    sum[u(ip[2 * i + 1])] += raw[u(base_pix + nb_off)] * mul[t][i];
                }
                let pix = u(col * 4);
                for i in 0..(COLORS - 1) as usize {
                    let c = ip[16 + i];
                    irow[pix + u(c)] = sum[u(c)] * csum[t][i];
                }
            }
        }
    });

    // VNG code tables for (row & 7, col & 1).
    let (prow, pcol) = (7isize, 1isize);
    let mut code: Vec<Vec<i64>> = Vec::with_capacity(16);
    for row in 0..=prow {
        for col in 0..=pcol {
            let mut ipp: Vec<i64> = Vec::with_capacity(320);
            for t in 0..64 {
                let cp = &TERMS[t * 6..t * 6 + 6];
                let (y1, x1, y2, x2) = (isize::from(cp[0]), isize::from(cp[1]), isize::from(cp[2]), isize::from(cp[3]));
                let weight = cp[4];
                let grads = cp[5];
                let color = fc(cfarray, row + y1, col + x1);
                if fc(cfarray, row + y2, col + x2) != color {
                    continue;
                }
                let diag = if fc(cfarray, row, col + 1) == color && fc(cfarray, row + 1, col) == color { 2 } else { 1 };
                if (y1 - y2).abs() == diag && (x1 - x2).abs() == diag {
                    continue;
                }
                ipp.push(((y1 * w + x1) * 4 + color as isize) as i64);
                ipp.push(((y2 * w + x2) * 4 + color as isize) as i64);
                ipp.push(i64::from(((1i32 << weight) as f32).to_bits()));
                for g in 0..8 {
                    if grads & (1 << g) != 0 {
                        ipp.push(g);
                    }
                }
                ipp.push(-1);
            }
            ipp.push(i64::from(i32::MAX));
            for g in 0..8 {
                let y = CHOOD[g * 2];
                let x = CHOOD[g * 2 + 1];
                ipp.push(((y * w + x) * 4) as i64);
                let color = fc(cfarray, row, col);
                if fc(cfarray, row + y, col + x) != color && fc(cfarray, row + y * 2, col + x * 2) == color {
                    ipp.push(((y * w + x) * 8 + color as isize) as i64);
                } else {
                    ipp.push(0);
                }
            }
            code.push(ipp);
        }
    }

    let mut out = Rgb::new(width, height);
    if height > 4 && width > 4 {
        crate::parx::chunks_mut_enum(&mut out.green[2 * width..(height - 2) * width], width, |ri, grow| {
            let row = (ri + 2) as isize;
            for col in 2..w - 2 {
                let pix = (row * w + col) * 4;
                let px = |k: i64| image[u(pix + k as isize)];
                let mut color = fc(cfarray, row, col);
                let cd = &code[u((row & prow) * 2 + (col & pcol))];
                let mut ip = 0usize;
                let mut gval = [0.0f32; 8];
                while cd[ip] != i64::from(i32::MAX) {
                    let diff = (px(cd[ip]) - px(cd[ip + 1])).abs() * f32::from_bits(cd[ip + 2] as u32);
                    gval[cd[ip + 3] as usize] += diff;
                    ip += 5;
                    if cd[ip - 1] != -1 {
                        gval[cd[ip - 1] as usize] += diff;
                        ip += 1;
                    }
                }
                ip += 1;
                // librtprocess::min/max with eight arguments: min(min(a, b), min(rest...)).
                let mn = cmin(cmin(gval[0], gval[1]), cmin(cmin(gval[2], gval[3]), cmin(cmin(gval[4], gval[5]), cmin(gval[6], gval[7]))));
                let mx = cmax(cmax(gval[0], gval[1]), cmax(cmax(gval[2], gval[3]), cmax(cmax(gval[4], gval[5]), cmax(gval[6], gval[7]))));
                let thold = mn + mx * 0.5;
                let mut sum0 = 0.0f32;
                let mut sum1 = 0.0f32;
                let greenval = image[u(pix) + color as usize];
                let mut num = 0i32;
                if color & 1 != 0 {
                    color ^= 2;
                    for g in 0..8 {
                        if gval[g] <= thold {
                            if cd[ip + 1] != 0 {
                                sum0 += greenval + px(cd[ip + 1]);
                            }
                            sum1 += px(cd[ip] + i64::from(color));
                            num += 1;
                        }
                        ip += 2;
                    }
                    sum0 *= 0.5;
                } else {
                    for g in 0..8 {
                        if gval[g] <= thold {
                            if cd[ip + 1] != 0 {
                                sum0 += greenval + px(cd[ip + 1]);
                            }
                            sum1 += px(cd[ip] + 1) + px(cd[ip] + 3);
                            num += 1;
                        }
                        ip += 2;
                    }
                }
                grow[u(col)] = greenval + (sum1 - sum0) / (2 * num) as f32;
            }
        });
        if height > 6 {
            interpolate_rows_redblue(raw, cfarray, &mut out, 3, height - 3);
        }
    }

    // Border with the second green merged into the first (three colour array).
    let mut bordercfa = [[0u32; 2]; 2];
    for i in 0..2 {
        for j in 0..2 {
            bordercfa[i][j] = if cfarray[i][j] & 1 != 0 { 1 } else { cfarray[i][j] };
        }
    }
    bayerborder_demosaic(width, height, 3, raw, &mut out, &bordercfa)?;
    Ok(out)
}
