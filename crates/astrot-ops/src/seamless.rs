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
// This file reimplements the behaviour of `cv::seamlessClone` with `NORMAL_CLONE`
// of OpenCV 4.12, Copyright (C) 2000-2025 Intel Corporation, NVIDIA
// Corporation, Itseez Inc. and contributors, Apache-2.0, from its documented
// behaviour (`modules/photo/src/seamless_cloning.cpp` and
// `seamless_cloning_impl.cpp`).  Reimplemented by Ft2801 in 2026.  The transform
// that solves the Poisson equation is the same odd-extension discrete sine
// transform, run on the transform of `astrot_ops::fft`.
// -----------------------------------------------------------------------------

//! `cv::seamlessClone` with `NORMAL_CLONE`, the blend that the Content-Aware brush of the reference
//! asks OpenCV for.
//!
//! The clone keeps the gradient of the source patch inside the mask and the gradient of the
//! destination outside it, then solves the Poisson equation on the result with Dirichlet
//! conditions taken from the destination border. The solution is the discrete sine
//! transform of the right hand side divided by the eigenvalues of the Laplacian, exactly as
//! the reference computes it, so nothing here is iterative and the answer does not depend on
//! a convergence budget.
//!
//! Every step follows the reference literally, 8-bit quantisation included: the gradients are
//! forward differences of the byte image, the mask is eroded three times by a three by three
//! square, the right hand side is the Laplacian of the destination border subtracted from the
//! divergence of the guidance field, and the result is cast back to bytes by truncation
//! rather than by rounding.

use crate::fft::{Complex, fft, ifft};

/// The border rule of OpenCV: the edge pixel is repeated.
fn reflect101(p: i64, len: usize) -> usize {
    let len = len as i64;
    if len <= 1 {
        return 0;
    }
    let period = 2 * (len - 1);
    let mut q = p % period;
    if q < 0 {
        q += period;
    }
    if q >= len { (period - q) as usize } else { q as usize }
}

/// The forward difference of a channel, `g(x) = f(x + 1) - f(x)`, the border reflected.
fn gradient_x(f: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut g = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (g)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let next = reflect101(x as i64 + 1, w);
            row_out[x] = f[y * w + next] - f[y * w + x];
        }
    });
    g
}

/// The forward difference along the rows.
fn gradient_y(f: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut g = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (g)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let next = reflect101(y as i64 + 1, h);
            row_out[x] = f[next * w + x] - f[y * w + x];
        }
    });
    g
}

/// The backward difference of a gradient, `d(x) = g(x) - g(x - 1)`: the Laplacian of the
/// field the gradient came from.
fn backward_x(g: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut d = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (d)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let prev = reflect101(x as i64 - 1, w);
            row_out[x] = g[y * w + x] - g[y * w + prev];
        }
    });
    d
}

fn backward_y(g: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut d = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (d)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let prev = reflect101(y as i64 - 1, h);
            row_out[x] = g[y * w + x] - g[prev * w + x];
        }
    });
    d
}

/// `cv::erode` with a three by three square, one pass. Pixels outside the frame count as the
/// largest value of the type, which is the border the reference uses for an erosion.
fn erode3(mask: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut m = 255u8;
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    m = m.min(mask[ny as usize * w + nx as usize]);
                }
            }
            row_out[x] = m;
        }
    });
    out
}

/// The discrete sine transform of the reference, which turns a plane into the odd extension
/// of every row, transforms it, and then does the same along the columns.
fn dst_transform(src: &[f32], w: usize, h: usize, invert: bool) -> Vec<f32> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let n = 2 * w + 2;
    let mut rows = vec![0.0f32; h * n];
    crate::parx::chunks_exact_mut_enum_init(
        &mut rows,
        n,
        || vec![Complex::default(); n],
        |j, row, buf| {
            buf.fill(Complex::default());
            for i in 0..w {
                buf[1 + i].re = f64::from(src[j * w + i]);
                buf[w + 2 + i].re = -f64::from(src[j * w + (w - 1 - i)]);
            }
            if invert {
                ifft(buf)
            } else {
                fft(buf)
            }
            for (i, slot) in row.iter_mut().enumerate() {
                *slot = buf[i].im as f32;
            }
        },
    );
    let n2 = 2 * h + 2;
    let mut cols = vec![0.0f32; w * n2];
    crate::parx::chunks_exact_mut_enum_init(
        &mut cols,
        n2,
        || vec![Complex::default(); n2],
        |j, col, buf2| {
            buf2.fill(Complex::default());
            for i in 0..h {
                let v = f64::from(rows[i * n + (j + 1)]);
                buf2[i + 1].re = v;
                buf2[(2 * h + 1) - i].re = -v;
            }
            if invert {
                ifft(buf2)
            } else {
                fft(buf2)
            }
            for (i, slot) in col.iter_mut().enumerate() {
                *slot = buf2[i].im as f32;
            }
        },
    );
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_exact_mut_enum(&mut out, w, |i, row_out| {
        for (j, slot) in row_out.iter_mut().enumerate() {
            *slot = cols[j * n2 + i + 1];
        }
    });
    out
}

