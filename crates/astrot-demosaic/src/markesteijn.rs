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
// This file is derived from or incorporates code from librtprocess
// (https://github.com/CarVac/librtprocess), licensed under GPL-3.0-or-later.
// Copyright (c) 2018 Carlo Vaccari; Copyright (c) 2019 Ingo Weyrich;
// original copyright (C) the RawTherapee contributors. Modified by Fabio Tempera
// (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The CIELab variant of librtprocess's Markesteijn X-Trans demosaicer with the pass count the engine
//! takes from `com.pref.debayer.xtrans_passes` (one pass by default, up to four). This is a port
//! of the pinned librtprocess `markesteijn.cc` and `border.cc`; the single-pass path is the one
//! the engine uses out of the box, the multi-pass one keeps eight directional estimates and hands
//! them to the same homogeneity vote.
//!
//! The port keeps the 114-pixel working tiles, 16-pixel overlap, four directional estimates,
//! green min/max constraints, CIELab directional costs and 5x5 homogeneity vote. The C++ SIMD
//! loops are expressed as scalar loops while preserving their SSE2 byte-saturation and
//! scratch-buffer alias semantics; CIELab retains x86 SSE2 lookup-index rounding for its 104
//! SIMD-covered columns, with the final two columns using the C++ `+0.5`/truncate path.
//! Processing is single-threaded, like the pinned the engine build of librtprocess.

use std::sync::OnceLock;

use crate::{Error, Rgb, XtransCfa, cmax, cmin};

const TS: usize = 114;
const TSH: usize = TS / 2;
const ND: usize = 4;
const LAB_W: usize = TS - 8;
const LAB_H: usize = TS - 8;
const DRV_W: usize = TS - 10;
const DRV_H: usize = TS - 10;
const TILE_AREA: usize = TS * TS;
const LAB_AREA: usize = LAB_W * LAB_H;
const DRV_AREA: usize = DRV_W * DRV_H;
const LUT_LEN: usize = 0x14000;

#[derive(Clone, Copy, Default)]
struct MinMax {
    min: f32,
    max: f32,
}

#[inline]
fn color_at(cfa: &XtransCfa, row: isize, col: isize) -> usize {
    cfa[row.rem_euclid(6) as usize][col.rem_euclid(6) as usize] as usize
}

#[inline]
fn is_green(cfa: &XtransCfa, row: isize, col: isize) -> bool {
    (cfa[row.rem_euclid(3) as usize][col.rem_euclid(3) as usize] & 1) != 0
}

/// The validation performed by librtprocess `validateXtransCfa`.
pub fn validate_xtrans_cfa(cfa: &XtransCfa) -> bool {
    let mut count = [0usize; 3];
    for row in cfa {
        for &colour in row {
            if colour > 2 {
                return false;
            }
            count[colour as usize] += 1;
        }
    }
    if count != [8, 20, 8] {
        return false;
    }
    for r in 0..6 {
        let mut row_count = [0usize; 3];
        let mut col_count = [0usize; 3];
        for c in 0..6 {
            row_count[cfa[r][c] as usize] += 1;
            col_count[cfa[c][r] as usize] += 1;
        }
        if row_count[0] != row_count[2] || !(1..=2).contains(&row_count[0]) || row_count[1] + 2 * row_count[0] != 6 {
            return false;
        }
        if col_count[0] != col_count[2] || !(1..=2).contains(&col_count[0]) || col_count[1] + 2 * col_count[0] != 6 {
            return false;
        }
    }
    for r in 1..5 {
        for c in 1..5 {
            if cfa[r][c] == 1 {
                let mut cross = [0usize; 3];
                cross[cfa[r - 1][c] as usize] += 1;
                cross[cfa[r + 1][c] as usize] += 1;
                cross[cfa[r][c - 1] as usize] += 1;
                cross[cfa[r][c + 1] as usize] += 1;
                if cross[0] != cross[2] || (cross[0] != 1 && cross[0] != 2) || (cross[0] == 2 && cfa[r][c - 1] != cfa[r][c + 1]) {
                    return false;
                }
            }
        }
    }
    true
}

/// Compile the engine's 36-character X-Trans filter string into librtprocess's `xtrans[6][6]`.
/// `flip` is `!top_down`; `flip_offset` is the image height modulo six, exactly as in
/// `compile_XTrans_pattern` in the engine. Pattern offsets are applied after the row flip.
pub fn compile_xtrans_pattern(pattern: &str, flip: bool, flip_offset: usize, x_offset: i64, y_offset: i64) -> Option<XtransCfa> {
    let bytes = pattern.as_bytes();
    if bytes.len() != 36 {
        return None;
    }
    let mut source = [0u8; 36];
    source.copy_from_slice(bytes);
    if flip {
        let original = source;
        crate::parx::chunks_mut_enum(&mut (source)[..], 6, |row, row_out| {
            if row >= 6 {
                return;
            }
            let from_row = (5 + 6 - row + flip_offset % 6) % 6;
            for col in 0..6 {
                row_out[col] = original[from_row * 6 + col];
            }
        });
    }
    let xo = x_offset.rem_euclid(6) as usize;
    let yo = y_offset.rem_euclid(6) as usize;
    let mut cfa = [[0u32; 6]; 6];
    for row in 0..6 {
        for col in 0..6 {
            let value = match source[row * 6 + col].to_ascii_uppercase() {
                b'R' => 0,
                b'G' => 1,
                b'B' => 2,
                _ => return None,
            };
            cfa[(row + yo) % 6][(col + xo) % 6] = value;
        }
    }
    validate_xtrans_cfa(&cfa).then_some(cfa)
}

#[inline]
fn raw_offset(raw: &[f32], base: usize, offset: isize) -> f32 {
    raw[(base as isize + offset) as usize]
}

#[inline]
fn rgb_offset(rgb: &[[f32; 3]], direction: usize, row: usize, col: usize, offset: isize, channel: usize) -> f32 {
    let base = (direction * TILE_AREA + row * TS + col) as isize;
    rgb[(base + offset) as usize][channel]
}

#[inline]
fn set_rgb_offset(rgb: &mut [[f32; 3]], direction: usize, row: usize, col: usize, offset: isize, channel: usize, value: f32) {
    let base = (direction * TILE_AREA + row * TS + col) as isize;
    rgb[(base + offset) as usize][channel] = value;
}

#[inline]
fn green_bound(value: f32, bound: MinMax) -> f32 {
    cmax(bound.min, cmin(value, bound.max))
}

