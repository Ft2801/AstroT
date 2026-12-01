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
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use crate::sleef::{Lut, median9, xexpf, xlogf};
use crate::{CfArray, Error, Rgb, fc, lim, sqr, validate_bayer_cfa};

/// Demosaic `raw` (values in [0, 65535]) with LMMSE.
pub fn lmmse_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray, iterations: i32) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    const BA: isize = 4;
    let (w, h) = (width as isize, height as isize);
    let rr1 = h + 2 * BA;
    let cc1 = w + 2 * BA;
    let (w1, w2, w3, w4) = (cc1, 2 * cc1, 3 * cc1, 4 * cc1);
    let u = |k: isize| k as usize;

    // h_k = exp(-k^2 / 8) as float (glibc's correctly rounded values), normalised.
    let mut h0 = 1.0f32;
    let mut h1 = f32::from_bits(0x3f61_eb51);
    let mut h2 = f32::from_bits(0x3f1b_4598);
    let mut h3 = f32::from_bits(0x3ea6_38d9);
    let mut h4 = f32::from_bits(0x3e0a_9555);
    let hs = h0 + 2.0 * (h1 + h2 + h3 + h4);
    h0 /= hs;
    h1 /= hs;
    h2 /= hs;
    h3 /= hs;
    h4 /= hs;

    let (iter, passref) = if iterations <= 4 { ((iterations - 1).max(0), 0) } else { (3, iterations - 4) };
    let apply_gamma = iterations > 0;

    let plane = u(rr1 * cc1);
    let cc1_u = u(cc1);
    let rr1_u = u(rr1);
    let mut q0 = vec![0.0f32; plane];
    let mut q1 = vec![0.0f32; plane];
    let mut q2 = vec![0.0f32; plane];
    let mut q3 = vec![0.0f32; plane];
    let mut q4 = vec![0.0f32; plane];

    let mut gamtab = Lut::new(vec![0.0f32; 65536]);
    crate::parx::each_mut_enum(&mut (gamtab.data)[..], |i, g| {
        let x = i as f32 / 65535.0;
        *g = if apply_gamma {
            if x <= 0.001_867 { x * 17.0 } else { 1.044_445 * xexpf(xlogf(x) / 2.4) - 0.044_445 }
        } else {
            i as f32 / 65535.0
        };
    });

    if height > 0 && width > 0 {
        crate::parx::chunks_mut_enum(&mut q4[u(BA) * cc1_u..u(rr1 - BA) * cc1_u], cc1_u, |row, drow| {
            let srow = &raw[row * width..(row + 1) * width];
            for col in 0..width {
                drow[col + u(BA)] = gamtab.at(srow[col]);
            }
        });
    }

    use rayon::prelude::*;

    // G-R(B)
    if rr1 > 4 && cc1 > 4 {
        let start = 2 * cc1_u;
        let end = (rr1_u - 2) * cc1_u;
        q0[start..end].par_chunks_exact_mut(cc1_u).zip(q1[start..end].par_chunks_exact_mut(cc1_u)).enumerate().for_each(
            |(ri, (r0, r1))| {
                let rr = ri as isize + 2;
                // at the R(B) sites
                let mut cc = 2 + (fc(cfarray, rr, 2) & 1) as isize;
                while cc < cc1 - 2 {
                    let p = rr * cc1 + cc;
                    let r4 = |k: isize| q4[u(p + k)];
                    let v0 = 0.0625 * (r4(-w1 - 1) + r4(-w1 + 1) + r4(w1 - 1) + r4(w1 + 1)) + 0.25 * r4(0);
                    // horizontal
                    let mut x0 = -0.25 * (r4(-2) + r4(2)) + 0.5 * (r4(-1) + r4(0) + r4(1));
                    let y = v0 + 0.5 * x0;
                    x0 = if r4(0) > 1.75 * y { crate::ahd::median3(x0, r4(-1), r4(1)) } else { lim(x0, 0.0, 1.0) };
                    x0 -= r4(0);
                    // vertical
                    let mut x1 = -0.25 * (r4(-w2) + r4(w2)) + 0.5 * (r4(-w1) + r4(0) + r4(w1));
                    let y = v0 + 0.5 * x1;
                    x1 = if r4(0) > 1.75 * y { crate::ahd::median3(x1, r4(-w1), r4(w1)) } else { lim(x1, 0.0, 1.0) };
                    x1 -= r4(0);
                    r0[u(cc)] = x0;
                    r1[u(cc)] = x1;
                    cc += 2;
                }
                // at the G sites
                let mut ccc = 2 + (fc(cfarray, rr, 3) & 1) as isize;
                while ccc < cc1 - 2 {
                    let p = rr * cc1 + ccc;
                    let r4 = |k: isize| q4[u(p + k)];
                    let x0 = 0.25 * (r4(-2) + r4(2)) - 0.5 * (r4(-1) + r4(0) + r4(1));
                    let x1 = 0.25 * (r4(-w2) + r4(w2)) - 0.5 * (r4(-w1) + r4(0) + r4(w1));
                    let x0 = lim(x0, -1.0, 0.0) + r4(0);
                    let x1 = lim(x1, -1.0, 0.0) + r4(0);
                    r0[u(ccc)] = x0;
                    r1[u(ccc)] = x1;
                    ccc += 2;
                }
            },
        );
    }

    // Low pass filter on the colour differences.
    if rr1 > 8 && cc1 > 8 {
        let start = 4 * cc1_u;
        let end = (rr1_u - 4) * cc1_u;
        q2[start..end].par_chunks_exact_mut(cc1_u).zip(q3[start..end].par_chunks_exact_mut(cc1_u)).enumerate().for_each(
            |(ri, (r2, r3))| {
                let rr = ri as isize + 4;
                for cc in 4..cc1 - 4 {
                    let p = rr * cc1 + cc;
                    let a0 = |d: isize| q0[u(p + d)];
                    let a1 = |d: isize| q1[u(p + d)];
                    let x2 = h0 * a0(0) + h1 * (a0(-1) + a0(1)) + h2 * (a0(-2) + a0(2)) + h3 * (a0(-3) + a0(3)) + h4 * (a0(-4) + a0(4));
                    let x3 =
                        h0 * a1(0) + h1 * (a1(-w1) + a1(w1)) + h2 * (a1(-w2) + a1(w2)) + h3 * (a1(-w3) + a1(w3)) + h4 * (a1(-w4) + a1(w4));
                    r2[u(cc)] = x2;
                    r3[u(cc)] = x3;
                }
            },
        );

        // Interpolate G-R(B) at the R(B) sites.
        crate::parx::chunks_mut_enum(&mut q4[start..end], cc1_u, |ri, r4| {
            let rr = ri as isize + 4;
            let mut cc = 4 + (fc(cfarray, rr, 4) & 1) as isize;
            while cc < cc1 - 4 {
                let p = rr * cc1 + cc;
                let est = |filtered: &[f32], diff: &[f32], s: isize| -> (f32, f32) {
                    let mut pv = [0.0f32; 9];
                    for (k, v) in pv.iter_mut().enumerate() {
                        *v = filtered[u(p + (k as isize - 4) * s)];
                    }
                    let mu = (pv[0] + pv[1] + pv[2] + pv[3] + pv[4] + pv[5] + pv[6] + pv[7] + pv[8]) / 9.0;
                    let mut vx = 1e-7;
                    for v in pv {
                        vx += sqr(v - mu);
                    }
                    for (k, v) in pv.iter_mut().enumerate() {
                        *v -= diff[u(p + (k as isize - 4) * s)];
                    }
                    let mut vn = 1e-7;
                    for v in pv {
                        vn += sqr(v);
                    }
                    let x = (diff[u(p)] * vx + filtered[u(p)] * vn) / (vx + vn);
                    let var = vx * vn / (vx + vn);
                    (x, var)
                };
                let (xh, vh) = est(&q2, &q0, 1);
                let (xv, vv) = est(&q3, &q1, w1);
                r4[u(cc)] = (xh * vv + xv * vh) / (vh + vv);
                cc += 2;
            }
        });
    }

    // Copy the CFA values; green at the R and B sites.
    q0.par_chunks_exact_mut(cc1_u).zip(q1.par_chunks_exact_mut(cc1_u)).zip(q2.par_chunks_exact_mut(cc1_u)).enumerate().for_each(
        |(ri, ((r0, r1), r2))| {
            let rr = ri as isize;
            let row = rr - BA;
            let q4_row = &q4[ri * cc1_u..(ri + 1) * cc1_u];
            for cc in 0..cc1 {
                let col = cc - BA;
                let c = fc(cfarray, rr, cc) as usize;
                let v = if row >= 0 && row < h && col >= 0 && col < w { gamtab.at(raw[u(row * w + col)]) } else { 0.0 };
                match c {
                    0 => {
                        r0[u(cc)] = v;
                        r1[u(cc)] = v + q4_row[u(cc)];
                    }
                    1 => r1[u(cc)] = v,
                    _ => {
                        r2[u(cc)] = v;
                        r1[u(cc)] = v + q4_row[u(cc)];
                    }
                }
            }
        },
    );

    // Bilinear R/B at the G sites (reads only R/B sites of q0/q2, writes only G sites).
    // Reuse q3/q4 as read-only snapshots of q0/q2 to avoid extra allocations.
    if rr1 > 2 && cc1 > 2 {
        q3.copy_from_slice(&q0);
        q4.copy_from_slice(&q2);
        let start = cc1_u;
        let end = (rr1_u - 1) * cc1_u;
        q0[start..end].par_chunks_exact_mut(cc1_u).zip(q2[start..end].par_chunks_exact_mut(cc1_u)).enumerate().for_each(
            |(ri, (r0, r2))| {
                let rr = ri as isize + 1;
                let mut cc = 1 + (fc(cfarray, rr, 2) & 1) as isize;
                let c0 = fc(cfarray, rr, cc + 1) as usize;
                while cc < cc1 - 1 {
                    let p = rr * cc1 + cc;
                    let src_c0 = if c0 == 0 { &q3 } else { &q4 };
                    let src_c1 = if c0 == 0 { &q4 } else { &q3 };
                    let xh = q1[u(p)] + 0.5 * (src_c0[u(p - 1)] - q1[u(p - 1)] + src_c0[u(p + 1)] - q1[u(p + 1)]);
                    let xv = q1[u(p)] + 0.5 * (src_c1[u(p - w1)] - q1[u(p - w1)] + src_c1[u(p + w1)] - q1[u(p + w1)]);
                    if c0 == 0 {
                        r0[u(cc)] = xh;
                        r2[u(cc)] = xv;
                    } else {
                        r2[u(cc)] = xh;
                        r0[u(cc)] = xv;
                    }
                    cc += 2;
                }
            },
        );

        // R/B at the B/R sites (reads only G sites of q0/q2, writes only B/R sites).
        q3.copy_from_slice(&q0);
        q4.copy_from_slice(&q2);
        q0[start..end].par_chunks_exact_mut(cc1_u).zip(q2[start..end].par_chunks_exact_mut(cc1_u)).enumerate().for_each(
            |(ri, (r0, r2))| {
                let rr = ri as isize + 1;
                let mut cc = 1 + (fc(cfarray, rr, 1) & 1) as isize;
                let c = (2 - fc(cfarray, rr, cc)) as usize;
                let src_c = if c == 0 { &q3 } else { &q4 };
                let dst_c = if c == 0 { r0 } else { r2 };
                while cc < cc1 - 1 {
                    let p = rr * cc1 + cc;
                    let x = q1[u(p)]
                        + 0.25
                            * (src_c[u(p - w1)] - q1[u(p - w1)] + src_c[u(p - 1)] - q1[u(p - 1)] + src_c[u(p + 1)] - q1[u(p + 1)]
                                + src_c[u(p + w1)]
                                - q1[u(p + w1)]);
                    dst_c[u(cc)] = x;
                    cc += 2;
                }
            },
        );
    }

    // Median filter passes.
    for _pass in 0..iter {
        if rr1 > 2 && cc1 > 2 {
            let start = cc1_u;
            let end = (rr1_u - 1) * cc1_u;
            q3[start..end].par_chunks_exact_mut(cc1_u).zip(q4[start..end].par_chunks_exact_mut(cc1_u)).enumerate().for_each(
                |(ri, (r3, r4))| {
                    let rr = ri as isize + 1;
                    for cc in 1..cc1 - 1 {
                        let p = rr * cc1 + cc;
                        let df0 = |k: isize| q0[u(p + k)] - q1[u(p + k)];
                        r3[u(cc)] =
                            median9([df0(-w1 - 1), df0(-w1), df0(-w1 + 1), df0(-1), df0(0), df0(1), df0(w1 - 1), df0(w1), df0(w1 + 1)]);
                        let df2 = |k: isize| q2[u(p + k)] - q1[u(p + k)];
                        r4[u(cc)] =
                            median9([df2(-w1 - 1), df2(-w1), df2(-w1 + 1), df2(-1), df2(0), df2(1), df2(w1 - 1), df2(w1), df2(w1 + 1)]);
                    }
                },
            );
        }
        q0.par_chunks_exact_mut(cc1_u).zip(q1.par_chunks_exact_mut(cc1_u)).zip(q2.par_chunks_exact_mut(cc1_u)).enumerate().for_each(
            |(ri, ((r0, r1), r2))| {
                let rr = ri as isize;
                let r3 = &q3[ri * cc1_u..(ri + 1) * cc1_u];
                let r4 = &q4[ri * cc1_u..(ri + 1) * cc1_u];
                let c0 = fc(cfarray, rr, 0) as usize;
                let c1 = fc(cfarray, rr, 1) as usize;
                let at_green = |r0: &mut [f32], r1: &[f32], r2: &mut [f32], cc: usize| {
                    r0[cc] = r1[cc] + r3[cc];
                    r2[cc] = r1[cc] + r4[cc];
                };
                let at_rb = |r0: &mut [f32], r1: &mut [f32], r2: &mut [f32], cc: usize, c: usize| {
                    if c == 0 {
                        r0[cc] = r1[cc] + r3[cc];
                    } else {
                        r2[cc] = r1[cc] + r4[cc];
                    }
                    r1[cc] = 0.5 * (r0[cc] - r3[cc] + r2[cc] - r4[cc]);
                };
                if c0 == 1 {
                    let c = 2 - c1;
                    let mut cc = 0usize;
                    while cc + 1 < cc1_u {
                        at_green(r0, r1, r2, cc);
                        at_rb(r0, r1, r2, cc + 1, c);
                        cc += 2;
                    }
                    if cc < cc1_u {
                        at_green(r0, r1, r2, cc);
                    }
                } else {
                    let c = 2 - c0;
                    let mut cc = 0usize;
                    while cc + 1 < cc1_u {
                        at_rb(r0, r1, r2, cc, c);
                        at_green(r0, r1, r2, cc + 1);
                        cc += 2;
                    }
                    if cc < cc1_u {
                        at_rb(r0, r1, r2, cc, c);
                    }
                }
            },
        );
    }

    // Inverse gamma (no clipping: the end segments are extrapolated).
    crate::parx::each_mut_enum(&mut (gamtab.data)[..], |i, g| {
        let x = i as f32 / 65535.0;
        *g = if apply_gamma {
            65535.0 * (if x <= 0.031_746 { x / 17.0 } else { xexpf(xlogf((x + 0.044_445) / 1.044_445) * 2.4) })
        } else {
            i as f32
        };
    });
    if apply_gamma {
        // `gamtab.setClip(0)`
        gamtab.clip_below = false;
        gamtab.clip_above = false;
    }

    let mut out = Rgb::new(width, height);
    if width > 0 && height > 0 {
        crate::parx::chunks_mut_enum3(&mut out.red, &mut out.green, &mut out.blue, width, |row_u, rr_row, gg_row, bb_row| {
            let row = row_u as isize;
            let raw_row = &raw[row_u * width..row_u * width + width];
            let p_row = (row + BA) * cc1 + BA;
            for col_u in 0..width {
                let col = col_u as isize;
                let c = fc(cfarray, row, col) as usize;
                let p = u(p_row + col);
                let rk = lim(raw_row[col_u], 0.0, 65535.0);
                rr_row[col_u] = if c != 0 { gamtab.at(65535.0 * q0[p]) } else { rk };
                gg_row[col_u] = if c != 1 { gamtab.at(65535.0 * q1[p]) } else { rk };
                bb_row[col_u] = if c != 2 { gamtab.at(65535.0 * q2[p]) } else { rk };
            }
        });
    }

    if iterations > 4 {
        refinement(&mut out, cfarray, passref);
    }
    Ok(out)
}

