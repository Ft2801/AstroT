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

use crate::border::bayerborder_demosaic;
use crate::{CfArray, Error, Rgb, cmax, cmin, fc, lim, sqr, validate_bayer_cfa};

const TS: isize = 144;

/// glibc 2.36 `__cbrt` (sysdeps/ieee754/dbl-64/s_cbrt.c), the libm bundled with the engine's
/// AppImage; used for the finite positive arguments of the CIELab tables.
pub(crate) fn glibc_cbrt(x: f64) -> f64 {
    const CBRT2: f64 = 1.259_921_049_894_873_164_8;
    const SQR_CBRT2: f64 = 1.587_401_051_968_199_474_8;
    const FACTOR: [f64; 5] = [1.0 / SQR_CBRT2, 1.0 / CBRT2, 1.0, CBRT2, SQR_CBRT2];
    if x == 0.0 || !x.is_finite() {
        return x + x;
    }
    let (xm, xe) = frexp(x.abs());
    let u = 0.354_895_765_043_919_86
        + ((1.508_191_937_815_848_96
            + ((-2.114_994_941_673_712_87
                + ((2.446_931_225_635_344_3
                    + ((-1.834_692_774_836_130_86 + (0.784_932_344_976_639_262 - 0.145_263_899_385_486_377 * xm) * xm) * xm))
                    * xm))
                * xm))
            * xm);
    let t2 = u * u * u;
    let ym = u * (t2 + 2.0 * xm) / (2.0 * t2 + xm) * FACTOR[(2 + xe % 3) as usize];
    ldexp(if x > 0.0 { ym } else { -ym }, xe / 3)
}

/// `frexp` for finite non-zero values: mantissa in [0.5, 1) and exponent.
fn frexp(x: f64) -> (f64, i32) {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0 {
        // subnormal: scale up first
        let (m, e) = frexp(x * f64::from_bits(0x4350_0000_0000_0000)); // 2^54
        return (m, e - 54);
    }
    let m = f64::from_bits((bits & !(0x7ff << 52)) | (0x3fe << 52));
    (m, exp - 1022)
}

/// `ldexp` for the exponents produced by `cbrt` (no overflow or underflow in this use).
fn ldexp(x: f64, e: i32) -> f64 {
    let mut r = x;
    let mut e = e;
    while e > 1000 {
        r *= f64::from_bits(0x7e70_0000_0000_0000); // 2^1000
        e -= 1000;
    }
    while e < -1000 {
        r *= f64::from_bits(0x0170_0000_0000_0000); // 2^-1000
        e += 1000;
    }
    r * f64::from_bits(((1023 + e) as u64) << 52)
}

/// librtprocess `LUTf` lookup with a float index and the default clipping at both ends.
#[inline]
pub(crate) fn lut_at(data: &[f32], index: f32) -> f32 {
    let upper = data.len() - 1;
    let maxs = upper as i32 - 1;
    let mut idx = index as i32;
    if index < 0.0 {
        return data[0];
    } else if idx > maxs {
        return data[upper];
    }
    if idx < 0 {
        idx = 0;
    }
    let diff = index - idx as f32;
    let p1 = data[idx as usize];
    let p2 = data[idx as usize + 1] - p1;
    p1 + p2 * diff
}

/// librtprocess `median` of three values: `max(min(a, b), min(c, max(a, b)))`.
#[inline]
pub(crate) fn median3(a: f32, b: f32, c: f32) -> f32 {
    cmax(cmin(a, b), cmin(c, cmax(a, b)))
}

/// `CLIP`: clamp to [0, 65535].
#[inline]
fn clip(x: f32) -> f32 {
    lim(x, 0.0, 65535.0)
}