fn make_hex_maps(cfa: &XtransCfa, width: usize) -> ([[[[isize; 8]; 3]; 3]; 2], usize, usize) {
    const ORTH: [i16; 12] = [1, 0, 0, 1, -1, 0, 0, -1, 1, 0, 0, 1];
    const PATT: [[i16; 16]; 2] =
        [[0, 1, 0, -1, 2, 0, -1, 0, 1, 1, 1, -1, 0, 0, 0, 0], [0, 1, 0, -2, 1, 0, -2, 0, 1, 1, -2, -2, 1, -1, -1, 1]];
    let mut hex = [[[[0isize; 8]; 3]; 3]; 2];
    let (mut solitary_row, mut solitary_col) = (0usize, 0usize);
    for row in 0..3 {
        for col in 0..3 {
            let green = usize::from(is_green(cfa, row as isize, col as isize));
            let mut ng = 0usize;
            for d in (0..10).step_by(2) {
                if is_green(cfa, row as isize + ORTH[d] as isize + 6, col as isize + ORTH[d + 2] as isize + 6) {
                    ng = 0;
                } else {
                    ng += 1;
                }
                if ng == 4 {
                    solitary_row = row;
                    solitary_col = col;
                }
                if ng == green + 1 {
                    for c in 0..8 {
                        let v = ORTH[d] as isize * PATT[green][c * 2] as isize + ORTH[d + 1] as isize * PATT[green][c * 2 + 1] as isize;
                        let h = ORTH[d + 2] as isize * PATT[green][c * 2] as isize + ORTH[d + 3] as isize * PATT[green][c * 2 + 1] as isize;
                        let index = c ^ ((green * 2) & d);
                        hex[0][row][col][index] = h + v * width as isize;
                        hex[1][row][col][index] = h + v * TS as isize;
                    }
                }
            }
        }
    }
    (hex, solitary_row, solitary_col)
}

fn cbrt_lut() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let eps = 216.0f64 / 24389.0f64;
        let kappa = 24389.0f64 / 27.0f64;
        (0..LUT_LEN)
            .map(|i| {
                let r = i as f64 / 65535.0;
                if r > eps { r.cbrt() as f32 } else { ((kappa * r + 16.0) / 116.0) as f32 }
            })
            .collect()
    })
}

fn xyz_camera() -> [[f32; 3]; 3] {
    const XYZ_RGB: [[f32; 3]; 3] = [[0.412453, 0.357580, 0.180423], [0.212671, 0.715160, 0.072169], [0.019334, 0.119193, 0.950227]];
    const D65: [f32; 3] = [0.950456, 1.0, 1.088754];
    let rgb_cam = [[1.0f32; 4]; 3];
    let mut xyz_cam = [[0.0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut k = 0;
            while k < 3 {
                xyz_cam[i][j] += XYZ_RGB[i][k] * rgb_cam[k][j] / D65[i];
                k += 1;
            }
        }
    }
    xyz_cam
}

/// CIELab conversion for one direction's tile. The first 104 positions of each 106-wide row
/// are covered by the librtprocess SSE2 path on x86_64 (nearest-even index); the final two use
/// its scalar `xyz += 0.5; (int)xyz` path.
fn cielab_tile(rgb: &[[f32; 3]], direction: usize, rows: usize, lab: &mut [f32], xyz_cam: &[[f32; 3]; 3], lut: &[f32]) {
    for row in 0..rows {
        for col in 0..LAB_W {
            let pix = rgb[direction * TILE_AREA + (row + 4) * TS + col + 4];
            let index = if cfg!(target_arch = "x86_64") && col < LAB_W - 2 {
                let x = pix[0] * xyz_cam[0][0] + pix[1] * xyz_cam[0][1] + pix[2] * xyz_cam[0][2];
                let y = pix[0] * xyz_cam[1][0] + pix[1] * xyz_cam[1][1] + pix[2] * xyz_cam[1][2];
                let z = pix[0] * xyz_cam[2][0] + pix[1] * xyz_cam[2][1] + pix[2] * xyz_cam[2][2];
                [x.round_ties_even() as isize, y.round_ties_even() as isize, z.round_ties_even() as isize]
            } else {
                let mut xyz = [0.5f32; 3];
                for c in 0..3 {
                    xyz[0] += xyz_cam[0][c] * pix[c];
                    xyz[1] += xyz_cam[1][c] * pix[c];
                    xyz[2] += xyz_cam[2][c] * pix[c];
                }
                [xyz[0] as isize, xyz[1] as isize, xyz[2] as isize]
            };
            let x = lut[index[0].clamp(0, LUT_LEN as isize - 1) as usize];
            let y = lut[index[1].clamp(0, LUT_LEN as isize - 1) as usize];
            let z = lut[index[2].clamp(0, LUT_LEN as isize - 1) as usize];
            let offset = row * LAB_W + col;
            lab[offset] = 116.0 * y - 16.0;
            lab[LAB_AREA + offset] = 500.0 * (x - y);
            lab[2 * LAB_AREA + offset] = 200.0 * (y - z);
        }
    }
}

#[inline]
fn store_green_bound(bounds: &mut [MinMax], lab_scratch: &mut [f32], index: usize, min: f32, max: f32) {
    bounds[index] = MinMax { min, max };
    lab_scratch[index * 2] = min;
    lab_scratch[index * 2 + 1] = max;
}

fn interpolate_green_bounds(
    width: usize,
    raw: &[f32],
    cfa: &XtransCfa,
    lab_scratch: &mut [f32],
    hex: &[[[[isize; 8]; 3]; 3]; 2],
    right_shift: &[bool; 3],
    top: usize,
    left: usize,
    mrow: usize,
    mcol: usize,
    bounds: &mut [MinMax],
) {
    for row in top..mrow {
        let mut left_start = left;
        while left_start < mcol && is_green(cfa, row as isize, left_start as isize) {
            left_start += 1;
        }
        let col_offset = if right_shift[row % 3] { 3 } else { 1 + (color_at(cfa, row as isize, left_start as isize + 1) & 1) };
        if col_offset == 3 {
            let offsets = &hex[0][row % 3][left_start % 3];
            let mut col = left_start;
            while col < mcol {
                let base = row * width + col;
                let mut min_value = f32::MAX;
                let mut max_value = 0.0f32;
                for &off in offsets.iter().take(6) {
                    let value = raw_offset(raw, base, off);
                    min_value = if min_value < value { min_value } else { value };
                    max_value = if max_value > value { max_value } else { value };
                }
                let index = (row - top) * TSH + ((col - left) >> 1);
                store_green_bound(bounds, lab_scratch, index, min_value, max_value);
                col += col_offset;
            }
        } else {
            let mut col = left_start;
            if col_offset == 2 {
                let offsets = &hex[0][row % 3][col % 3];
                let base = row * width + col;
                let mut min_value = f32::MAX;
                let mut max_value = 0.0f32;
                for &off in offsets.iter().take(6) {
                    let value = raw_offset(raw, base, off);
                    min_value = if min_value < value { min_value } else { value };
                    max_value = if max_value > value { max_value } else { value };
                }
                let index = (row - top) * TSH + ((col - left) >> 1);
                store_green_bound(bounds, lab_scratch, index, min_value, max_value);
                col += 2;
            }
            let offsets = &hex[0][row % 3][col % 3];
            while col < mcol - 1 {
                let base = row * width + col;
                let mut min_value = f32::MAX;
                let mut max_value = 0.0f32;
                for &off in offsets.iter().take(6) {
                    let value = raw_offset(raw, base, off);
                    min_value = if min_value < value { min_value } else { value };
                    max_value = if max_value > value { max_value } else { value };
                }
                let a = (row - top) * TSH + ((col - left) >> 1);
                let b = (row - top) * TSH + ((col + 1 - left) >> 1);
                store_green_bound(bounds, lab_scratch, a, min_value, max_value);
                store_green_bound(bounds, lab_scratch, b, min_value, max_value);
                col += 3;
            }
            if col < mcol {
                let base = row * width + col;
                let mut min_value = f32::MAX;
                let mut max_value = 0.0f32;
                for &off in offsets.iter().take(6) {
                    let value = raw_offset(raw, base, off);
                    min_value = if min_value < value { min_value } else { value };
                    max_value = if max_value > value { max_value } else { value };
                }
                let index = (row - top) * TSH + ((col - left) >> 1);
                store_green_bound(bounds, lab_scratch, index, min_value, max_value);
            }
        }
    }
}