/// `cv::Laplacian` with `ksize = 1` on a byte plane: `f(x-1) + f(x+1) + f(y-1) + f(y+1) - 4 f`.
fn laplacian_u8(f: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let xm = reflect101(x as i64 - 1, w);
            let xp = reflect101(x as i64 + 1, w);
            let ym = reflect101(y as i64 - 1, h);
            let yp = reflect101(y as i64 + 1, h);
            let v = f64::from(f[y * w + xm]) + f64::from(f[y * w + xp]) + f64::from(f[ym * w + x]) + f64::from(f[yp * w + x])
                - 4.0 * f64::from(f[y * w + x]);
            row_out[x] = v as f32;
        }
    });
    out
}

fn filter_cos(n: usize, len: usize) -> Vec<f32> {
    // `2 cos(pi / (len - 1) * (i + 1))`, the eigenvalues of the sine transform along an axis.

    crate::parx::collect_range(n, |i| 2.0 * (std::f64::consts::PI / (len as f64 - 1.0) * (i as f64 + 1.0)).cos() as f32)
}

/// Solve one channel of the Poisson equation and write the bytes of the result.
fn poisson_channel(img: &[u8], lap_x: &[f32], lap_y: &[f32], w: usize, h: usize, filter_x: &[f32], filter_y: &[f32]) -> Vec<u8> {
    let mut lap = vec![0.0f32; w * h];
    crate::parx::each_mut_enum(&mut lap[..w * h], |i, lap_at| {
        (*lap_at) = lap_x[i] + lap_y[i];
    });
    // The border of the destination, with everything inside it zeroed.
    let mut bound = img.to_vec();
    if h > 2 && w > 2 {
        crate::parx::chunks_exact_mut(&mut bound[w..(h - 1) * w], w, |row| {
            row[1..w - 1].fill(0);
        });
    }
    let boundary = laplacian_u8(&bound, w, h);
    let inner_w = w - 2;
    let inner_h = h - 2;
    let mut mod_diff = vec![0.0f32; inner_w * inner_h];
    if inner_w > 0 && inner_h > 0 {
        crate::parx::chunks_exact_mut_enum(&mut mod_diff, inner_w, |iy, row| {
            let y = iy + 1;
            for ix in 0..inner_w {
                let x = ix + 1;
                row[ix] = lap[y * w + x] - boundary[y * w + x];
            }
        });
    }
    let mut res = dst_transform(&mod_diff, inner_w, inner_h, false);
    if inner_w > 0 && inner_h > 0 {
        crate::parx::chunks_exact_mut_enum(&mut res, inner_w, |j, row| {
            let fy = filter_y[j];
            for (i, slot) in row.iter_mut().enumerate() {
                *slot /= filter_x[i] + fy - 4.0;
            }
        });
    }
    let solved = dst_transform(&res, inner_w, inner_h, true);
    let mut out = img.to_vec();
    if inner_w > 0 && inner_h > 0 {
        crate::parx::chunks_exact_mut_enum(&mut out[w..(h - 1) * w], w, |iy, row| {
            let srow = &solved[iy * inner_w..(iy + 1) * inner_w];
            for ix in 0..inner_w {
                let v = srow[ix];
                // The reference truncates rather than saturates with rounding.
                row[ix + 1] = if v < 0.0 {
                    0
                } else if v > 255.0 {
                    255
                } else {
                    v as u8
                };
            }
        });
    }
    out
}

