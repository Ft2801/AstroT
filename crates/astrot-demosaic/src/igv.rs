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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

//! librtprocess `igv_demosaic`: Integrated Gaussian Vector on colour differences (Luis Sanz
//! Rodriguez; SSE version by Ingo Weyrich), then
//! [`bayerborder_demosaic`](crate::border::bayerborder_demosaic) on 8 pixels.
//!
//! x86_64 builds of librtprocess compile the SSE2 implementation, which keeps the raw data in
//! two half-width arrays (`rgb[0]` the red/blue sample of each column pair, `rgb[1]` the green
//! one) indexed by `(row * width + col) >> 1`, and interpolates red at blue and blue at red on
//! every row. The port follows that implementation element by element (its vector loops and
//! scalar tails compute the same expressions in the same order), including the buffer layout
//! (`rgb[1]` and `chr[1]` start at `width * height / 2` in shared arrays; `chr[2]` and `chr[3]`
//! reuse the colour difference buffers). The scalar implementation used on other
//! architectures interpolates red at blue only on every other row; it is not reproduced.

use crate::ahd::median3;
use crate::border::bayerborder_demosaic;
use crate::{CfArray, Error, Rgb, fc, lim, sqr, validate_bayer_cfa};

/// Demosaic `raw` (values in [0, 65535]) with IGV.
pub fn igv_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    const EPS: f32 = 1e-5;
    const EPSSQ: f32 = 1e-5;
    let (w, h) = (width as isize, height as isize);
    let u = |k: isize| k as usize;
    let (h1, h2, h3, h5) = (1isize, 2isize, 3isize, 5isize);
    let (v1, v2, v3, v5) = (w, 2 * w, 3 * w, 5 * w);
    let half = (width * height) / 2;
    let pad = 16;
    // rgb[0] = rgbarray, rgb[1] = rgbarray + half; chr[0] = chrarray, chr[1] = chrarray + half.
    let mut rgbarray = vec![0.0f32; width * height + pad];
    let mut chrarray = vec![0.0f32; width * height + pad];
    let mut hdif = vec![0.0f32; half + pad];
    let mut vdif = vec![0.0f32; half + pad];
    let off = |k: usize| if k == 0 { 0 } else { half };
    let clip = |x: f32| lim(x, 0.0, 65535.0);

    // Raw data into the two half arrays.
    if width.is_multiple_of(2) && height > 14 && width > 14 {
        let half_w = width / 2;
        {
            let (rgb0, rgb1) = rgbarray.split_at_mut(half);
            crate::parx::each_mut_enum2(&mut rgb0[..half], &mut rgb1[..half], |idx, r0, r1| {
                let row = (idx / half_w) as isize;
                let col = (idx % half_w) as isize * 2;
                let v0 = clip(raw[u(row * w + col)]);
                let v1 = clip(raw[u(row * w + col + 1)]);
                if (fc(cfarray, row, 0) & 1) == 0 {
                    *r0 = v0;
                    *r1 = v1;
                } else {
                    *r1 = v0;
                    *r0 = v1;
                }
            });
        }

        // Vertical and horizontal colour differences at the red and blue sites.
        {
            let start = 5 * half_w;
            let end = (height - 5) * half_w;
            let vslice = &mut vdif[start..end];
            let hslice = &mut hdif[start..end];
            let run_row = |ri: usize, vrow: &mut [f32], hrow: &mut [f32]| {
                let row = (ri + 5) as isize;
                let mut col = 5 + (fc(cfarray, row, 1) & 1) as isize;
                let mut indx = row * w + col;
                let mut indx1 = indx >> 1;
                let base_idx = (row * w) >> 1;
                while col < w - 5 {
                    let g1 = |i: isize| rgbarray[half + u(i >> 1)];
                    let r0 = |i: isize| rgbarray[u(i)];
                    let c = r0(indx1);
                    let ng = EPS + ((g1(indx - v1) - g1(indx - v3)).abs() + (c - r0(indx1 - v1)).abs()) / 65535.0;
                    let eg = EPS + ((g1(indx + h1) - g1(indx + h3)).abs() + (c - r0(indx1 + h1)).abs()) / 65535.0;
                    let wg = EPS + ((g1(indx - h1) - g1(indx - h3)).abs() + (c - r0(indx1 - h1)).abs()) / 65535.0;
                    let sg = EPS + ((g1(indx + v1) - g1(indx + v3)).abs() + (c - r0(indx1 + v1)).abs()) / 65535.0;
                    let hoi = |a: f32, b: f32, cc: f32, d: f32, e: f32, f: f32| {
                        lim((23.0 * a + 23.0 * b + cc + d + 40.0 * c - 32.0 * e - 8.0 * f) / 3_145_680.0, 0.0, 1.0)
                    };
                    let nv = hoi(g1(indx - v1), g1(indx - v3), g1(indx - v5), g1(indx + v1), r0(indx1 - v1), r0(indx1 - v2));
                    let ev = hoi(g1(indx + h1), g1(indx + h3), g1(indx + h5), g1(indx - h1), r0(indx1 + h1), r0(indx1 + h2));
                    let wv = hoi(g1(indx - h1), g1(indx - h3), g1(indx - h5), g1(indx + h1), r0(indx1 - h1), r0(indx1 - h2));
                    let sv = hoi(g1(indx + v1), g1(indx + v3), g1(indx + v5), g1(indx - v1), r0(indx1 + v1), r0(indx1 + v2));
                    let local = u(indx1 - base_idx);
                    vrow[local] = (sg * nv + ng * sv) / (ng + sg) - c / 65535.0;
                    hrow[local] = (wg * ev + eg * wv) / (eg + wg) - c / 65535.0;
                    col += 2;
                    indx += 2;
                    indx1 += 1;
                }
            };
            if vslice.len() < crate::parx::MIN_LEN {
                crate::parx::simd(|| {
                    for (ri, (vr, hr)) in vslice.chunks_exact_mut(half_w).zip(hslice.chunks_exact_mut(half_w)).enumerate() {
                        run_row(ri, vr, hr);
                    }
                });
            } else {
                use rayon::prelude::*;
                vslice.par_chunks_exact_mut(half_w).zip(hslice.par_chunks_exact_mut(half_w)).enumerate().for_each(|(ri, (vr, hr))| {
                    crate::parx::simd(|| run_row(ri, vr, hr));
                });
            }
        }

        // Integrated gaussian vector, chrominance and green at the red and blue sites.
        {
            let start = 7 * half_w;
            let end = (height - 7) * half_w;
            let (chr0, chr1) = chrarray.split_at_mut(half);
            let rgb0 = &mut rgbarray[start..end];
            let c0 = &mut chr0[start..end];
            let c1 = &mut chr1[start..end];
            let run_row = |ri: usize, r0_row: &mut [f32], c0_row: &mut [f32], c1_row: &mut [f32]| {
                let row = (ri + 7) as isize;
                let mut col = 7 + (fc(cfarray, row, 1) & 1) as isize;
                let mut indx1 = (row * w + col) >> 1;
                let base_idx = (row * w) >> 1;
                let d = (fc(cfarray, row, col) / 2) as usize;
                let crow = if d == 0 { c0_row } else { c1_row };
                while col < w - 7 {
                    let weight = |t: &[f32], s1: isize, s2: isize, s3: isize| {
                        let a = |k: isize| t[u(indx1 + k)];
                        lim(
                            EPSSQ
                                + 78.0 * sqr(a(0))
                                + 69.0 * (sqr(a(-s1)) + sqr(a(s1)))
                                + 51.0 * (sqr(a(-s2)) + sqr(a(s2)))
                                + 21.0 * (sqr(a(-s3)) + sqr(a(s3)))
                                - 6.0 * sqr(a(-s1) + a(0) + a(s1))
                                - 10.0 * (sqr(a(-s2) + a(-s1) + a(0)) + sqr(a(0) + a(s1) + a(s2)))
                                - 7.0 * (sqr(a(-s3) + a(-s2) + a(-s1)) + sqr(a(s1) + a(s2) + a(s3))),
                            0.0,
                            1.0,
                        )
                    };
                    let ng = weight(&vdif, v1, v2, v3);
                    let eg = weight(&hdif, h1, h2, h3);
                    let limit = |t: &[f32], s: isize| {
                        let a = |k: isize| t[u(indx1 + k)];
                        median3(0.725 * a(0) + 0.1375 * a(-s) + 0.1375 * a(s), a(-s), a(s))
                    };
                    let nv = limit(&vdif, v1);
                    let ev = limit(&hdif, h1);
                    // both weights vanish where the frame is perfectly even
                    let ch = if ng + eg > 0.0 { (eg * nv + ng * ev) / (ng + eg) } else { 0.5 * (nv + ev) };
                    let local = u(indx1 - base_idx);
                    crow[local] = ch;
                    r0_row[local] += 65535.0 * ch;
                    col += 2;
                    indx1 += 1;
                }
            };
            if rgb0.len() < crate::parx::MIN_LEN {
                crate::parx::simd(|| {
                    for (ri, ((r0r, c0r), c1r)) in
                        rgb0.chunks_exact_mut(half_w).zip(c0.chunks_exact_mut(half_w)).zip(c1.chunks_exact_mut(half_w)).enumerate()
                    {
                        run_row(ri, r0r, c0r, c1r);
                    }
                });
            } else {
                use rayon::prelude::*;
                rgb0.par_chunks_exact_mut(half_w)
                    .zip(c0.par_chunks_exact_mut(half_w))
                    .zip(c1.par_chunks_exact_mut(half_w))
                    .enumerate()
                    .for_each(|(ri, ((r0r, c0r), c1r))| {
                        crate::parx::simd(|| run_row(ri, r0r, c0r, c1r));
                    });
            }
        }

        // Red at the blue sites and blue at the red sites: each row writes only to the half-plane
        // whose opposite-parity rows were filled above; stage into `hdif` (dead until the next pass)
        // so `chrarray` stays immutable during parallel evaluation.
        {
            let start = 7 * half_w;
            let end = (height - 7) * half_w;
            crate::parx::chunks_mut_enum(&mut hdif[start..end], half_w, |ri, dst_row| {
                let row = (ri + 7) as isize;
                let mut col = 7 + (fc(cfarray, row, 1) & 1) as isize;
                let mut indx = row * w + col;
                let base_idx = (row * w) >> 1;
                let c = 1 - (fc(cfarray, row, col) / 2) as usize;
                let base = off(c);
                while col < w - 7 {
                    let q = |k: isize| chrarray[base + u((indx + k) >> 1)];
                    let nwg = 1.0 / (EPS + (q(-v1 - h1) - q(-v3 - h3)).abs() + (q(v1 + h1) - q(-v3 - h3)).abs());
                    let neg = 1.0 / (EPS + (q(-v1 + h1) - q(-v3 + h3)).abs() + (q(v1 - h1) - q(-v3 + h3)).abs());
                    let swg = 1.0 / (EPS + (q(v1 - h1) - q(v3 + h3)).abs() + (q(-v1 + h1) - q(v3 - h3)).abs());
                    let seg = 1.0 / (EPS + (q(v1 + h1) - q(v3 - h3)).abs() + (q(-v1 - h1) - q(v3 + h3)).abs());
                    let nwv = median3(q(-v1 - h1), q(-v3 - h1), q(-v1 - h3));
                    let nev = median3(q(-v1 + h1), q(-v3 + h1), q(-v1 + h3));
                    let swv = median3(q(v1 - h1), q(v3 - h1), q(v1 - h3));
                    let sev = median3(q(v1 + h1), q(v3 + h1), q(v1 + h3));
                    let x = (nwg * nwv + neg * nev + swg * swv + seg * sev) / (nwg + neg + swg + seg);
                    dst_row[u((indx >> 1) - base_idx)] = x;
                    col += 2;
                    indx += 2;
                }
            });
            let (chr0, chr1) = chrarray.split_at_mut(half);
            let c0 = &mut chr0[start..end];
            let c1 = &mut chr1[start..end];
            let copy_row = |ri: usize, c0_row: &mut [f32], c1_row: &mut [f32]| {
                let row = (ri + 7) as isize;
                let mut col = 7 + (fc(cfarray, row, 1) & 1) as isize;
                let mut indx = row * w + col;
                let base_idx = (row * w) >> 1;
                let c = 1 - (fc(cfarray, row, col) / 2) as usize;
                let dst = if c == 0 { c0_row } else { c1_row };
                let src_row = &hdif[start + ri * half_w..start + (ri + 1) * half_w];
                while col < w - 7 {
                    let local = u((indx >> 1) - base_idx);
                    dst[local] = src_row[local];
                    col += 2;
                    indx += 2;
                }
            };
            if c0.len() < crate::parx::MIN_LEN {
                for (ri, (c0r, c1r)) in c0.chunks_exact_mut(half_w).zip(c1.chunks_exact_mut(half_w)).enumerate() {
                    copy_row(ri, c0r, c1r);
                }
            } else {
                use rayon::prelude::*;
                c0.par_chunks_exact_mut(half_w).zip(c1.par_chunks_exact_mut(half_w)).enumerate().for_each(|(ri, (c0r, c1r))| {
                    copy_row(ri, c0r, c1r);
                });
            }
        }

        // Red and blue chrominance at the green sites: chr[2] (in hdif) from chr[0], chr[3] (in
        // vdif) from chr[1].
        for (src, dst) in [(0usize, &mut hdif), (1usize, &mut vdif)] {
            let base = off(src);
            let start = 7 * half_w;
            let end = (height - 7) * half_w;
            crate::parx::chunks_mut_enum(&mut dst[start..end], half_w, |ri, drow| {
                let row = (ri + 7) as isize;
                let mut col = 7 + (fc(cfarray, row, 0) & 1) as isize;
                let mut indx = row * w + col;
                let base_idx = (row * w) >> 1;
                while col < w - 7 {
                    let q = |k: isize| chrarray[base + u((indx + k) >> 1)];
                    let ng = 1.0 / (EPS + (q(-v1) - q(-v3)).abs() + (q(v1) - q(-v3)).abs());
                    let eg = 1.0 / (EPS + (q(h1) - q(h3)).abs() + (q(-h1) - q(h3)).abs());
                    let wg = 1.0 / (EPS + (q(-h1) - q(-h3)).abs() + (q(h1) - q(-h3)).abs());
                    let sg = 1.0 / (EPS + (q(v1) - q(v3)).abs() + (q(-v1) - q(v3)).abs());
                    drow[u((indx >> 1) - base_idx)] = (ng * q(-v1) + eg * q(h1) + wg * q(-h1) + sg * q(v1)) / (ng + eg + wg + sg);
                    col += 2;
                    indx += 2;
                }
            });
        }
    } else {
        crate::parx::simd(|| {
            for row in 0..h {
                let d1 = off((fc(cfarray, row, 0) & 1) as usize);
                let d2 = off((fc(cfarray, row, 1) & 1) as usize);
                let mut col = 0;
                while col < w {
                    let indx = row * w + col;
                    rgbarray[d1 + u(indx >> 1)] = clip(raw[u(row * w + col)]);
                    if col + 1 < w {
                        rgbarray[d2 + u(indx >> 1)] = clip(raw[u(row * w + col + 1)]);
                    }
                    col += 2;
                }
            }
        });

        for row in 5..h - 5 {
            let mut col = 5 + (fc(cfarray, row, 1) & 1) as isize;
            let mut indx = row * w + col;
            let mut indx1 = indx >> 1;
            while col < w - 5 {
                let g1 = |i: isize| rgbarray[half + u(i >> 1)];
                let r0 = |i: isize| rgbarray[u(i)];
                let c = r0(indx1);
                let ng = EPS + ((g1(indx - v1) - g1(indx - v3)).abs() + (c - r0(indx1 - v1)).abs()) / 65535.0;
                let eg = EPS + ((g1(indx + h1) - g1(indx + h3)).abs() + (c - r0(indx1 + h1)).abs()) / 65535.0;
                let wg = EPS + ((g1(indx - h1) - g1(indx - h3)).abs() + (c - r0(indx1 - h1)).abs()) / 65535.0;
                let sg = EPS + ((g1(indx + v1) - g1(indx + v3)).abs() + (c - r0(indx1 + v1)).abs()) / 65535.0;
                let hoi = |a: f32, b: f32, cc: f32, d: f32, e: f32, f: f32| {
                    lim((23.0 * a + 23.0 * b + cc + d + 40.0 * c - 32.0 * e - 8.0 * f) / 3_145_680.0, 0.0, 1.0)
                };
                let nv = hoi(g1(indx - v1), g1(indx - v3), g1(indx - v5), g1(indx + v1), r0(indx1 - v1), r0(indx1 - v2));
                let ev = hoi(g1(indx + h1), g1(indx + h3), g1(indx + h5), g1(indx - h1), r0(indx1 + h1), r0(indx1 + h2));
                let wv = hoi(g1(indx - h1), g1(indx - h3), g1(indx - h5), g1(indx + h1), r0(indx1 - h1), r0(indx1 - h2));
                let sv = hoi(g1(indx + v1), g1(indx + v3), g1(indx + v5), g1(indx - v1), r0(indx1 + v1), r0(indx1 + v2));
                let vd = (sg * nv + ng * sv) / (ng + sg) - c / 65535.0;
                let hd = (wg * ev + eg * wv) / (eg + wg) - c / 65535.0;
                vdif[u(indx1)] = vd;
                hdif[u(indx1)] = hd;
                col += 2;
                indx += 2;
                indx1 += 1;
            }
        }

        for row in 7..h - 7 {
            let mut col = 7 + (fc(cfarray, row, 1) & 1) as isize;
            let mut indx1 = (row * w + col) >> 1;
            let d = (fc(cfarray, row, col) / 2) as usize;
            while col < w - 7 {
                let weight = |t: &[f32], s1: isize, s2: isize, s3: isize| {
                    let a = |k: isize| t[u(indx1 + k)];
                    lim(
                        EPSSQ
                            + 78.0 * sqr(a(0))
                            + 69.0 * (sqr(a(-s1)) + sqr(a(s1)))
                            + 51.0 * (sqr(a(-s2)) + sqr(a(s2)))
                            + 21.0 * (sqr(a(-s3)) + sqr(a(s3)))
                            - 6.0 * sqr(a(-s1) + a(0) + a(s1))
                            - 10.0 * (sqr(a(-s2) + a(-s1) + a(0)) + sqr(a(0) + a(s1) + a(s2)))
                            - 7.0 * (sqr(a(-s3) + a(-s2) + a(-s1)) + sqr(a(s1) + a(s2) + a(s3))),
                        0.0,
                        1.0,
                    )
                };
                let ng = weight(&vdif, v1, v2, v3);
                let eg = weight(&hdif, h1, h2, h3);
                let limit = |t: &[f32], s: isize| {
                    let a = |k: isize| t[u(indx1 + k)];
                    median3(0.725 * a(0) + 0.1375 * a(-s) + 0.1375 * a(s), a(-s), a(s))
                };
                let nv = limit(&vdif, v1);
                let ev = limit(&hdif, h1);
                // both weights vanish where the frame is perfectly even
                let ch = if ng + eg > 0.0 { (eg * nv + ng * ev) / (ng + eg) } else { 0.5 * (nv + ev) };
                chrarray[off(d) + u(indx1)] = ch;
                rgbarray[u(indx1)] += 65535.0 * ch;
                col += 2;
                indx1 += 1;
            }
        }

        for row in 7..h - 7 {
            let mut col = 7 + (fc(cfarray, row, 1) & 1) as isize;
            let mut indx = row * w + col;
            let c = 1 - (fc(cfarray, row, col) / 2) as usize;
            let base = off(c);
            while col < w - 7 {
                let q = |k: isize| chrarray[base + u((indx + k) >> 1)];
                let nwg = 1.0 / (EPS + (q(-v1 - h1) - q(-v3 - h3)).abs() + (q(v1 + h1) - q(-v3 - h3)).abs());
                let neg = 1.0 / (EPS + (q(-v1 + h1) - q(-v3 + h3)).abs() + (q(v1 - h1) - q(-v3 + h3)).abs());
                let swg = 1.0 / (EPS + (q(v1 - h1) - q(v3 + h3)).abs() + (q(-v1 + h1) - q(v3 - h3)).abs());
                let seg = 1.0 / (EPS + (q(v1 + h1) - q(v3 - h3)).abs() + (q(-v1 - h1) - q(v3 + h3)).abs());
                let nwv = median3(q(-v1 - h1), q(-v3 - h1), q(-v1 - h3));
                let nev = median3(q(-v1 + h1), q(-v3 + h1), q(-v1 + h3));
                let swv = median3(q(v1 - h1), q(v3 - h1), q(v1 - h3));
                let sev = median3(q(v1 + h1), q(v3 + h1), q(v1 + h3));
                let x = (nwg * nwv + neg * nev + swg * swv + seg * sev) / (nwg + neg + swg + seg);
                chrarray[base + u(indx >> 1)] = x;
                col += 2;
                indx += 2;
            }
        }

        for (src, dst) in [(0usize, &mut hdif), (1usize, &mut vdif)] {
            let base = off(src);
            for row in 7..h - 7 {
                let mut col = 7 + (fc(cfarray, row, 0) & 1) as isize;
                let mut indx = row * w + col;
                while col < w - 7 {
                    let q = |k: isize| chrarray[base + u((indx + k) >> 1)];
                    let ng = 1.0 / (EPS + (q(-v1) - q(-v3)).abs() + (q(v1) - q(-v3)).abs());
                    let eg = 1.0 / (EPS + (q(h1) - q(h3)).abs() + (q(-h1) - q(h3)).abs());
                    let wg = 1.0 / (EPS + (q(-h1) - q(-h3)).abs() + (q(h1) - q(-h3)).abs());
                    let sg = 1.0 / (EPS + (q(v1) - q(v3)).abs() + (q(-v1) - q(v3)).abs());
                    dst[u(indx >> 1)] = (ng * q(-v1) + eg * q(h1) + wg * q(-h1) + sg * q(v1)) / (ng + eg + wg + sg);
                    col += 2;
                    indx += 2;
                }
            }
        }
    }

    // Output.
    let mut out = Rgb::new(width, height);
    if height > 14 && width > 14 {
        let start = 7 * width;
        let end = (height - 7) * width;
        let red = &mut out.red[start..end];
        let green = &mut out.green[start..end];
        let blue = &mut out.blue[start..end];
        let out_row = |ri: usize, rrow: &mut [f32], grow: &mut [f32], brow: &mut [f32]| {
            let row = (ri + 7) as isize;
            let fc0 = (fc(cfarray, row, 7) & 1) as usize;
            let src = |k: usize, i: isize| rgbarray[off(k) + u(i)];
            let chr = |k: usize, i: isize| match k {
                0 | 1 => chrarray[off(k) + u(i)],
                2 => hdif[u(i)],
                _ => vdif[u(i)],
            };
            let (s1, s2) = (fc0, fc0 ^ 1);
            let (r0, r1) = (fc0 << 1, (fc0 ^ 1) << 1);
            let (b0, b1) = ((fc0 << 1) + 1, ((fc0 ^ 1) << 1) + 1);
            let mut col = 7;
            let mut indx = row * w + col;
            while col < w - 7 {
                let k = u(col);
                let g = src(s1, indx >> 1);
                rrow[k] = clip(g - 65535.0 * chr(r0, indx >> 1));
                grow[k] = clip(g);
                brow[k] = clip(g - 65535.0 * chr(b0, indx >> 1));
                col += 1;
                // The C++ writes the second sample of the pair without checking the bound; the
                // border pass overwrites it.
                if col < w {
                    let k = u(col);
                    let g = src(s2, (indx + 1) >> 1);
                    rrow[k] = clip(g - 65535.0 * chr(r1, (indx + 1) >> 1));
                    grow[k] = clip(g);
                    brow[k] = clip(g - 65535.0 * chr(b1, (indx + 1) >> 1));
                }
                col += 1;
                indx += 2;
            }
        };
        if red.len() < crate::parx::MIN_LEN {
            crate::parx::simd(|| {
                for (ri, ((rr, gr), br)) in
                    red.chunks_exact_mut(width).zip(green.chunks_exact_mut(width)).zip(blue.chunks_exact_mut(width)).enumerate()
                {
                    out_row(ri, rr, gr, br);
                }
            });
        } else {
            use rayon::prelude::*;
            red.par_chunks_exact_mut(width)
                .zip(green.par_chunks_exact_mut(width))
                .zip(blue.par_chunks_exact_mut(width))
                .enumerate()
                .for_each(|(ri, ((rr, gr), br))| {
                    crate::parx::simd(|| out_row(ri, rr, gr, br));
                });
        }
    }
    bayerborder_demosaic(width, height, 8, raw, &mut out, cfarray)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame without any texture leaves every weight at zero: its colours must come out all
    /// the same.
    #[test]
    fn an_even_frame_keeps_its_colours() -> Result<(), Error> {
        let (w, h) = (40, 36);
        let cfa = [[0, 1], [1, 2]];
        let colour = [52428.0f32, 26214.0, 9830.0];
        let raw: Vec<f32> = (0..w * h).map(|i| colour[fc(&cfa, (i / w) as isize, (i % w) as isize) as usize]).collect();
        let out = igv_demosaic(w, h, &raw, &cfa)?;
        for (plane, c) in [&out.red, &out.green, &out.blue].into_iter().zip(colour) {
            // the frame of the picture, where the differences are not known on every side, aside
            for y in 14..h - 14 {
                assert!(plane[y * w + 14..(y + 1) * w - 14].iter().all(|v| (v - c).abs() < 1.0), "{c} on row {y}");
            }
        }
        Ok(())
    }
}