fn interpolate_initial_green(
    width: usize,
    raw: &[f32],
    cfa: &XtransCfa,
    hex: &[[[[isize; 8]; 3]; 3]; 2],
    right_shift: &[bool; 3],
    top: usize,
    left: usize,
    mrow: usize,
    mcol: usize,
    bounds: &[MinMax],
    rgb: &mut [[f32; 3]],
) {
    for row in top..mrow {
        let mut left_start = left;
        while left_start < mcol && is_green(cfa, row as isize, left_start as isize) {
            left_start += 1;
        }
        let mut col_offset = if right_shift[row % 3] { 3 } else { 1 + (color_at(cfa, row as isize, left_start as isize + 1) & 1) };
        if col_offset == 3 {
            let offsets = &hex[0][row % 3][left_start % 3];
            let mut col = left_start;
            while col < mcol {
                let base = row * width + col;
                let color = green_estimates(raw, base, offsets);
                let bound = bounds[(row - top) * TSH + ((col - left) >> 1)];
                for d in 0..4 {
                    let i = d * TILE_AREA + (row - top) * TS + (col - left);
                    rgb[i][1] = green_bound(color[d], bound);
                }
                col += col_offset;
            }
        } else {
            let hex0 = hex[0][row % 3][left_start % 3];
            let hex1 = hex[0][row % 3][(left_start + col_offset) % 3];
            let mut hex_index = 0usize;
            let mut col = left_start;
            while col < mcol {
                let offsets = if hex_index == 0 { &hex0 } else { &hex1 };
                let base = row * width + col;
                let color = green_estimates(raw, base, offsets);
                let bound = bounds[(row - top) * TSH + ((col - left) >> 1)];
                for d in 0..4 {
                    let direction = d ^ 1;
                    let i = direction * TILE_AREA + (row - top) * TS + (col - left);
                    rgb[i][1] = green_bound(color[d], bound);
                }
                col += col_offset;
                col_offset ^= 3;
                hex_index ^= 1;
            }
        }
    }
}

#[inline]
fn green_estimates(raw: &[f32], base: usize, hex: &[isize; 8]) -> [f32; 4] {
    let pix = |off: isize| raw_offset(raw, base, off);
    let color0 = 0.6796875f32 * (pix(hex[1]) + pix(hex[0])) - 0.1796875f32 * (pix(2 * hex[1]) + pix(2 * hex[0]));
    let color1 = 0.87109375f32 * pix(hex[3]) + pix(hex[2]) * 0.12890625f32 + 0.359375f32 * (pix(0) - pix(-hex[2]));
    let color2 =
        0.640625f32 * pix(hex[4]) + 0.359375f32 * pix(-2 * hex[4]) + 0.12890625f32 * (2.0f32 * pix(0) - pix(3 * hex[4]) - pix(-3 * hex[4]));
    let color3 =
        0.640625f32 * pix(hex[5]) + 0.359375f32 * pix(-2 * hex[5]) + 0.12890625f32 * (2.0f32 * pix(0) - pix(3 * hex[5]) - pix(-3 * hex[5]));
    [color0, color1, color2, color3]
}

fn interpolate_solitary_green(
    cfa: &XtransCfa,
    solitary_row: usize,
    solitary_col: usize,
    top: usize,
    left: usize,
    mrow: usize,
    mcol: usize,
    base: usize,
    rgb: &mut [[f32; 3]],
) {
    let mut row = ((top as isize - solitary_row as isize + 4) / 3 * 3 + solitary_row as isize) as usize;
    let start_col = ((left as isize - solitary_col as isize + 4) / 3 * 3 + solitary_col as isize) as usize;
    while row < mrow - 2 {
        let mut col = start_col;
        let mut h = color_at(cfa, row as isize, col as isize + 1);
        while col < mcol - 2 {
            let local_row = row - top;
            let local_col = col - left;
            let mut diff = [0.0f32; 6];
            let mut dcolor = [[0.0f32; 6]; 3];
            let mut i = 1isize;
            for d in 0..6 {
                let source_direction = if d < 2 { d } else { (d + 2) / 2 };
                for c in 0..2 {
                    let offset = i << c;
                    let opposite = -offset;
                    let first = rgb_offset(rgb, source_direction, local_row, local_col, offset, 1);
                    let first_m = rgb_offset(rgb, source_direction, local_row, local_col, opposite, 1);
                    let g = rgb_offset(rgb, source_direction, local_row, local_col, 0, 1)
                        + rgb_offset(rgb, source_direction, local_row, local_col, 0, 1)
                        - first
                        - first_m;
                    dcolor[h][d] = g
                        + rgb_offset(rgb, source_direction, local_row, local_col, offset, h)
                        + rgb_offset(rgb, source_direction, local_row, local_col, opposite, h);
                    if d > 1 {
                        let delta = rgb_offset(rgb, source_direction, local_row, local_col, offset, 1)
                            - rgb_offset(rgb, source_direction, local_row, local_col, opposite, 1)
                            - rgb_offset(rgb, source_direction, local_row, local_col, offset, h)
                            + rgb_offset(rgb, source_direction, local_row, local_col, opposite, h);
                        diff[d] += delta * delta + g * g;
                    }
                    h ^= 2;
                }
                if d > 2 && d & 1 == 1 && diff[d - 1] < diff[d] {
                    dcolor[0][d] = dcolor[0][d - 1];
                    dcolor[2][d] = dcolor[2][d - 1];
                }
                if d & 1 == 1 || d < 2 {
                    let direction = if d < 2 { d } else { d.div_ceil(2) };
                    for channel in [0usize, 2] {
                        let value = 0.5f32 * dcolor[channel][d];
                        let index = (base + direction) * TILE_AREA + local_row * TS + local_col;
                        rgb[index][channel] = value;
                    }
                }
                i ^= (TS ^ 1) as isize;
                h ^= 2;
            }
            col += 3;
            h ^= 2;
        }
        row += 3;
    }
}

