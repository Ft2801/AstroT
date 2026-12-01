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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

//! librtprocess `hphd_demosaic`: Heterogeneity-Projection Hard-Decision. A high-pass
//! "heterogeneity" map is computed vertically then horizontally and classifies every pixel as
//! horizontal (1), vertical (2) or undecided (other values); green is interpolated accordingly,
//! red and blue by `interpolate_row_redblue`, and a 4 pixel frame by
//! [`bayerborder_demosaic`](crate::border::bayerborder_demosaic).
//!
//! The vertical pass handles the columns eight at a time with a pairwise summation of the
//! nine-tap mean and deviation; the `width mod 8` remaining columns use the sequential sum of
//! the scalar loop. Both orders are kept. Pixels of the outer 5 columns keep the unclassified
//! vertical value, as in the C++.

use crate::border::bayerborder_demosaic;
use crate::vng4::interpolate_rows_redblue;
use crate::{CfArray, Error, Rgb, cmax, fc, sqr, validate_bayer_cfa};

fn hp(raw: &[f32], at: impl Fn(isize) -> usize) -> f32 {
    let r = |d: isize| raw[at(d)];
    ((r(-5) - r(5)) - 8.0 * (r(-4) - r(4)) + 27.0 * (r(-3) - r(3)) - 48.0 * (r(-2) - r(2)) + 42.0 * (r(-1) - r(1))).abs()
}

/// Pairwise nine-tap mean and deviation (`((t0 + t1) + (t2 + t3)) + ...`).
fn avg_dev_pairwise(t: impl Fn(isize) -> f32) -> (f32, f32) {
    let avg = ((t(-4) + t(-3)) + (t(-2) + t(-1)) + (t(0) + t(1)) + (t(2) + t(3)) + t(4)) / 9.0;
    let s = |d: isize| sqr(t(d) - avg);
    let dev = cmax(0.001, (s(-4) + s(-3)) + (s(-2) + s(-1)) + (s(0) + s(1)) + (s(2) + s(3)) + s(4));
    (avg, dev)
}

fn hphd_vertical(raw: &[f32], hpmap: &mut [f32], w: isize, h: isize) {
    if w <= 0 || h <= 10 {
        return;
    }
    let u = |k: isize| k as usize;
    let width = u(w);
    let height = u(h);
    const NUM_COLS: isize = 8;
    let full_end = (w - 7).max(0);
    let full_groups = ((full_end + NUM_COLS - 1) / NUM_COLS) * NUM_COLS;
    let mut hpmap_t = vec![0.0f32; width * height];

    let process_col = |k: isize, col_out: &mut [f32], temp: &mut [f32], avg: &mut [f32], dev: &mut [f32]| {
        temp.fill(0.0);
        avg.fill(0.0);
        dev.fill(0.0);
        for i in 5..h - 5 {
            temp[u(i)] = hp(raw, |d| u((i + d) * w + k));
        }
        if k < full_groups {
            for j in 4..h - 4 {
                let (a, dv) = avg_dev_pairwise(|d| temp[u(j + d)]);
                avg[u(j)] = a;
                dev[u(j)] = dv;
            }
        } else {
            for j in 4..h - 4 {
                let t = |d: isize| temp[u(j + d)];
                let a = (t(-4) + t(-3) + t(-2) + t(-1) + t(0) + t(1) + t(2) + t(3) + t(4)) / 9.0;
                let s = |d: isize| sqr(t(d) - a);
                avg[u(j)] = a;
                dev[u(j)] = cmax(0.001, s(-4) + s(-3) + s(-2) + s(-1) + s(0) + s(1) + s(2) + s(3) + s(4));
            }
        }
        for j in 5..h - 5 {
            let avg_l = avg[u(j - 1)];
            let avg_r = avg[u(j + 1)];
            let dev_l = dev[u(j - 1)];
            let dev_r = dev[u(j + 1)];
            col_out[u(j)] = avg_l + (avg_r - avg_l) * dev_l / (dev_l + dev_r);
        }
    };

    if hpmap_t.len() < crate::parx::MIN_LEN {
        let (mut temp, mut avg, mut dev) = (vec![0.0f32; height], vec![0.0f32; height], vec![0.0f32; height]);
        for (k, col_out) in hpmap_t.chunks_exact_mut(height).enumerate() {
            process_col(k as isize, col_out, &mut temp, &mut avg, &mut dev);
        }
    } else {
        use rayon::prelude::*;
        hpmap_t.par_chunks_exact_mut(height).enumerate().for_each_init(
            || (vec![0.0f32; height], vec![0.0f32; height], vec![0.0f32; height]),
            |(temp, avg, dev), (k, col_out)| {
                crate::parx::simd(|| process_col(k as isize, col_out, temp, avg, dev));
            },
        );
    }

    crate::parx::chunks_mut_enum(&mut hpmap[5 * width..(height - 5) * width], width, |ri, drow| {
        let j = ri + 5;
        for (k, slot) in drow.iter_mut().enumerate() {
            *slot = hpmap_t[k * height + j];
        }
    });
}

