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
use crate::{CfArray, Error, Rgb, cmax, fc, intp, lim01, sqr, validate_bayer_cfa};

const TILE_BORDER: isize = 9;
const RCD_BORDER: isize = 9;
const TS: isize = 194;
const TSN: isize = TS - 2 * TILE_BORDER;
const EPS: f32 = 1e-5;
const EPSSQ: f32 = 1e-10;
const SCALE: f32 = 65536.0;

/// Demosaic `raw` (values in [0, 65535]) with RCD.
pub fn rcd_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let (w, h) = (width as isize, height as isize);
    let num_th = h / TSN + isize::from(h % TSN != 0);
    let num_tw = w / TSN + isize::from(w % TSN != 0);
    let (w1, w2, w3, w4) = (TS, 2 * TS, 3 * TS, 4 * TS);
    let tsz = (TS * TS) as usize;
    let mut cfa = vec![0.0f32; tsz];
    let mut rgb = [vec![0.0f32; tsz], vec![0.0f32; tsz], vec![0.0f32; tsz]];
    let mut vh_dir = vec![0.0f32; tsz];
    // `PQ_Dir` and `lpf` share one buffer in the C++ (their lifetimes do not overlap).
    let mut pq_dir = vec![0.0f32; tsz / 2];
    let mut p_hpf = vec![0.0f32; tsz / 2];
    let mut q_hpf = vec![0.0f32; tsz / 2];
    let mut buffer_v = [vec![0.0f32; (TS - 8) as usize], vec![0.0f32; (TS - 8) as usize], vec![0.0f32; (TS - 8) as usize]];
    let mut buffer_h = vec![0.0f32; (TS - 6) as usize];
    let mut out = Rgb::new(width, height);
    let u = |i: isize| i as usize;

    for tr in 0..num_th {
        for tc in 0..num_tw {
            let row_start = tr * TSN;
            let row_end = (row_start + TS).min(h);
            if row_start + RCD_BORDER == row_end - RCD_BORDER {
                continue;
            }
            let col_start = tc * TSN;
            let col_end = (col_start + TS).min(w);
            if col_start + RCD_BORDER == col_end - RCD_BORDER {
                continue;
            }
            let tile_rows = (row_end - row_start).min(TS);
            let tile_cols = (col_end - col_start).min(TS);

            for row in row_start..row_end {
                let c0 = fc(cfarray, row, col_start) as usize;
                let c1 = fc(cfarray, row, col_start + 1) as usize;
                let mut indx = u((row - row_start) * TS);
                for col in col_start..col_end {
                    let v = lim01(raw[u(row * w + col)] / SCALE);
                    rgb[c1][indx] = v;
                    rgb[c0][indx] = v;
                    cfa[indx] = v;
                    indx += 1;
                }
            }

            // Step 1.1: square of the vertical colour difference high pass filter (rows 3, 4).
            let vhp = |cfa: &[f32], indx: isize| -> f32 {
                sqr(((cfa[u(indx - w3)] - cfa[u(indx - w1)]) - cfa[u(indx + w1)] + cfa[u(indx + w3)])
                    - 3.0 * (cfa[u(indx - w2)] + cfa[u(indx + w2)])
                    + 6.0 * cfa[u(indx)])
            };
            for row in 3..(tile_rows - 3).min(5) {
                for col in 4..tile_cols - 4 {
                    buffer_v[u(row - 3)][u(col - 4)] = vhp(&cfa, row * TS + col);
                }
            }

            // Step 1.2: vertical and horizontal directional discrimination strength.
            let (mut v0, mut v1, mut v2) = (0usize, 1usize, 2usize);
            for row in 4..tile_rows - 4 {
                for col in 3..tile_cols - 3 {
                    let indx = row * TS + col;
                    buffer_h[u(col - 3)] = sqr(((cfa[u(indx - 3)] - cfa[u(indx - 1)]) - cfa[u(indx + 1)] + cfa[u(indx + 3)])
                        - 3.0 * (cfa[u(indx - 2)] + cfa[u(indx + 2)])
                        + 6.0 * cfa[u(indx)]);
                }
                for col in 4..tile_cols - 4 {
                    buffer_v[v2][u(col - 4)] = vhp(&cfa, (row + 1) * TS + col);
                }
                for col in 4..tile_cols - 4 {
                    let indx = row * TS + col;
                    let k = u(col - 4);
                    let v_stat = cmax(EPSSQ, buffer_v[v0][k] + buffer_v[v1][k] + buffer_v[v2][k]);
                    let h_stat = cmax(EPSSQ, buffer_h[k] + buffer_h[k + 1] + buffer_h[k + 2]);
                    vh_dir[u(indx)] = v_stat / (v_stat + h_stat);
                }
                // rotate from (row0, row1, row2) to (row1, row2, row0)
                std::mem::swap(&mut v0, &mut v2);
                std::mem::swap(&mut v0, &mut v1);
            }

            // Step 2: low pass filter at the red and blue sites (half-resolution buffer).
            {
                let lpf = &mut pq_dir;
                for row in 2..tile_rows - 2 {
                    let mut col = 2 + (fc(cfarray, row, 0) & 1) as isize;
                    let mut indx = row * TS + col;
                    let mut lpindx = indx / 2;
                    while col < tile_cols - 2 {
                        lpf[u(lpindx)] = cfa[u(indx)]
                            + 0.5 * (cfa[u(indx - w1)] + cfa[u(indx + w1)] + cfa[u(indx - 1)] + cfa[u(indx + 1)])
                            + 0.25 * (cfa[u(indx - w1 - 1)] + cfa[u(indx - w1 + 1)] + cfa[u(indx + w1 - 1)] + cfa[u(indx + w1 + 1)]);
                        col += 2;
                        indx += 2;
                        lpindx += 1;
                    }
                }
            }

            // Step 3: green at the red and blue sites.
            {
                let lpf = &pq_dir;
                for row in 4..tile_rows - 4 {
                    let mut col = 4 + (fc(cfarray, row, 0) & 1) as isize;
                    let mut indx = row * TS + col;
                    let mut lpindx = indx / 2;
                    while col < tile_cols - 4 {
                        let a = |d: isize| cfa[u(indx + d)];
                        let cfai = a(0);
                        let n_grad =
                            EPS + ((a(-w1) - a(w1)).abs() + (cfai - a(-w2)).abs()) + ((a(-w1) - a(-w3)).abs() + (a(-w2) - a(-w4)).abs());
                        let s_grad =
                            EPS + ((a(-w1) - a(w1)).abs() + (cfai - a(w2)).abs()) + ((a(w1) - a(w3)).abs() + (a(w2) - a(w4)).abs());
                        let w_grad = EPS + ((a(-1) - a(1)).abs() + (cfai - a(-2)).abs()) + ((a(-1) - a(-3)).abs() + (a(-2) - a(-4)).abs());
                        let e_grad = EPS + ((a(-1) - a(1)).abs() + (cfai - a(2)).abs()) + ((a(1) - a(3)).abs() + (a(2) - a(4)).abs());

                        let lpfi = lpf[u(lpindx)];
                        let n_est = a(-w1) * (lpfi + lpfi) / (EPS + lpfi + lpf[u(lpindx - w1)]);
                        let s_est = a(w1) * (lpfi + lpfi) / (EPS + lpfi + lpf[u(lpindx + w1)]);
                        let w_est = a(-1) * (lpfi + lpfi) / (EPS + lpfi + lpf[u(lpindx - 1)]);
                        let e_est = a(1) * (lpfi + lpfi) / (EPS + lpfi + lpf[u(lpindx + 1)]);

                        let v_est = (s_grad * n_est + n_grad * s_est) / (n_grad + s_grad);
                        let h_est = (w_grad * e_est + e_grad * w_est) / (e_grad + w_grad);

                        let central = vh_dir[u(indx)];
                        let neigh = 0.25
                            * ((vh_dir[u(indx - w1 - 1)] + vh_dir[u(indx - w1 + 1)])
                                + (vh_dir[u(indx + w1 - 1)] + vh_dir[u(indx + w1 + 1)]));
                        let disc = if (0.5 - central).abs() < (0.5 - neigh).abs() { neigh } else { central };
                        rgb[1][u(indx)] = intp(disc, h_est, v_est);
                        col += 2;
                        indx += 2;
                        lpindx += 1;
                    }
                }
            }

            // Step 4.0: square of the P/Q diagonal colour difference high pass filter.
            for row in 3..tile_rows - 3 {
                let mut col = 3;
                let mut indx = row * TS + col;
                let mut indx2 = indx / 2;
                while col < tile_cols - 3 {
                    let a = |d: isize| cfa[u(indx + d)];
                    p_hpf[u(indx2)] =
                        sqr(((a(-w3 - 3) - a(-w1 - 1)) - a(w1 + 1) + a(w3 + 3)) - 3.0 * (a(-w2 - 2) + a(w2 + 2)) + 6.0 * a(0));
                    q_hpf[u(indx2)] =
                        sqr(((a(-w3 + 3) - a(-w1 + 1)) - a(w1 - 1) + a(w3 - 3)) - 3.0 * (a(-w2 + 2) + a(w2 - 2)) + 6.0 * a(0));
                    col += 2;
                    indx += 2;
                    indx2 += 1;
                }
            }

            // Step 4.1: P/Q diagonal discrimination strength.
            for row in 4..tile_rows - 4 {
                let mut col = 4 + (fc(cfarray, row, 0) & 1) as isize;
                let indx = row * TS + col;
                let mut indx2 = indx / 2;
                let mut indx3 = (indx - w1 - 1) / 2;
                let mut indx4 = (indx + w1 - 1) / 2;
                while col < tile_cols - 4 {
                    let p_stat = cmax(EPSSQ, p_hpf[u(indx3)] + p_hpf[u(indx2)] + p_hpf[u(indx4 + 1)]);
                    let q_stat = cmax(EPSSQ, q_hpf[u(indx3 + 1)] + q_hpf[u(indx2)] + q_hpf[u(indx4)]);
                    pq_dir[u(indx2)] = p_stat / (p_stat + q_stat);
                    col += 2;
                    indx2 += 1;
                    indx3 += 1;
                    indx4 += 1;
                }
            }

            // Step 4.2: red and blue at the blue and red sites.
            for row in 4..tile_rows - 4 {
                let mut col = 4 + (fc(cfarray, row, 0) & 1) as isize;
                let mut indx = row * TS + col;
                let c = (2 - fc(cfarray, row, col)) as usize;
                let mut pqindx = indx / 2;
                let mut pqindx2 = (indx - w1 - 1) / 2;
                let mut pqindx3 = (indx + w1 - 1) / 2;
                while col < tile_cols - 4 {
                    let central = pq_dir[u(pqindx)];
                    let neigh = 0.25 * (pq_dir[u(pqindx2)] + pq_dir[u(pqindx2 + 1)] + pq_dir[u(pqindx3)] + pq_dir[u(pqindx3 + 1)]);
                    let disc = if (0.5 - central).abs() < (0.5 - neigh).abs() { neigh } else { central };
                    let rc = |d: isize| rgb[c][u(indx + d)];
                    let rg = |d: isize| rgb[1][u(indx + d)];
                    let nw_grad = EPS + (rc(-w1 - 1) - rc(w1 + 1)).abs() + (rc(-w1 - 1) - rc(-w3 - 3)).abs() + (rg(0) - rg(-w2 - 2)).abs();
                    let ne_grad = EPS + (rc(-w1 + 1) - rc(w1 - 1)).abs() + (rc(-w1 + 1) - rc(-w3 + 3)).abs() + (rg(0) - rg(-w2 + 2)).abs();
                    let sw_grad = EPS + (rc(-w1 + 1) - rc(w1 - 1)).abs() + (rc(w1 - 1) - rc(w3 - 3)).abs() + (rg(0) - rg(w2 - 2)).abs();
                    let se_grad = EPS + (rc(-w1 - 1) - rc(w1 + 1)).abs() + (rc(w1 + 1) - rc(w3 + 3)).abs() + (rg(0) - rg(w2 + 2)).abs();
                    let nw_est = rc(-w1 - 1) - rg(-w1 - 1);
                    let ne_est = rc(-w1 + 1) - rg(-w1 + 1);
                    let sw_est = rc(w1 - 1) - rg(w1 - 1);
                    let se_est = rc(w1 + 1) - rg(w1 + 1);
                    let p_est = (nw_grad * se_est + se_grad * nw_est) / (nw_grad + se_grad);
                    let q_est = (ne_grad * sw_est + sw_grad * ne_est) / (ne_grad + sw_grad);
                    let v = rg(0) + intp(disc, q_est, p_est);
                    rgb[c][u(indx)] = v;
                    col += 2;
                    indx += 2;
                    pqindx += 1;
                    pqindx2 += 1;
                    pqindx3 += 1;
                }
            }

            // Step 4.3: red and blue at the green sites.
            for row in 4..tile_rows - 4 {
                let mut col = 4 + (fc(cfarray, row, 1) & 1) as isize;
                let mut indx = row * TS + col;
                while col < tile_cols - 4 {
                    let central = vh_dir[u(indx)];
                    let neigh = 0.25
                        * ((vh_dir[u(indx - w1 - 1)] + vh_dir[u(indx - w1 + 1)]) + (vh_dir[u(indx + w1 - 1)] + vh_dir[u(indx + w1 + 1)]));
                    let disc = if (0.5 - central).abs() < (0.5 - neigh).abs() { neigh } else { central };
                    let g = |d: isize| rgb[1][u(indx + d)];
                    let rgb1 = g(0);
                    let n1 = EPS + (rgb1 - g(-w2)).abs();
                    let s1 = EPS + (rgb1 - g(w2)).abs();
                    let w1v = EPS + (rgb1 - g(-2)).abs();
                    let e1 = EPS + (rgb1 - g(2)).abs();
                    let (rgb1mw1, rgb1pw1, rgb1m1, rgb1p1) = (g(-w1), g(w1), g(-1), g(1));
                    for c in [0usize, 2] {
                        let p = |d: isize| rgb[c][u(indx + d)];
                        let sn_abs = (p(-w1) - p(w1)).abs();
                        let ew_abs = (p(-1) - p(1)).abs();
                        let n_grad = n1 + sn_abs + (p(-w1) - p(-w3)).abs();
                        let s_grad = s1 + sn_abs + (p(w1) - p(w3)).abs();
                        let w_grad = w1v + ew_abs + (p(-1) - p(-3)).abs();
                        let e_grad = e1 + ew_abs + (p(1) - p(3)).abs();
                        let n_est = p(-w1) - rgb1mw1;
                        let s_est = p(w1) - rgb1pw1;
                        let w_est = p(-1) - rgb1m1;
                        let e_est = p(1) - rgb1p1;
                        let v_est = (n_grad * s_est + s_grad * n_est) / (n_grad + s_grad);
                        let h_est = (e_grad * w_est + w_grad * e_est) / (e_grad + w_grad);
                        rgb[c][u(indx)] = rgb1 + intp(disc, h_est, v_est);
                    }
                    col += 2;
                    indx += 2;
                }
            }

            // The outermost tiles use the RCD border, the inner ones the tile border.
            let first_vertical = row_start + if tr == 0 { RCD_BORDER } else { TILE_BORDER };
            let last_vertical = row_end - if tr == num_th - 1 { RCD_BORDER } else { TILE_BORDER };
            let first_horizontal = col_start + if tc == 0 { RCD_BORDER } else { TILE_BORDER };
            let last_horizontal = col_end - if tc == num_tw - 1 { RCD_BORDER } else { TILE_BORDER };
            for row in first_vertical..last_vertical {
                for col in first_horizontal..last_horizontal {
                    let idx = u((row - row_start) * TS + col - col_start);
                    let k = u(row * w + col);
                    out.red[k] = cmax(0.0, rgb[0][idx] * SCALE);
                    out.green[k] = cmax(0.0, rgb[1][idx] * SCALE);
                    out.blue[k] = cmax(0.0, rgb[2][idx] * SCALE);
                }
            }
        }
    }
    bayerborder_demosaic(width, height, RCD_BORDER as usize, raw, &mut out, cfarray)?;
    Ok(out)
}