fn interpolate_red_blue(
    cfa: &XtransCfa,
    solitary_row: usize,
    right_shift: &[bool; 3],
    top: usize,
    left: usize,
    mrow: usize,
    mcol: usize,
    base: usize,
    rgb: &mut [[f32; 3]],
) {
    let mut row = top + 3;
    while row < mrow - 3 {
        let mut left_start = left + 3;
        while left_start < mcol - 1 && is_green(cfa, row as isize, left_start as isize) {
            left_start += 1;
        }
        let mut col_offset = if right_shift[row % 3] { 3 } else { 1 };
        let axis = if (row as isize - solitary_row as isize).rem_euclid(3) != 0 { TS } else { 1 };
        let other_axis = 3 * (axis ^ TS ^ 1);
        if col_offset == 3 {
            let mut f = 2 - color_at(cfa, row as isize, left_start as isize);
            let mut col = left_start;
            while col < mcol - 3 {
                let local_row = row - top;
                let local_col = col - left;
                for direction in 0..ND {
                    let direction = base + direction;
                    let use_axis = if direction > 1 || ((direction ^ axis) & 1) != 0 {
                        axis as isize
                    } else {
                        let center = rgb_offset(rgb, direction, local_row, local_col, 0, 1);
                        let grad_axis = (center - rgb_offset(rgb, direction, local_row, local_col, axis as isize, 1)).abs()
                            + (center - rgb_offset(rgb, direction, local_row, local_col, -(axis as isize), 1)).abs();
                        let grad_other = (center - rgb_offset(rgb, direction, local_row, local_col, other_axis as isize, 1)).abs()
                            + (center - rgb_offset(rgb, direction, local_row, local_col, -(other_axis as isize), 1)).abs();
                        if grad_axis < 2.0f32 * grad_other { axis as isize } else { other_axis as isize }
                    };
                    let value = rgb_offset(rgb, direction, local_row, local_col, 0, 1)
                        + 0.5f32
                            * (rgb_offset(rgb, direction, local_row, local_col, use_axis, f)
                                + rgb_offset(rgb, direction, local_row, local_col, -use_axis, f)
                                - rgb_offset(rgb, direction, local_row, local_col, use_axis, 1)
                                - rgb_offset(rgb, direction, local_row, local_col, -use_axis, 1));
                    set_rgb_offset(rgb, direction, local_row, local_col, 0, f, value);
                }
                col += col_offset;
                f ^= 2;
            }
        } else {
            col_offset = if color_at(cfa, row as isize, left_start as isize + 1) == 1 { 2 } else { 1 };
            let mut f = 2 - color_at(cfa, row as isize, left_start as isize);
            let mut col = left_start;
            while col < mcol - 3 {
                let local_row = row - top;
                let local_col = col - left;
                for direction in 0..ND {
                    let direction = base + direction;
                    let use_axis = if direction > 1 || ((direction ^ axis) & 1) != 0 {
                        axis as isize
                    } else {
                        let center = rgb_offset(rgb, direction, local_row, local_col, 0, 1);
                        let grad_axis = (center - rgb_offset(rgb, direction, local_row, local_col, axis as isize, 1)).abs()
                            + (center - rgb_offset(rgb, direction, local_row, local_col, -(axis as isize), 1)).abs();
                        let grad_other = (center - rgb_offset(rgb, direction, local_row, local_col, other_axis as isize, 1)).abs()
                            + (center - rgb_offset(rgb, direction, local_row, local_col, -(other_axis as isize), 1)).abs();
                        if grad_axis < 2.0f32 * grad_other { axis as isize } else { other_axis as isize }
                    };
                    let value = rgb_offset(rgb, direction, local_row, local_col, 0, 1)
                        + 0.5f32
                            * (rgb_offset(rgb, direction, local_row, local_col, use_axis, f)
                                + rgb_offset(rgb, direction, local_row, local_col, -use_axis, f)
                                - rgb_offset(rgb, direction, local_row, local_col, use_axis, 1)
                                - rgb_offset(rgb, direction, local_row, local_col, -use_axis, 1));
                    set_rgb_offset(rgb, direction, local_row, local_col, 0, f, value);
                }
                col += col_offset;
                col_offset ^= 3;
                f ^= col_offset & 2;
            }
        }
        row += 1;
    }
}

fn fill_two_by_two_green(
    cfa: &XtransCfa,
    solitary_row: usize,
    solitary_col: usize,
    top: usize,
    left: usize,
    mrow: usize,
    mcol: usize,
    base: usize,
    rgb: &mut [[f32; 3]],
    hex: &[[[[isize; 8]; 3]; 3]; 2],
) {
    let mut top_start = top + 2;
    while top_start < mrow - 2 && (top_start as isize - solitary_row as isize).rem_euclid(3) == 0 {
        top_start += 1;
    }
    let mut left_start = left + 2;
    while left_start < mcol - 2 && (left_start as isize - solitary_col as isize).rem_euclid(3) == 0 {
        left_start += 1;
    }
    let col_offset_start = 2 - (color_at(cfa, top_start as isize, left_start as isize + 1) & 1);
    let mut row = top_start;
    while row < mrow - 2 {
        if (row as isize - solitary_row as isize).rem_euclid(3) != 0 {
            let hex0 = hex[1][row % 3][left_start % 3];
            let hex1 = hex[1][row % 3][(left_start + col_offset_start) % 3];
            let mut col = left_start;
            let mut col_offset = col_offset_start;
            let mut hex_index = 0usize;
            while col < mcol - 2 {
                let offsets = if hex_index == 0 { &hex0 } else { &hex1 };
                let local_row = row - top;
                let local_col = col - left;
                for (direction_offset, rgb_direction) in [(0usize, 0usize), (2usize, 1usize)] {
                    let rgb_direction = base + rgb_direction;
                    let a = offsets[direction_offset];
                    let b = offsets[direction_offset + 1];
                    if a + b != 0 {
                        let g = 3.0f32 * rgb_offset(rgb, rgb_direction, local_row, local_col, 0, 1)
                            - 2.0f32 * rgb_offset(rgb, rgb_direction, local_row, local_col, a, 1)
                            - rgb_offset(rgb, rgb_direction, local_row, local_col, b, 1);
                        for channel in [0usize, 2usize] {
                            let value = (g
                                + 2.0f32 * rgb_offset(rgb, rgb_direction, local_row, local_col, a, channel)
                                + rgb_offset(rgb, rgb_direction, local_row, local_col, b, channel))
                                * 0.33333333f32;
                            set_rgb_offset(rgb, rgb_direction, local_row, local_col, 0, channel, value);
                        }
                    } else {
                        let g = 2.0f32 * rgb_offset(rgb, rgb_direction, local_row, local_col, 0, 1)
                            - rgb_offset(rgb, rgb_direction, local_row, local_col, a, 1)
                            - rgb_offset(rgb, rgb_direction, local_row, local_col, b, 1);
                        for channel in [0usize, 2usize] {
                            let value = (g
                                + rgb_offset(rgb, rgb_direction, local_row, local_col, a, channel)
                                + rgb_offset(rgb, rgb_direction, local_row, local_col, b, channel))
                                * 0.5f32;
                            set_rgb_offset(rgb, rgb_direction, local_row, local_col, 0, channel, value);
                        }
                    }
                }
                col += col_offset;
                col_offset ^= 3;
                hex_index ^= 1;
            }
        }
        row += 1;
    }
}