fn hphd_horizontal(raw: &[f32], hpmap: &mut [f32], w: isize, h: isize) {
    let width = w as usize;
    if width == 0 || h <= 0 {
        return;
    }
    let u = |k: isize| k as usize;
    let process_row = |i: isize, hp_row: &mut [f32], temp: &mut [f32], avg: &mut [f32], dev: &mut [f32]| {
        for j in 5..w - 5 {
            temp[u(j)] = hp(raw, |d| u(i * w + j + d));
        }
        for j in 4..w - 4 {
            let (a, dv) = avg_dev_pairwise(|d| temp[u(j + d)]);
            avg[u(j)] = a;
            dev[u(j)] = dv;
        }
        for j in 5..w - 5 {
            let (avg_l, avg_r, dev_l, dev_r) = (avg[u(j - 1)], avg[u(j + 1)], dev[u(j - 1)], dev[u(j + 1)]);
            let hpv = avg_l + (avg_r - avg_l) * dev_l / (dev_l + dev_r);
            let old = hp_row[u(j)];
            hp_row[u(j)] = if old < 0.8 * hpv {
                2.0
            } else if hpv < 0.8 * old {
                1.0
            } else {
                0.0
            };
        }
    };
    if hpmap.len() < crate::parx::MIN_LEN {
        let mut temp = vec![0.0f32; width];
        let mut avg = vec![0.0f32; width];
        let mut dev = vec![0.0f32; width];
        crate::parx::simd(|| {
            for (i, hp_row) in hpmap.chunks_exact_mut(width).enumerate() {
                process_row(i as isize, hp_row, &mut temp, &mut avg, &mut dev);
            }
        });
    } else {
        use rayon::prelude::*;
        hpmap.par_chunks_exact_mut(width).enumerate().for_each_init(
            || (vec![0.0f32; width], vec![0.0f32; width], vec![0.0f32; width]),
            |(temp, avg, dev), (i, hp_row)| {
                crate::parx::simd(|| process_row(i as isize, hp_row, temp, avg, dev));
            },
        );
    }
}

/// Demosaic `raw` (values in [0, 65535]) with HPHD.
pub fn hphd_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let (w, h) = (width as isize, height as isize);
    let u = |k: isize| k as usize;
    let mut hpmap = vec![0.0f32; width * height];
    hphd_vertical(raw, &mut hpmap, w, h);
    hphd_horizontal(raw, &mut hpmap, w, h);

    let mut out = Rgb::new(width, height);
    const EPS: f32 = 0.001;
    let r = |i: isize, j: isize| raw[u(i * w + j)];
    let e = |base: f32, d1: f32, d2: f32, d3: f32, d4: f32| 1.0 / (base + (d1.abs() + d2.abs()) + (d3.abs() + d4.abs()) * 0.5);
    if height > 6 && width > 6 {
        crate::parx::chunks_mut_enum(&mut out.green[3 * width..(height - 3) * width], width, |ri, grow| {
            let i = (ri + 3) as isize;
            for j in 3..w - 3 {
                let k = u(i * w + j);
                if fc(cfarray, i, j) & 1 != 0 {
                    grow[u(j)] = r(i, j);
                    continue;
                }
                let hm = hpmap[k];
                let e_n = |dy: f32| {
                    e(dy, r(i - 1, j) - r(i - 3, j), r(i, j) - r(i - 2, j), r(i, j - 1) - r(i - 2, j - 1), r(i, j + 1) - r(i - 2, j + 1))
                };
                let e_s = |dy: f32| {
                    e(dy, r(i + 1, j) - r(i + 3, j), r(i, j) - r(i + 2, j), r(i, j - 1) - r(i + 2, j - 1), r(i, j + 1) - r(i + 2, j + 1))
                };
                let e_e = |dx: f32| {
                    e(dx, r(i, j + 3) - r(i, j + 1), r(i, j + 2) - r(i, j), r(i - 1, j + 2) - r(i - 1, j), r(i + 1, j + 2) - r(i + 1, j))
                };
                let e_w = |dx: f32| {
                    e(dx, r(i, j - 3) - r(i, j - 1), r(i, j - 2) - r(i, j), r(i - 1, j - 2) - r(i - 1, j), r(i + 1, j - 2) - r(i + 1, j))
                };
                grow[u(j)] = if hm == 1.0 {
                    let g2 = r(i, j + 1) - r(i, j + 2) * 0.5;
                    let g4 = r(i, j - 1) - r(i, j - 2) * 0.5;
                    let dx = EPS + (r(i, j + 1) - r(i, j - 1)).abs();
                    let e2 = e_e(dx);
                    let e4 = e_w(dx);
                    r(i, j) * 0.5 + (e2 * g2 + e4 * g4) / (e2 + e4)
                } else if hm == 2.0 {
                    let g1 = r(i - 1, j) - r(i - 2, j) * 0.5;
                    let g3 = r(i + 1, j) - r(i + 2, j) * 0.5;
                    let dy = EPS + (r(i + 1, j) - r(i - 1, j)).abs();
                    let e1 = e_n(dy);
                    let e3 = e_s(dy);
                    r(i, j) * 0.5 + (e1 * g1 + e3 * g3) / (e1 + e3)
                } else {
                    let g1 = r(i - 1, j) - r(i - 2, j) * 0.5;
                    let g2 = r(i, j + 1) - r(i, j + 2) * 0.5;
                    let g3 = r(i + 1, j) - r(i + 2, j) * 0.5;
                    let g4 = r(i, j - 1) - r(i, j - 2) * 0.5;
                    let dx = EPS + (r(i, j + 1) - r(i, j - 1)).abs();
                    let dy = EPS + (r(i + 1, j) - r(i - 1, j)).abs();
                    let e1 = e_n(dy);
                    let e2 = e_e(dx);
                    let e3 = e_s(dy);
                    let e4 = e_w(dx);
                    r(i, j) * 0.5 + ((e1 * g1 + e2 * g2) + (e3 * g3 + e4 * g4)) / (e1 + e2 + e3 + e4)
                };
            }
        });
        if height > 8 {
            interpolate_rows_redblue(raw, cfarray, &mut out, 4, height - 4);
        }
    }
    bayerborder_demosaic(width, height, 4, raw, &mut out, cfarray)?;
    Ok(out)
}