/// librtprocess `refinement` (EECI, Chang and Tan) applied when more than 4 iterations are
/// requested. the engine never requests it (2 iterations); kept for completeness.
fn refinement(out: &mut Rgb, cfarray: &CfArray, pass_count: i32) {
    let (w, h) = (out.width as isize, out.height as isize);
    let u = |k: isize| k as usize;
    let clip = |x: f32| lim(x, 0.0, 65535.0);
    for _ in 0..pass_count.max(0) {
        // Green at the red and blue sites.
        for row in 2..h - 2 {
            let mut col = 2 + (fc(cfarray, row, 2) & 1) as isize;
            let c = fc(cfarray, row, col) as usize;
            while col < w - 2 {
                let g = |r: isize, cc: isize| out.green[u(r * w + cc)];
                let p = |r: isize, cc: isize| plane(out, c)[u(r * w + cc)];
                let d_l = 1.0 / (1.0 + (p(row, col - 2) - p(row, col)).abs() + (g(row, col + 1) - g(row, col - 1)).abs());
                let d_r = 1.0 / (1.0 + (p(row, col + 2) - p(row, col)).abs() + (g(row, col + 1) - g(row, col - 1)).abs());
                let d_u = 1.0 / (1.0 + (p(row - 2, col) - p(row, col)).abs() + (g(row + 1, col) - g(row - 1, col)).abs());
                let d_d = 1.0 / (1.0 + (p(row + 2, col) - p(row, col)).abs() + (g(row + 1, col) - g(row - 1, col)).abs());
                let v0 = p(row, col)
                    + 0.5
                    + ((g(row, col - 1) - p(row, col - 1)) * d_l
                        + (g(row, col + 1) - p(row, col + 1)) * d_r
                        + (g(row - 1, col) - p(row - 1, col)) * d_u
                        + (g(row + 1, col) - p(row + 1, col)) * d_d)
                        / (d_l + d_r + d_u + d_d);
                out.green[u(row * w + col)] = clip(v0);
                col += 2;
            }
        }
        // Red and blue at the green sites.
        for row in 2..h - 2 {
            let mut col = 2 + (fc(cfarray, row, 3) & 1) as isize;
            let mut c = fc(cfarray, row, col + 1) as usize;
            while col < w - 2 {
                for _ in 0..2 {
                    let g = |r: isize, cc: isize| out.green[u(r * w + cc)];
                    let p = |r: isize, cc: isize| plane(out, c)[u(r * w + cc)];
                    let d_l = 1.0 / (1.0 + (g(row, col - 2) - g(row, col)).abs() + (p(row, col + 1) - p(row, col - 1)).abs());
                    let d_r = 1.0 / (1.0 + (g(row, col + 2) - g(row, col)).abs() + (p(row, col + 1) - p(row, col - 1)).abs());
                    let d_u = 1.0 / (1.0 + (g(row - 2, col) - g(row, col)).abs() + (p(row + 1, col) - p(row - 1, col)).abs());
                    let d_d = 1.0 / (1.0 + (g(row + 2, col) - g(row, col)).abs() + (p(row + 1, col) - p(row - 1, col)).abs());
                    let v0 = g(row, col) + 0.5
                        - ((g(row, col - 1) - p(row, col - 1)) * d_l
                            + (g(row, col + 1) - p(row, col + 1)) * d_r
                            + (g(row - 1, col) - p(row - 1, col)) * d_u
                            + (g(row + 1, col) - p(row + 1, col)) * d_d)
                            / (d_l + d_r + d_u + d_d);
                    plane_mut(out, c)[u(row * w + col)] = clip(v0);
                    c = 2 - c;
                }
                col += 2;
            }
        }
        // Red and blue at the blue and red sites.
        for row in 2..h - 2 {
            let mut col = 2 + (fc(cfarray, row, 2) & 1) as isize;
            let c = (2 - fc(cfarray, row, col)) as usize;
            let d = 2 - c;
            while col < w - 2 {
                let g = |r: isize, cc: isize| out.green[u(r * w + cc)];
                let pd = |r: isize, cc: isize| plane(out, d)[u(r * w + cc)];
                let pc = |r: isize, cc: isize| plane(out, c)[u(r * w + cc)];
                let d_l = 1.0 / (1.0 + (pd(row, col - 2) - pd(row, col)).abs() + (g(row, col + 1) - g(row, col - 1)).abs());
                let d_r = 1.0 / (1.0 + (pd(row, col + 2) - pd(row, col)).abs() + (g(row, col + 1) - g(row, col - 1)).abs());
                let d_u = 1.0 / (1.0 + (pd(row - 2, col) - pd(row, col)).abs() + (g(row + 1, col) - g(row - 1, col)).abs());
                let d_d = 1.0 / (1.0 + (pd(row + 2, col) - pd(row, col)).abs() + (g(row + 1, col) - g(row - 1, col)).abs());
                let v0 = g(row, col) + 0.5
                    - ((g(row, col - 1) - pc(row, col - 1)) * d_l
                        + (g(row, col + 1) - pc(row, col + 1)) * d_r
                        + (g(row - 1, col) - pc(row - 1, col)) * d_u
                        + (g(row + 1, col) - pc(row + 1, col)) * d_d)
                        / (d_l + d_r + d_u + d_d);
                plane_mut(out, c)[u(row * w + col)] = clip(v0);
                col += 2;
            }
        }
    }
}

fn plane(out: &Rgb, c: usize) -> &[f32] {
    match c {
        0 => &out.red,
        1 => &out.green,
        _ => &out.blue,
    }
}

fn plane_mut(out: &mut Rgb, c: usize) -> &mut [f32] {
    match c {
        0 => &mut out.red,
        1 => &mut out.green,
        _ => &mut out.blue,
    }
}