/// The green of the second and later passes, `if (pass)` of the reference: every pixel that is
/// not green takes a value from the green of the previous pass, taken at twice the hex distance,
/// and clamped to the bounds of the first pass.
#[allow(clippy::too_many_arguments)]
fn interpolate_recomputed_green(
    cfa: &XtransCfa,
    right_shift: &[bool; 3],
    hex: &[[[[isize; 8]; 3]; 3]; 2],
    top: usize,
    left: usize,
    mrow: usize,
    mcol: usize,
    bounds: &[MinMax],
    base: usize,
    rgb: &mut [[f32; 3]],
) {
    let mut row = top + 2;
    while row < mrow - 2 {
        let mut left_start = left + 2;
        while left_start < mcol - 2 && is_green(cfa, row as isize, left_start as isize) {
            left_start += 1;
        }
        let col_offset = if right_shift[row % 3] { 3 } else { 1 + (color_at(cfa, row as isize, left_start as isize + 1) & 1) };
        let local_row = row - top;
        if col_offset == 3 {
            let mut f = color_at(cfa, row as isize, left_start as isize);
            let offsets = hex[1][row % 3][left_start % 3];
            let mut col = left_start;
            while col < mcol - 2 {
                let local_col = col - left;
                for d in 3..6 {
                    let direction = base + (d - 2);
                    let bound = bounds[local_row * TSH + (local_col >> 1)];
                    let here = rgb_offset(rgb, direction, local_row, local_col, 0, f);
                    let value = 0.33333333f32
                        * (rgb_offset(rgb, direction, local_row, local_col, -2 * offsets[d], 1)
                            + 2.0f32
                                * (rgb_offset(rgb, direction, local_row, local_col, offsets[d], 1)
                                    - rgb_offset(rgb, direction, local_row, local_col, offsets[d], f))
                            - rgb_offset(rgb, direction, local_row, local_col, -2 * offsets[d], f))
                        + here;
                    let green = green_bound(value, bound);
                    set_rgb_offset(rgb, direction, local_row, local_col, 0, 1, green);
                }
                col += col_offset;
                f ^= 2;
            }
        } else {
            let mut col_offset = col_offset;
            let mut f = color_at(cfa, row as isize, left_start as isize);
            let hex_mod = [hex[1][row % 3][left_start % 3], hex[1][row % 3][(left_start + col_offset) % 3]];
            let mut col = left_start;
            let mut hex_index = 0usize;
            while col < mcol - 2 {
                let local_col = col - left;
                let offsets = hex_mod[hex_index];
                for d in 3..6 {
                    let direction = base + ((d - 2) ^ 1);
                    let bound = bounds[local_row * TSH + (local_col >> 1)];
                    let here = rgb_offset(rgb, direction, local_row, local_col, 0, f);
                    let value = 0.33333333f32
                        * (rgb_offset(rgb, direction, local_row, local_col, -2 * offsets[d], 1)
                            + 2.0f32
                                * (rgb_offset(rgb, direction, local_row, local_col, offsets[d], 1)
                                    - rgb_offset(rgb, direction, local_row, local_col, offsets[d], f))
                            - rgb_offset(rgb, direction, local_row, local_col, -2 * offsets[d], f))
                        + here;
                    let green = green_bound(value, bound);
                    set_rgb_offset(rgb, direction, local_row, local_col, 0, 1, green);
                }
                col += col_offset;
                col_offset ^= 3;
                f ^= col_offset & 2;
                hex_index ^= 1;
            }
        }
        row += 1;
    }
}

fn direction_derivatives(lab: &[f32], drv: &mut [f32], direction: usize, mrow: usize, mcol: usize) {
    const DIR_OFFSETS: [isize; 4] = [1, TS as isize, TS as isize + 1, TS as isize - 1];
    // `int f = dir[d & 3]`: the eight directions of a multi-pass run reuse the four of the first
    let lab_direction = DIR_OFFSETS[direction & 3];
    let offset = if lab_direction == 1 { 1 } else { lab_direction - 8 };
    for row in 5..mrow.saturating_sub(5) {
        for col in 5..mcol.saturating_sub(5) {
            let local = (row - 4) * LAB_W + (col - 4);
            let l = local as isize;
            let g = 2.0f32 * lab[local] - lab[(l + offset) as usize] - lab[(l - offset) as usize];
            let a0 = LAB_AREA + local;
            let b0 = 2 * LAB_AREA + local;
            let da = 2.0f32 * lab[a0] - lab[(a0 as isize + offset) as usize] - lab[(a0 as isize - offset) as usize] + g * 2.1551724f32;
            let db = 2.0f32 * lab[b0] - lab[(b0 as isize + offset) as usize] - lab[(b0 as isize - offset) as usize] - g * 0.86206896f32;
            let i = direction * DRV_AREA + (row - 5) * DRV_W + (col - 5);
            drv[i] = g * g + da * da + db * db;
        }
    }
}

fn build_homogeneity_maps(drv: &[f32], homo: &mut [u8], mrow: usize, mcol: usize, ndir: usize) {
    for row in 6..mrow.saturating_sub(6) {
        for col in 6..mcol.saturating_sub(6) {
            let centre = (row - 5) * DRV_W + (col - 5);
            let mut threshold = drv[centre];
            for direction in 1..ndir {
                let v = drv[direction * DRV_AREA + centre];
                threshold = if v < threshold { v } else { threshold };
            }
            threshold *= 8.0f32;
            for direction in 0..ndir {
                let plane = direction * TILE_AREA;
                let mut count = 0u8;
                for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        let p = (row as isize + dy - 5) * DRV_W as isize + (col as isize + dx - 5);
                        if drv[direction * DRV_AREA + p as usize] <= threshold {
                            count += 1;
                        }
                    }
                }
                homo[plane + row * TS + col] = count;
            }
        }
    }
}