/// Demosaic `raw` (values in [0, 65535]) with AHD; `rgb_cam` is the camera matrix (the engine
/// passes all ones).
pub fn ahd_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray, rgb_cam: &[[f32; 4]; 3]) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let (w, h) = (width as isize, height as isize);
    let u = |k: isize| k as usize;
    let dir: [isize; 4] = [-1, 1, -TS, TS];
    let xyz_rgb: [[f32; 3]; 3] = [[0.412_453, 0.357_580, 0.180_423], [0.212_671, 0.715_160, 0.072_169], [0.019_334, 0.119_193, 0.950_227]];
    let d65_white: [f32; 3] = [0.950_456, 1.0, 1.088_754];

    let mut cbrt = vec![0.0f32; 65536];
    crate::parx::each_mut_enum(&mut (cbrt)[..], |i, v| {
        let r = i as f64 / 65535.0;
        *v = (if r > 0.008856 { glibc_cbrt(r) } else { 7.787 * r + 16.0 / 116.0 }) as f32;
    });
    let mut xyz_cam = [[0.0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                xyz_cam[i][j] += xyz_rgb[i][k] * rgb_cam[k][j] / d65_white[i];
            }
        }
    }

    let mut out = Rgb::new(width, height);
    bayerborder_demosaic(width, height, 5, raw, &mut out, cfarray)?;

    if h <= 10 || w <= 10 {
        return Ok(out);
    }

    use rayon::prelude::*;
    let tsz = u(TS * TS);
    let ri = |d: usize, tr: isize, tc: isize, c: usize| d * tsz * 3 + u(tr * TS + tc) * 3 + c;
    let r = |i: isize, j: isize| raw[u(i * w + j)];

    let first_row = 5usize;
    let last_row = u(h - 5);
    let strip_rows = u(TS - 6);
    let chunk = strip_rows * width;
    let (red_body, green_body, blue_body) = (
        &mut out.red[first_row * width..last_row * width],
        &mut out.green[first_row * width..last_row * width],
        &mut out.blue[first_row * width..last_row * width],
    );

    red_body.par_chunks_mut(chunk).zip(green_body.par_chunks_mut(chunk)).zip(blue_body.par_chunks_mut(chunk)).enumerate().for_each_init(
        || (vec![0.0f32; 2 * tsz * 3], vec![0.0f32; 2 * tsz * 3], vec![0u16; 2 * tsz]),
        |(rgb, lab, homo), (strip_idx, ((red_strip, green_strip), blue_strip))| {
            let top = 2 + (strip_idx as isize) * (TS - 6);
            let strip_first_row = top + 3;
            let mut left = 2;
            while left < w - 5 {
                // Green horizontally and vertically.
                let mut row = top;
                while row < top + TS && row < h - 2 {
                    let mut col = left + (fc(cfarray, row, left) & 1) as isize;
                    while col < (left + TS).min(w - 2) {
                        let val0 = 0.25 * ((r(row, col - 1) + r(row, col) + r(row, col + 1)) * 2.0 - r(row, col - 2) - r(row, col + 2));
                        rgb[ri(0, row - top, col - left, 1)] = median3(val0, r(row, col - 1), r(row, col + 1));
                        let val1 = 0.25 * ((r(row - 1, col) + r(row, col) + r(row + 1, col)) * 2.0 - r(row - 2, col) - r(row + 2, col));
                        rgb[ri(1, row - top, col - left, 1)] = median3(val1, r(row - 1, col), r(row + 1, col));
                        col += 2;
                    }
                    row += 1;
                }

                // Red and blue, and CIELab.
                for d in 0..2usize {
                    let mut row = top + 1;
                    while row < top + TS - 1 && row < h - 3 {
                        let cng = fc(cfarray, row + 1, (fc(cfarray, row + 1, 0) & 1) as isize) as usize;
                        let (tr, end) = (row - top, (left + TS - 1).min(w - 3));
                        for col in left + 1..end {
                            let tc = col - left;
                            let g = |dr: isize, dc: isize, rgb: &[f32]| rgb[ri(d, tr + dr, tc + dc, 1)];
                            let pix0 = r(row, col);
                            if fc(cfarray, row, col) == 1 {
                                let v2 = clip(pix0 + (0.5 * (r(row, col - 1) + r(row, col + 1) - g(0, -1, rgb) - g(0, 1, rgb))));
                                let vc = clip(pix0 + (0.5 * (r(row - 1, col) + r(row + 1, col) - g(-1, 0, rgb) - g(1, 0, rgb))));
                                rgb[ri(d, tr, tc, 2 - cng)] = v2;
                                rgb[ri(d, tr, tc, cng)] = vc;
                                rgb[ri(d, tr, tc, 1)] = pix0;
                            } else {
                                let vc = clip(
                                    g(0, 0, rgb)
                                        + (0.25
                                            * (r(row - 1, col - 1) + r(row - 1, col + 1) + r(row + 1, col - 1) + r(row + 1, col + 1)
                                                - g(-1, -1, rgb)
                                                - g(-1, 1, rgb)
                                                - g(1, -1, rgb)
                                                - g(1, 1, rgb))),
                                );
                                rgb[ri(d, tr, tc, cng)] = vc;
                                rgb[ri(d, tr, tc, 2 - cng)] = pix0;
                            }
                            let px = [rgb[ri(d, tr, tc, 0)], rgb[ri(d, tr, tc, 1)], rgb[ri(d, tr, tc, 2)]];
                            let mut xyz = [0.0f32; 3];
                            for c in 0..3 {
                                xyz[0] += xyz_cam[0][c] * px[c];
                                xyz[1] += xyz_cam[1][c] * px[c];
                                xyz[2] += xyz_cam[2][c] * px[c];
                            }
                            let x0 = lut_at(&cbrt, xyz[0]);
                            let x1 = lut_at(&cbrt, xyz[1]);
                            let x2 = lut_at(&cbrt, xyz[2]);
                            lab[ri(d, tr, tc, 0)] = 116.0 * x1 - 16.0;
                            lab[ri(d, tr, tc, 1)] = 500.0 * (x0 - x1);
                            lab[ri(d, tr, tc, 2)] = 200.0 * (x1 - x2);
                        }
                        row += 1;
                    }
                }

                // Homogeneity maps.
                let mut row = top + 2;
                while row < top + TS - 2 && row < h - 4 {
                    let tr = row - top;
                    let mut col = left + 2;
                    let mut tc = 2;
                    while col < left + TS - 2 && col < w - 4 {
                        let mut ldiff = [[0.0f32; 4]; 2];
                        let mut abdiff = [[0.0f32; 4]; 2];
                        for d in 0..2usize {
                            let base = d * tsz * 3;
                            let at = |off: isize, c: usize| lab[base + u((tr * TS + tc + off) * 3) + c];
                            for i in 0..4 {
                                ldiff[d][i] = (at(0, 0) - at(dir[i], 0)).abs();
                                abdiff[d][i] = sqr(at(0, 1) - at(dir[i], 1)) + sqr(at(0, 2) - at(dir[i], 2));
                            }
                        }
                        let leps = cmin(cmax(ldiff[0][0], ldiff[0][1]), cmax(ldiff[1][2], ldiff[1][3]));
                        let abeps = cmin(cmax(abdiff[0][0], abdiff[0][1]), cmax(abdiff[1][2], abdiff[1][3]));
                        for d in 0..2usize {
                            let mut hv = 0u16;
                            for i in 0..4 {
                                hv += u16::from(ldiff[d][i] <= leps) * u16::from(abdiff[d][i] <= abeps);
                            }
                            homo[d * tsz + u(tr * TS + tc)] = hv;
                        }
                        col += 1;
                        tc += 1;
                    }
                    row += 1;
                }

                // Combine the most homogeneous pixels.
                let mut row = top + 3;
                while row < top + TS - 3 && row < h - 5 {
                    let tr = row - top;
                    let end = (left + TS - 3).min(w - 5);
                    let mut tc = 3;
                    let local_row = u(row - strip_first_row);
                    for col in left + 3..end {
                        let (mut hm0, mut hm1) = (0u16, 0u16);
                        for i in tr - 1..=tr + 1 {
                            for j in tc - 1..=tc + 1 {
                                hm0 = hm0.wrapping_add(homo[u(i * TS + j)]);
                                hm1 = hm1.wrapping_add(homo[tsz + u(i * TS + j)]);
                            }
                        }
                        let k = local_row * width + u(col);
                        if hm0 != hm1 {
                            let ldir = usize::from(hm1 > hm0);
                            red_strip[k] = rgb[ri(ldir, tr, tc, 0)];
                            green_strip[k] = rgb[ri(ldir, tr, tc, 1)];
                            blue_strip[k] = rgb[ri(ldir, tr, tc, 2)];
                        } else {
                            red_strip[k] = 0.5 * (rgb[ri(0, tr, tc, 0)] + rgb[ri(1, tr, tc, 0)]);
                            green_strip[k] = 0.5 * (rgb[ri(0, tr, tc, 1)] + rgb[ri(1, tr, tc, 1)]);
                            blue_strip[k] = 0.5 * (rgb[ri(0, tr, tc, 2)] + rgb[ri(1, tr, tc, 2)]);
                        }
                        tc += 1;
                    }
                    row += 1;
                }
                left += TS - 6;
            }
        },
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cbrt_matches_exact_cubes() {
        for v in [0.125f64, 1.0, 8.0, 27.0, 0.001, 1e-300, 3.375] {
            let c = glibc_cbrt(v);
            assert!((c * c * c - v).abs() <= v * 1e-14, "{v}: {c}");
        }
    }

    #[test]
    fn lut_interpolates_and_clips() {
        let d = [0.0f32, 10.0, 20.0, 30.0];
        assert_eq!(lut_at(&d, -1.0), 0.0);
        assert_eq!(lut_at(&d, 1.5), 15.0);
        assert_eq!(lut_at(&d, 2.5), 25.0);
        assert_eq!(lut_at(&d, 3.0), 30.0);
        assert_eq!(lut_at(&d, 7.0), 30.0);
    }
}
