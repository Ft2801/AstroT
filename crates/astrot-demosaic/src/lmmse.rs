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
    let mut q = vec![0.0f32; plane * 5];
    let qi = |k: usize, i: isize| k * plane + u(i);

    let mut gamtab = Lut::new(vec![0.0f32; 65536]);
    crate::parx::each_mut_enum(&mut (gamtab.data)[..], |i, g| {
        let x = i as f32 / 65535.0;
        *g = if apply_gamma {
            if x <= 0.001_867 { x * 17.0 } else { 1.044_445 * xexpf(xlogf(x) / 2.4) - 0.044_445 }
        } else {
            i as f32 / 65535.0
        };
    });

    for rrr in BA..rr1 - BA {
        let row = rrr - BA;
        for ccc in BA..cc1 - BA {
            let col = ccc - BA;
            q[qi(4, rrr * cc1 + ccc)] = gamtab.at(raw[u(row * w + col)]);
        }
    }

    // G-R(B)
    for rr in 2..rr1 - 2 {
        // at the R(B) sites
        let mut cc = 2 + (fc(cfarray, rr, 2) & 1) as isize;
        while cc < cc1 - 2 {
            let p = rr * cc1 + cc;
            let r4 = |k: isize| q[qi(4, p + k)];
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
            q[qi(0, p)] = x0;
            q[qi(1, p)] = x1;
            cc += 2;
        }
        // at the G sites
        let mut ccc = 2 + (fc(cfarray, rr, 3) & 1) as isize;
        while ccc < cc1 - 2 {
            let p = rr * cc1 + ccc;
            let r4 = |k: isize| q[qi(4, p + k)];
            let x0 = 0.25 * (r4(-2) + r4(2)) - 0.5 * (r4(-1) + r4(0) + r4(1));
            let x1 = 0.25 * (r4(-w2) + r4(w2)) - 0.5 * (r4(-w1) + r4(0) + r4(w1));
            let x0 = lim(x0, -1.0, 0.0) + r4(0);
            let x1 = lim(x1, -1.0, 0.0) + r4(0);
            q[qi(0, p)] = x0;
            q[qi(1, p)] = x1;
            ccc += 2;
        }
    }

    // Low pass filter on the colour differences.
    for rr in 4..rr1 - 4 {
        for cc in 4..cc1 - 4 {
            let p = rr * cc1 + cc;
            let a = |k: usize, d: isize| q[qi(k, p + d)];
            let x2 = h0 * a(0, 0)
                + h1 * (a(0, -1) + a(0, 1))
                + h2 * (a(0, -2) + a(0, 2))
                + h3 * (a(0, -3) + a(0, 3))
                + h4 * (a(0, -4) + a(0, 4));
            let x3 = h0 * a(1, 0)
                + h1 * (a(1, -w1) + a(1, w1))
                + h2 * (a(1, -w2) + a(1, w2))
                + h3 * (a(1, -w3) + a(1, w3))
                + h4 * (a(1, -w4) + a(1, w4));
            q[qi(2, p)] = x2;
            q[qi(3, p)] = x3;
        }
    }

    // Interpolate G-R(B) at the R(B) sites.
    for rr in 4..rr1 - 4 {
        let mut cc = 4 + (fc(cfarray, rr, 4) & 1) as isize;
        while cc < cc1 - 4 {
            let p = rr * cc1 + cc;
            let a = |k: usize, d: isize| q[qi(k, p + d)];
            let est = |filtered: usize, diff: usize, s: isize| -> (f32, f32) {
                let mut pv = [0.0f32; 9];
                for (k, v) in pv.iter_mut().enumerate() {
                    *v = a(filtered, (k as isize - 4) * s);
                }
                let mu = (pv[0] + pv[1] + pv[2] + pv[3] + pv[4] + pv[5] + pv[6] + pv[7] + pv[8]) / 9.0;
                let mut vx = 1e-7;
                for v in pv {
                    vx += sqr(v - mu);
                }
                for (k, v) in pv.iter_mut().enumerate() {
                    *v -= a(diff, (k as isize - 4) * s);
                }
                let mut vn = 1e-7;
                for v in pv {
                    vn += sqr(v);
                }
                let x = (a(diff, 0) * vx + a(filtered, 0) * vn) / (vx + vn);
                let var = vx * vn / (vx + vn);
                (x, var)
            };
            let (xh, vh) = est(2, 0, 1);
            let (xv, vv) = est(3, 1, w1);
            let x = (xh * vv + xv * vh) / (vh + vv);
            q[qi(4, p)] = x;
            cc += 2;
        }
    }

    // Copy the CFA values; green at the R and B sites.
    for rr in 0..rr1 {
        let row = rr - BA;
        for cc in 0..cc1 {
            let col = cc - BA;
            let c = fc(cfarray, rr, cc) as usize;
            let p = rr * cc1 + cc;
            let v = if row >= 0 && row < h && col >= 0 && col < w { gamtab.at(raw[u(row * w + col)]) } else { 0.0 };
            q[qi(c, p)] = v;
            if c != 1 {
                q[qi(1, p)] = v + q[qi(4, p)];
            }
        }
    }

    // Bilinear R/B at the G sites.
    for rr in 1..rr1 - 1 {
        let mut cc = 1 + (fc(cfarray, rr, 2) & 1) as isize;
        let mut c = fc(cfarray, rr, cc + 1) as usize;
        while cc < cc1 - 1 {
            let p = rr * cc1 + cc;
            let x = q[qi(1, p)] + 0.5 * (q[qi(c, p - 1)] - q[qi(1, p - 1)] + q[qi(c, p + 1)] - q[qi(1, p + 1)]);
            q[qi(c, p)] = x;
            c = 2 - c;
            let x = q[qi(1, p)] + 0.5 * (q[qi(c, p - w1)] - q[qi(1, p - w1)] + q[qi(c, p + w1)] - q[qi(1, p + w1)]);
            q[qi(c, p)] = x;
            c = 2 - c;
            cc += 2;
        }
    }
    // R/B at the B/R sites.
    for rr in 1..rr1 - 1 {
        let mut cc = 1 + (fc(cfarray, rr, 1) & 1) as isize;
        let c = (2 - fc(cfarray, rr, cc)) as usize;
        while cc < cc1 - 1 {
            let p = rr * cc1 + cc;
            let x = q[qi(1, p)]
                + 0.25
                    * (q[qi(c, p - w1)] - q[qi(1, p - w1)] + q[qi(c, p - 1)] - q[qi(1, p - 1)] + q[qi(c, p + 1)] - q[qi(1, p + 1)]
                        + q[qi(c, p + w1)]
                        - q[qi(1, p + w1)]);
            q[qi(c, p)] = x;
            cc += 2;
        }
    }

    // Median filter passes.
    for _pass in 0..iter {
        for rr in 1..rr1 - 1 {
            for c in [0usize, 2] {
                let d = if c == 0 { 3 } else { 4 };
                for cc in 1..cc1 - 1 {
                    let p = rr * cc1 + cc;
                    let df = |k: isize| q[qi(c, p + k)] - q[qi(1, p + k)];
                    let m = median9([df(-w1 - 1), df(-w1), df(-w1 + 1), df(-1), df(0), df(1), df(w1 - 1), df(w1), df(w1 + 1)]);
                    q[qi(d, p)] = m;
                }
            }
        }
        for rr in 0..rr1 {
            let base = rr * cc1;
            let c0 = fc(cfarray, rr, 0) as usize;
            let c1 = fc(cfarray, rr, 1) as usize;
            let at_green = |q: &mut [f32], p: isize| {
                q[qi(0, p)] = q[qi(1, p)] + q[qi(3, p)];
                q[qi(2, p)] = q[qi(1, p)] + q[qi(4, p)];
            };
            let at_rb = |q: &mut [f32], p: isize, c: usize, d: usize| {
                q[qi(c, p)] = q[qi(1, p)] + q[qi(d, p)];
                q[qi(1, p)] = 0.5 * (q[qi(0, p)] - q[qi(3, p)] + q[qi(2, p)] - q[qi(4, p)]);
            };
            if c0 == 1 {
                let c = 2 - c1;
                let d = if c == 0 { 3 } else { 4 };
                let mut cc = 0;
                while cc < cc1 - 1 {
                    at_green(&mut q, base + cc);
                    at_rb(&mut q, base + cc + 1, c, d);
                    cc += 2;
                }
                if cc < cc1 {
                    at_green(&mut q, base + cc);
                }
            } else {
                let c = 2 - c0;
                let d = if c == 0 { 3 } else { 4 };
                let mut cc = 0;
                while cc < cc1 - 1 {
                    at_rb(&mut q, base + cc, c, d);
                    at_green(&mut q, base + cc + 1);
                    cc += 2;
                }
                if cc < cc1 {
                    at_rb(&mut q, base + cc, c, d);
                }
            }
        }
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
    crate::parx::simd(|| {
        for row in 0..h {
            let rr = row + BA;
            for col in 0..w {
                let cc = col + BA;
                let c = fc(cfarray, row, col) as usize;
                let k = u(row * w + col);
                for ii in 0..3usize {
                    let v = if ii != c { gamtab.at(65535.0 * q[qi(ii, rr * cc1 + cc)]) } else { lim(raw[k], 0.0, 65535.0) };
                    match ii {
                        0 => out.red[k] = v,
                        1 => out.green[k] = v,
                        _ => out.blue[k] = v,
                    }
                }
            }
        }
    });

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