#[inline]
fn write_scratch_byte(scratch: &mut [f32], byte_offset: usize, value: u8) {
    let word = byte_offset / 4;
    let byte = byte_offset % 4;
    let mut bytes = scratch[word].to_ne_bytes();
    bytes[byte] = value;
    scratch[word] = f32::from_ne_bytes(bytes);
}

fn build_homogeneity_sums(
    homo: &[u8],
    homosum: &mut [u8],
    homosummax: &mut [u8],
    scratch: &mut [f32],
    top: usize,
    left: usize,
    mrow: usize,
    mcol: usize,
    ndir: usize,
) {
    let row_start = top.min(8);
    let col_start = left.min(8);
    let end_col = mcol.saturating_sub(8);
    for row in row_start..mrow.saturating_sub(8) {
        // librtprocess's SSE2 path adds bytes with unsigned saturation in 16-column
        // blocks; its scalar tail accumulates in int and truncates to uint8_t.
        let vector_end = if row < mrow.saturating_sub(9) { end_col } else { mcol.saturating_sub(23) };
        let mut col = col_start;
        while col < vector_end {
            for lane in 0..16 {
                let x = col + lane;
                let out = row * TS + x;
                for direction in 0..ndir {
                    let mut sum = 0u16;
                    for dy in -2isize..=2 {
                        for dx in -2isize..=2 {
                            let p = (row as isize + dy) * TS as isize + x as isize + dx;
                            sum += homo[direction * TILE_AREA + p as usize] as u16;
                        }
                    }
                    homosum[direction * TILE_AREA + out] = sum.min(u8::MAX as u16) as u8;
                }
            }
            col += 16;
        }
        while col < end_col {
            let out = row * TS + col;
            for direction in 0..ndir {
                let mut sum = 0u16;
                for dy in -2isize..=2 {
                    for dx in -2isize..=2 {
                        let p = (row as isize + dy) * TS as isize + col as isize + dx;
                        sum += homo[direction * TILE_AREA + p as usize] as u16;
                    }
                }
                homosum[direction * TILE_AREA + out] = sum as u8;
            }
            col += 1;
        }
    }
    for row in row_start..mrow.saturating_sub(8) {
        let vector_end = if row < mrow.saturating_sub(9) { end_col } else { mcol.saturating_sub(23) };
        let mut col = col_start;
        while col < vector_end {
            for lane in 0..16 {
                let out = row * TS + col + lane;
                let mut maxval = homosum[out];
                for direction in 1..ndir {
                    maxval = maxval.max(homosum[direction * TILE_AREA + out]);
                }
                let value = maxval - (maxval >> 3);
                homosummax[out] = value;
                write_scratch_byte(scratch, (ndir - 1) * TILE_AREA + out, value);
            }
            col += 16;
        }
        while col < end_col {
            let out = row * TS + col;
            let mut maxval = homosum[out];
            for direction in 1..ndir {
                maxval = maxval.max(homosum[direction * TILE_AREA + out]);
            }
            let value = maxval - (maxval >> 3);
            homosummax[out] = value;
            write_scratch_byte(scratch, (ndir - 1) * TILE_AREA + out, value);
            col += 1;
        }
    }
}

fn xtrans_border(width: usize, height: usize, raw: &[f32], out: &mut Rgb, cfa: &XtransCfa) {
    const WEIGHT: [[f32; 3]; 3] = [[0.25, 0.5, 0.25], [0.5, 0.0, 0.5], [0.25, 0.5, 0.25]];
    const BORDER: usize = 8;
    crate::parx::simd(|| {
        for row in 0..height {
            let mut col = 0usize;
            while col < width {
                if width >= 2 * BORDER && col == BORDER && row >= BORDER && row < height.saturating_sub(BORDER) {
                    col = width.saturating_sub(BORDER);
                }
                let mut sum = [0.0f32; 6];
                let dy_start = if row == 0 { 0 } else { -1 };
                for dy in dy_start..=1 {
                    let y = row as isize + dy;
                    if y < 0 || y >= height as isize {
                        continue;
                    }
                    let dx_start = if col == 0 { 0 } else { -1 };
                    for dx in dx_start..=1 {
                        let x = col as isize + dx;
                        if x < 0 || x >= width as isize {
                            continue;
                        }
                        let colour = color_at(cfa, y, x);
                        let weight = WEIGHT[(dy + 1) as usize][(dx + 1) as usize];
                        sum[colour] += raw[y as usize * width + x as usize] * weight;
                        sum[colour + 3] += weight;
                    }
                }
                let index = row * width + col;
                let average = |channel: usize| if sum[channel + 3] > 0.0 { sum[channel] / sum[channel + 3] } else { raw[index] };
                match color_at(cfa, row as isize, col as isize) {
                    0 => {
                        out.red[index] = raw[index];
                        out.green[index] = average(1);
                        out.blue[index] = average(2);
                    }
                    1 => {
                        out.red[index] = average(0);
                        out.green[index] = raw[index];
                        out.blue[index] = average(2);
                    }
                    _ => {
                        out.red[index] = average(0);
                        out.green[index] = average(1);
                        out.blue[index] = raw[index];
                    }
                }
                col += 1;
            }
        }
    });
}

/// Demosaic one X-Trans CFA with librtprocess Markesteijn, the engine default one-pass
/// CIELab settings. `raw` is the row-major single-plane mosaic, in the scale the caller passes
/// to the engine's algorithm (WORD-like values for integer inputs, normalized-to-65535 floats for
/// F32 inputs).
pub fn markesteijn_demosaic(width: usize, height: usize, raw: &[f32], cfa: &XtransCfa) -> Result<Rgb, Error> {
    markesteijn_demosaic_passes(width, height, raw, cfa, 1)
}

