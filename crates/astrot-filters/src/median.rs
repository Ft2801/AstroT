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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use astrot_stats::robust::{quickmedian_f32, quickmedian_u16, roundf_to_word};

use crate::parx::middle;

/// `intpf(a, b, c) = a * (b - c) + c`, in single precision.
#[inline]
pub fn intpf(a: f32, b: f32, c: f32) -> f32 {
    a * (b - c) + c
}

/// Samples of the window of radius `r` centred on `(x, y)`, clipped to the image, row by row.
fn clipped_window<T: Copy>(src: &[T], w: usize, h: usize, x: usize, y: usize, r: usize, buf: &mut Vec<T>) {
    buf.clear();
    let (y0, y1) = (y.saturating_sub(r), (y + r).min(h - 1));
    let (x0, x1) = (x.saturating_sub(r), (x + r).min(w - 1));
    for yy in y0..=y1 {
        buf.extend_from_slice(&src[yy * w + x0..=yy * w + x1]);
    }
}

/// True when `ksize` is a kernel size the engine accepts (odd, 3 to 15).
pub fn valid_ksize(ksize: usize) -> bool {
    ksize % 2 == 1 && (3..=15).contains(&ksize)
}

/// Median filter of one float plane (`w` x `h`, rows in the engine's memory order).
pub fn median_filter_f32(src: &[f32], w: usize, h: usize, ksize: usize, amount: f32) -> Vec<f32> {
    let mut dst = vec![0f32; w * h];
    if w == 0 || h == 0 || src.len() < w * h {
        return dst;
    }
    let r = (ksize.max(1) - 1) / 2;
    let alone = |x: usize, y: usize| {
        let mut buf = Vec::with_capacity(ksize * ksize);
        clipped_window(src, w, h, x, y, r, &mut buf);
        intpf(amount, quickmedian_f32(&mut buf) as f32, src[y * w + x])
    };
    // a selection meets the samples that are not numbers in its own order: those planes keep it
    if valid_ksize(ksize) && crate::parx::count(src, |v| v.is_nan()) == 0 {
        middle::medians(&src[..w * h], &mut dst, w, ksize, middle::key_of, |m, v| intpf(amount, middle::of_key(m), v), alone);
    } else {
        crate::parx::chunks_mut_enum(&mut dst, w, |y, row| row.iter_mut().enumerate().for_each(|(x, o)| *o = alone(x, y)));
    }
    dst
}

/// Median filter of one 16-bit plane (`w` x `h`, rows in the engine's memory order).
pub fn median_filter_u16(src: &[u16], w: usize, h: usize, ksize: usize, amount: f32) -> Vec<u16> {
    let mut dst = vec![0u16; w * h];
    if w == 0 || h == 0 || src.len() < w * h {
        return dst;
    }
    let r = (ksize.max(1) - 1) / 2;
    let end = |m: f32, v: u16| roundf_to_word(intpf(amount, m, f32::from(v)));
    let alone = |x: usize, y: usize| {
        let mut buf = Vec::with_capacity(ksize * ksize);
        clipped_window(src, w, h, x, y, r, &mut buf);
        end(quickmedian_u16(&mut buf) as f32, src[y * w + x])
    };
    if valid_ksize(ksize) {
        middle::medians(&src[..w * h], &mut dst, w, ksize, i32::from, |m, v| end(m as f32, v), alone);
    } else {
        crate::parx::chunks_mut_enum(&mut dst, w, |y, row| row.iter_mut().enumerate().for_each(|(x, o)| *o = alone(x, y)));
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interior_is_the_window_median_and_borders_are_clipped() {
        let (w, h) = (5usize, 4usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 7) % 11) as f32).collect();
        let out = median_filter_f32(&src, w, h, 3, 1.0);
        // interior pixel (2, 1): 3x3 window rows 0..=2, columns 1..=3
        let mut win: Vec<f32> = (0..3).flat_map(|y| (1..4).map(move |x| ((y * w + x) * 7 % 11) as f32)).collect();
        win.sort_by(f32::total_cmp);
        assert_eq!(out[w + 2], win[4]);
        // corner (0, 0): 2x2 clipped window, sorting network, even case
        let mut c = [src[0], src[1], src[w], src[w + 1]];
        c.sort_by(f32::total_cmp);
        assert_eq!(out[0], ((c[1] + c[2]) as f64 / 2.0) as f32);
    }

    #[test]
    fn modulation_blends_with_the_source() {
        let src = vec![0.0f32, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        let out = median_filter_f32(&src, 3, 3, 3, 0.5);
        assert_eq!(out[4], intpf(0.5, 0.0, 1.0));
        let s16: Vec<u16> = vec![0, 0, 0, 0, 65535, 0, 0, 0, 0];
        let o16 = median_filter_u16(&s16, 3, 3, 3, 0.5);
        assert_eq!(o16[4], 32768);
        assert!(valid_ksize(15) && !valid_ksize(4) && !valid_ksize(17) && !valid_ksize(1));
    }
}
