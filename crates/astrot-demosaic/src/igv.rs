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

    // Vertical and horizontal colour differences at the red and blue sites.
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

    // Integrated gaussian vector, chrominance and green at the red and blue sites.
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
            let ch = (eg * nv + ng * ev) / (ng + eg);
            chrarray[off(d) + u(indx1)] = ch;
            rgbarray[u(indx1)] += 65535.0 * ch;
            col += 2;
            indx1 += 1;
        }
    }

    // Red at the blue sites and blue at the red sites (every row in the SSE version).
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

    // Red and blue chrominance at the green sites: chr[2] (in hdif) from chr[0], chr[3] (in
    // vdif) from chr[1].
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

    // Output.
    let mut out = Rgb::new(width, height);
    for row in 7..h - 7 {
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
            let k = u(row * w + col);
            let g = src(s1, indx >> 1);
            out.red[k] = clip(g - 65535.0 * chr(r0, indx >> 1));
            out.green[k] = clip(g);
            out.blue[k] = clip(g - 65535.0 * chr(b0, indx >> 1));
            col += 1;
            // The C++ writes the second sample of the pair without checking the bound; the
            // border pass overwrites it.
            if col < w {
                let k = u(row * w + col);
                let g = src(s2, (indx + 1) >> 1);
                out.red[k] = clip(g - 65535.0 * chr(r1, (indx + 1) >> 1));
                out.green[k] = clip(g);
                out.blue[k] = clip(g - 65535.0 * chr(b1, (indx + 1) >> 1));
            }
            col += 1;
            indx += 2;
        }
    }
    bayerborder_demosaic(width, height, 8, raw, &mut out, cfarray)?;
    Ok(out)
}