/// `markesteijn_demosaic` of librtprocess with the `passes` argument the reference takes from
/// `com.pref.debayer.xtrans_passes`: one pass keeps the four directional estimates of the first
/// version, two and more passes keep eight (the four of the first pass and the four the second
/// pass interpolates from them) and let the homogeneity vote choose between them.
pub fn markesteijn_demosaic_passes(width: usize, height: usize, raw: &[f32], cfa: &XtransCfa, passes: usize) -> Result<Rgb, Error> {
    let passes = passes.clamp(1, 4);
    // `const int ndir = 4 << (passes > 1)` of the reference
    let ndir = if passes > 1 { ND * 2 } else { ND };
    if !validate_xtrans_cfa(cfa) {
        return Err(Error::WrongCfa);
    }
    if width == 0 || height == 0 || width.checked_mul(height) != Some(raw.len()) {
        return Err(Error::Size);
    }
    let mut out = Rgb::new(width, height);
    let (hex, solitary_row, solitary_col) = make_hex_maps(cfa, width);

    let mut right_shift = [false; 3];
    for row in 0..3 {
        let mut greens = 0usize;
        for col in 0..3 {
            greens += usize::from(is_green(cfa, row as isize, col as isize));
        }
        right_shift[row] = greens == 2;
    }
    let xyz_cam = xyz_camera();
    let cbrt = cbrt_lut();
    let mut tiles: Vec<(usize, usize)> = Vec::new();
    let mut top = 3usize;
    while top < height.saturating_sub(19) {
        let mut left = 3usize;
        while left < width.saturating_sub(19) {
            tiles.push((top, left));
            left += TS - 16;
        }
        top += TS - 16;
    }

    struct TileScratch {
        lab_scratch: Vec<f32>,
        bounds: Vec<MinMax>,
        rgb: Vec<[f32; 3]>,
        drv: Vec<f32>,
        homosum: Vec<u8>,
        homosummax: Vec<u8>,
    }
    let make_scratch = || TileScratch {
        lab_scratch: vec![0.0f32; 3 * LAB_AREA],
        bounds: vec![MinMax::default(); TS * TSH],
        rgb: vec![[0.0f32; 3]; ndir * TILE_AREA],
        drv: vec![0.0f32; ndir * DRV_AREA],
        homosum: vec![0u8; ndir * TILE_AREA],
        homosummax: vec![0u8; TILE_AREA],
    };

    let run_tile = |sc: &mut TileScratch, (top, left): (usize, usize)| -> (usize, usize, usize, usize, Vec<[f32; 3]>) {
        let mrow_abs = (top + TS).min(height - 3);
        let mcol_abs = (left + TS).min(width - 3);
        sc.bounds.fill(MinMax::default());
        sc.rgb.fill([0.0f32; 3]);
        sc.drv.fill(0.0f32);
        sc.homosum.fill(0u8);
        sc.homosummax.fill(0u8);

        interpolate_green_bounds(width, raw, cfa, &mut sc.lab_scratch, &hex, &right_shift, top, left, mrow_abs, mcol_abs, &mut sc.bounds);
        for row in top..mrow_abs {
            for col in left..mcol_abs {
                let colour = color_at(cfa, row as isize, col as isize);
                let sample = raw[row * width + col];
                let index = (row - top) * TS + col - left;
                sc.rgb[index][colour] = sample;
            }
        }
        for direction in 1..ND {
            let start = direction * TILE_AREA;
            sc.rgb.copy_within(0..TILE_AREA, start);
        }
        interpolate_initial_green(width, raw, cfa, &hex, &right_shift, top, left, mrow_abs, mcol_abs, &sc.bounds, &mut sc.rgb);

        let local_rows = mrow_abs - top;
        let local_cols = mcol_abs - left;
        // The passes of `markesteijn_demosaic`: the first one fills the four directional
        // estimates, every later one copies the previous result into the second half of the
        // buffer, re-derives its green and re-interpolates its colours. `base` is the first
        // direction the pass writes to, 0 and then four.
        let mut base = 0usize;
        for pass in 0..passes {
            if pass == 1 {
                base = ND;
                sc.rgb.copy_within(0..ND * TILE_AREA, ND * TILE_AREA);
            }
            if pass > 0 {
                interpolate_recomputed_green(cfa, &right_shift, &hex, top, left, mrow_abs, mcol_abs, &sc.bounds, base, &mut sc.rgb);
            }
            interpolate_solitary_green(cfa, solitary_row, solitary_col, top, left, mrow_abs, mcol_abs, base, &mut sc.rgb);
            interpolate_red_blue(cfa, solitary_row, &right_shift, top, left, mrow_abs, mcol_abs, base, &mut sc.rgb);
            fill_two_by_two_green(cfa, solitary_row, solitary_col, top, left, mrow_abs, mcol_abs, base, &mut sc.rgb, &hex);
        }

        let lab_rows = local_rows.saturating_sub(8);
        for direction in 0..ndir {
            cielab_tile(&sc.rgb, direction, lab_rows, &mut sc.lab_scratch, &xyz_cam, cbrt);
            direction_derivatives(&sc.lab_scratch, &mut sc.drv, direction, local_rows, local_cols);
        }
        let mut homo: Vec<u8> = sc.lab_scratch.iter().flat_map(|value| value.to_ne_bytes()).take(ndir * TILE_AREA).collect();
        build_homogeneity_maps(&sc.drv, &mut homo, local_rows, local_cols, ndir);
        for row in 6..local_rows.saturating_sub(6) {
            for col in 6..local_cols.saturating_sub(6) {
                for direction in 0..ndir {
                    let offset = direction * TILE_AREA + row * TS + col;
                    write_scratch_byte(&mut sc.lab_scratch, offset, homo[offset]);
                }
            }
        }

        let mut local_mrow = local_rows;
        let mut local_mcol = local_cols;
        if height - top < TS + 4 {
            local_mrow = height - top + 2;
        }
        if width - left < TS + 4 {
            local_mcol = width - left + 2;
        }
        build_homogeneity_sums(&homo, &mut sc.homosum, &mut sc.homosummax, &mut sc.lab_scratch, top, left, local_mrow, local_mcol, ndir);
        let row_start = top.min(8);
        let col_start = left.min(8);
        let row_end = local_mrow.saturating_sub(8);
        let col_end = local_mcol.saturating_sub(8);
        let patch_rows = row_end.saturating_sub(row_start);
        let patch_cols = col_end.saturating_sub(col_start);
        let mut patch = Vec::with_capacity(patch_rows * patch_cols);
        for row in row_start..row_end {
            for col in col_start..col_end {
                let pixel = row * TS + col;
                let threshold = sc.homosummax[pixel];
                let mut hm = [0u8; 8];
                for direction in 0..ND.min(ndir) {
                    hm[direction] = sc.homosum[direction * TILE_AREA + pixel];
                }
                for direction in ND..ndir {
                    hm[direction] = sc.homosum[direction * TILE_AREA + pixel];
                    if hm[direction - ND] < hm[direction] {
                        hm[direction - ND] = 0;
                    } else if hm[direction - ND] > hm[direction] {
                        hm[direction] = 0;
                    }
                }
                let mut sum = [0.0f32; 3];
                let mut count = 0.0f32;
                for direction in 0..ndir {
                    if hm[direction] >= threshold {
                        let sample = sc.rgb[direction * TILE_AREA + pixel];
                        sum[0] += sample[0];
                        sum[1] += sample[1];
                        sum[2] += sample[2];
                        count += 1.0;
                    }
                }
                patch.push([sum[0] / count, sum[1] / count, sum[2] / count]);
            }
        }
        (top + row_start, left + col_start, patch_rows, patch_cols, patch)
    };

    let patches: Vec<_> = if tiles.len() <= 1 {
        let mut sc = make_scratch();
        tiles.into_iter().map(|t| run_tile(&mut sc, t)).collect()
    } else {
        use rayon::prelude::*;
        tiles.into_par_iter().map_init(make_scratch, |sc, t| crate::parx::simd(|| run_tile(sc, t))).collect()
    };
    for (y0, x0, patch_rows, patch_cols, patch) in patches {
        for r in 0..patch_rows {
            let dst_base = (y0 + r) * width + x0;
            let src_base = r * patch_cols;
            for c in 0..patch_cols {
                let rgb = patch[src_base + c];
                out.red[dst_base + c] = rgb[0];
                out.green[dst_base + c] = rgb[1];
                out.blue[dst_base + c] = rgb[2];
            }
        }
    }
    xtrans_border(width, height, raw, &mut out, cfa);
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn canonical() -> XtransCfa {
        let pattern = "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG";
        compile_xtrans_pattern(pattern, false, 0, 0, 0).expect("the canonical Fuji X-Trans tile")
    }

    #[test]
    fn canonical_pattern_compiles_and_offsets_preserve_xtrans() {
        let base = canonical();
        assert!(validate_xtrans_cfa(&base));
        assert_eq!(base[0], [1, 1, 0, 1, 1, 2]);
        let shifted = compile_xtrans_pattern("GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG", false, 0, 1, 2).unwrap();
        assert!(validate_xtrans_cfa(&shifted));
        let flipped = compile_xtrans_pattern("GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG", true, 3, 0, 0).unwrap();
        assert!(validate_xtrans_cfa(&flipped));
    }

    #[test]
    fn rejects_non_xtrans_cfa() {
        let bad = [[0u32; 6]; 6];
        assert!(!validate_xtrans_cfa(&bad));
        assert_eq!(markesteijn_demosaic(12, 12, &[1.0; 144], &bad), Err(Error::WrongCfa));
    }

    #[test]
    fn constant_mosaic_stays_constant_through_markesteijn_and_border() {
        let cfa = canonical();
        let raw = vec![1234.5f32; 64 * 48];
        let out = markesteijn_demosaic(64, 48, &raw, &cfa).unwrap();
        assert!(out.red.iter().chain(&out.green).chain(&out.blue).all(|&v| v == 1234.5));
    }

    #[test]
    fn small_and_boundary_sized_images_are_finite() {
        let cfa = canonical();
        for (width, height) in [(1usize, 1usize), (2, 3), (7, 9), (15, 16), (16, 17), (23, 23), (24, 25), (64, 48)] {
            let raw: Vec<f32> = (0..width * height).map(|i| ((i * 37 % 251) as f32) / 250.0).collect();
            let out = markesteijn_demosaic(width, height, &raw, &cfa).unwrap();
            assert_eq!((out.width, out.height), (width, height));
            assert!(out.red.iter().chain(&out.green).chain(&out.blue).all(|value| value.is_finite()));
        }
        assert_eq!(markesteijn_demosaic(0, 0, &[], &cfa), Err(Error::Size));
        assert_eq!(markesteijn_demosaic(usize::MAX, 2, &[], &cfa), Err(Error::Size));
    }

    #[test]
    fn malformed_pattern_is_refused() {
        assert!(compile_xtrans_pattern("RGGB", false, 0, 0, 0).is_none());
    }
    #[test]
    fn one_pass_is_the_default_and_out_of_range_counts_are_clamped() {
        let cfa = canonical();
        let raw: Vec<f32> = (0..64 * 48).map(|i| ((i * 29 % 251) as f32) / 250.0 * 1000.0).collect();
        let one = markesteijn_demosaic(64, 48, &raw, &cfa).unwrap();
        let none = markesteijn_demosaic_passes(64, 48, &raw, &cfa, 0).unwrap();
        let five = markesteijn_demosaic_passes(64, 48, &raw, &cfa, 9).unwrap();
        let four = markesteijn_demosaic_passes(64, 48, &raw, &cfa, 4).unwrap();
        assert_eq!(one.red, none.red, "zero passes are one pass");
        assert_eq!(four.red, five.red, "five passes are four");
    }

    #[test]
    fn every_pass_count_keeps_a_constant_mosaic_constant() {
        let cfa = canonical();
        let raw = vec![1234.5f32; 64 * 48];
        for passes in 1..=4 {
            let out = markesteijn_demosaic_passes(64, 48, &raw, &cfa, passes).unwrap();
            assert!(out.red.iter().chain(&out.green).chain(&out.blue).all(|&v| v == 1234.5), "a flat field survives {passes} pass(es)");
        }
    }

    #[test]
    fn more_passes_change_the_colour_of_a_structured_mosaic() {
        let cfa = canonical();
        // a fine red and blue checkerboard under a green field: the second pass has something to
        // re-interpolate, so its result differs from the first one
        let (w, h) = (96usize, 72usize);
        let raw: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let colour = cfa[y % 6][x % 6];
                match colour {
                    1 => 800.0,
                    0 => 800.0 + 400.0 * ((x / 3 + y / 3) % 2) as f32,
                    _ => 800.0 - 400.0 * ((x / 3 + y / 3) % 2) as f32,
                }
            })
            .collect();
        let one = markesteijn_demosaic_passes(w, h, &raw, &cfa, 1).unwrap();
        let two = markesteijn_demosaic_passes(w, h, &raw, &cfa, 2).unwrap();
        let three = markesteijn_demosaic_passes(w, h, &raw, &cfa, 3).unwrap();
        for plane in [&one, &two, &three] {
            assert!(plane.red.iter().chain(&plane.green).chain(&plane.blue).all(|v| v.is_finite()));
        }
        let differing = one.red.iter().zip(&two.red).filter(|(a, b)| (*a - *b).abs() > 1e-3).count();
        assert!(differing > 0, "the second pass re-interpolates the colours");
        // the reference shifts the buffer once, at the second pass: every later pass re-derives
        // the colours of the same second half from the same first half, so three and four passes
        // repeat the run of two
        assert_eq!(two.red, three.red, "the reference does not move the buffer again");
        // the same input gives the same output, run after run
        let again = markesteijn_demosaic_passes(w, h, &raw, &cfa, 2).unwrap();
        assert_eq!(two.red, again.red);
        assert_eq!(two.green, again.green);
        assert_eq!(two.blue, again.blue);
    }

    #[test]
    fn the_measured_green_samples_survive_every_pass_count() {
        let cfa = canonical();
        let (w, h) = (72usize, 54usize);
        // only the green sites carry signal: red and blue sites are black, so the green of the
        // output at a green site can only be the measurement
        let raw: Vec<f32> = (0..w * h).map(|i| if cfa[(i / w) % 6][(i % w) % 6] == 1 { 500.0 } else { 0.0 }).collect();
        for passes in 1..=4 {
            let out = markesteijn_demosaic_passes(w, h, &raw, &cfa, passes).unwrap();
            for y in 10..h - 10 {
                for x in 10..w - 10 {
                    if cfa[y % 6][x % 6] == 1 {
                        let value = out.green[y * w + x];
                        assert!((value - 500.0).abs() < 1e-3, "green at ({x},{y}) with {passes} pass(es): {value}");
                    }
                }
            }
        }
    }
}