/// `cv::seamlessClone(src, dst, mask, p, blend, NORMAL_CLONE)` for three channel byte images.
///
/// `src` is the patch, `dst` the destination, `mask` the clone mask (non zero where the patch
/// is taken) and `p` the centre of the patch in the destination. The result is the whole
/// destination with the patch blended in, as the reference returns it.
#[allow(clippy::too_many_arguments)]
pub fn seamless_clone_normal(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    dst: &[u8],
    dst_w: usize,
    dst_h: usize,
    mask: &[u8],
    px: i64,
    py: i64,
) -> Vec<u8> {
    let mut blend = dst.to_vec();
    if src.len() < src_w * src_h * 3 || mask.len() < src_w * src_h || dst.len() < dst_w * dst_h * 3 {
        return blend;
    }
    // The reference clears the outer ring of the mask before it measures it.
    let mut m = mask[..src_w * src_h].to_vec();
    if src_w > 2 && src_h > 2 {
        for x in 0..src_w {
            m[x] = 0;
            m[(src_h - 1) * src_w + x] = 0;
        }
        crate::parx::chunks_mut_enum(&mut (m)[..], src_w, |y, row_out| {
            if y >= src_h {
                return;
            }
            row_out[0] = 0;
            row_out[src_w - 1] = 0;
        });
    }
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    let ends = crate::parx::blocks(&m[..src_w * src_h], |first, part| {
        part.iter().enumerate().filter(|(_, v)| **v != 0).fold((usize::MAX, usize::MAX, 0, 0), |b, (i, _)| {
            let (x, y) = ((first + i) % src_w, (first + i) / src_w);
            (x.min(b.0), y.min(b.1), x.max(b.2), y.max(b.3))
        })
    });
    for b in ends {
        (x0, y0, x1, y1) = (x0.min(b.0), y0.min(b.1), x1.max(b.2), y1.max(b.3));
    }
    if x0 == usize::MAX {
        return blend;
    }
    let rw = x1 - x0 + 1;
    let rh = y1 - y0 + 1;
    let left = px - (rw as i64) / 2;
    let top = py - (rh as i64) / 2;
    if rw < 3 || rh < 3 || left < 0 || top < 0 || left + rw as i64 > dst_w as i64 || top + rh as i64 > dst_h as i64 {
        return blend;
    }
    let (l, t) = (left as usize, top as usize);
    // The destination window and the source window the mask selects.
    let mut dest = vec![0.0f32; rw * rh * 3];
    crate::parx::chunks_mut_enum(&mut (dest)[..], rw * 3, |y, row_out| {
        if y >= rh {
            return;
        }
        for x in 0..rw {
            for c in 0..3 {
                row_out[x * 3 + c] = f32::from(dst[((t + y) * dst_w + l + x) * 3 + c]);
            }
        }
    });
    let mut patch = vec![0.0f32; rw * rh * 3];
    let mut mroi = vec![0u8; rw * rh];
    crate::parx::chunks_exact_mut_enum(&mut mroi, rw, |y, row| row.copy_from_slice(&m[(y0 + y) * src_w + x0..][..rw]));
    crate::parx::chunks_exact_mut_enum(&mut patch, 3, |i, px| {
        if mroi[i] != 0 {
            let from = ((y0 + i / rw) * src_w + x0 + i % rw) * 3;
            px.iter_mut().zip(&src[from..from + 3]).for_each(|(v, s)| *v = f32::from(*s));
        }
    });
    if rw < 3 || rh < 3 {
        return blend;
    }
    let filter_x = filter_cos(rw - 2, rw);
    let filter_y = filter_cos(rh - 2, rh);

    let mut eroded = mroi.clone();
    for _ in 0..3 {
        eroded = erode3(&eroded, rw, rh);
    }
    let inside: Vec<f32> = crate::parx::map_collect(&eroded[..], |v| f32::from(*v) / 255.0);

    let mut out = vec![0u8; rw * rh * 3];
    let mut plane_d = vec![0.0f32; rw * rh];
    let mut plane_p = vec![0.0f32; rw * rh];
    for c in 0..3 {
        crate::parx::each_mut_enum2(&mut plane_d[..rw * rh], &mut plane_p[..rw * rh], |i, plane_d_at, plane_p_at| {
            (*plane_d_at) = dest[i * 3 + c];
            (*plane_p_at) = patch[i * 3 + c];
        });
        let mut dgx = gradient_x(&plane_d, rw, rh);
        let mut dgy = gradient_y(&plane_d, rw, rh);
        let pgx = gradient_x(&plane_p, rw, rh);
        let pgy = gradient_y(&plane_p, rw, rh);
        crate::parx::each_mut_enum2(&mut dgx[..], &mut dgy[..], |i, dx, dy| {
            let ins = inside[i];
            let outs = 1.0 - ins;
            *dx = *dx * outs + pgx[i] * ins;
            *dy = *dy * outs + pgy[i] * ins;
        });
        let lap_x = backward_x(&dgx, rw, rh);
        let lap_y = backward_y(&dgy, rw, rh);
        let img: Vec<u8> = crate::parx::map_collect(&plane_d[..], |v| *v as u8);
        let solved = poisson_channel(&img, &lap_x, &lap_y, rw, rh, &filter_x, &filter_y);
        crate::parx::chunks_exact_mut_enum(&mut out, 3, |i, px| px[c] = solved[i]);
    }
    crate::parx::chunks_exact_mut_enum(&mut blend[t * dst_w * 3..(t + rh) * dst_w * 3], dst_w * 3, |y, row| {
        row[l * 3..(l + rw) * 3].copy_from_slice(&out[y * rw * 3..(y + 1) * rw * 3]);
    });
    blend
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_sine_transform_inverts_itself() {
        let (w, h) = (7, 5);
        let src: Vec<f32> = (0..w * h).map(|i| (i as f32 * 0.37).sin() * 40.0).collect();
        let fwd = dst_transform(&src, w, h, false);
        let back = dst_transform(&fwd, w, h, true);
        // The transform of the reference is its own inverse, unscaled: the sine transform of
        // this construction carries the `1 / (2 n)` of the two inverse transforms inside the
        // imaginary part it reads.
        for i in 0..w * h {
            assert!((back[i] - src[i]).abs() < 1e-2, "{} {} {}", i, back[i], src[i]);
        }
    }

    #[test]
    fn the_clone_keeps_the_border_of_the_destination() {
        let (dw, dh) = (40usize, 40usize);
        let mut dst = vec![0u8; dw * dh * 3];
        for y in 0..dh {
            for x in 0..dw {
                for c in 0..3 {
                    dst[(y * dw + x) * 3 + c] = 60 + (x as u8 % 10) * 5;
                }
            }
        }
        let (sw, sh) = (13usize, 13usize);
        let mut src = vec![0u8; sw * sh * 3];
        for y in 0..sh {
            for x in 0..sw {
                for c in 0..3 {
                    src[(y * sw + x) * 3 + c] = 200;
                }
            }
        }
        let mut mask = vec![0u8; sw * sh];
        for y in 0..sh {
            for x in 0..sw {
                let dx = x as i64 - 6;
                let dy = y as i64 - 6;
                if dx * dx + dy * dy <= 25 {
                    mask[y * sw + x] = 255;
                }
            }
        }
        let out = seamless_clone_normal(&src, sw, sh, &dst, dw, dh, &mask, 20, 20);
        // Far from the patch nothing moved.
        assert_eq!(out[0], dst[0]);
        assert_eq!(out[(dw * dh - 1) * 3 + 2], dst[(dw * dh - 1) * 3 + 2]);
        // A constant patch has no gradient, so the answer inside the brush is the harmonic
        // interpolation of the window border, which is what OpenCV builds as well: the
        // centre leaves the destination level and lands elsewhere. What matters here is
        // that the border of the frame is untouched and the window is rewritten.
        let centre = (20 * dw + 20) * 3;
        assert_ne!(out[centre], dst[centre]);
    }

    #[test]
    fn an_empty_mask_leaves_the_destination() {
        let dst = vec![7u8; 20 * 20 * 3];
        let src = vec![9u8; 5 * 5 * 3];
        let mask = vec![0u8; 25];
        let out = seamless_clone_normal(&src, 5, 5, &dst, 20, 20, &mask, 10, 10);
        assert_eq!(out, dst);
    }
}
