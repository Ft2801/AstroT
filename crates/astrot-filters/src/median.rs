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
// -----------------------------------------------------------------------------

use astrot_stats::robust::{quickmedian_f32, quickmedian_u16, roundf_to_word};
use rayon::prelude::*;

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
    crate::parx::chunks_mut_enum_init(
        &mut dst[..],
        w,
        || Vec::with_capacity(ksize * ksize),
        |y, row, buf| {
            for (x, out) in row.iter_mut().enumerate() {
                clipped_window(src, w, h, x, y, r, buf);
                let m = quickmedian_f32(buf) as f32;
                *out = intpf(amount, m, src[y * w + x]);
            }
        },
    );
    dst
}

/// Median filter of one 16-bit plane (`w` x `h`, rows in the engine's memory order).
pub fn median_filter_u16(src: &[u16], w: usize, h: usize, ksize: usize, amount: f32) -> Vec<u16> {
    let mut dst = vec![0u16; w * h];
    if w == 0 || h == 0 || src.len() < w * h {
        return dst;
    }
    let r = (ksize.max(1) - 1) / 2;
    crate::parx::chunks_mut_enum_init(
        &mut dst[..],
        w,
        || Vec::with_capacity(ksize * ksize),
        |y, row, buf| {
            for (x, out) in row.iter_mut().enumerate() {
                clipped_window(src, w, h, x, y, r, buf);
                let m = quickmedian_u16(buf) as f32;
                *out = roundf_to_word(intpf(amount, m, f32::from(src[y * w + x])));
            }
        },
    );
    dst
}

/// Fenwick tree of counts over the ranks of a plane: add or take one occurrence of a rank, and the
/// rank of the k-th smallest occurrence, each in `O(log n)`.
struct RankCounts {
    tree: Vec<u32>,
    top: usize,
}

impl RankCounts {
    fn new(n: usize) -> Self {
        let top = if n == 0 { 0 } else { 1usize << (usize::BITS - 1 - n.leading_zeros()) };
        Self { tree: vec![0; n + 1], top }
    }

    fn add(&mut self, rank: usize, delta: i32) {
        let mut i = rank + 1;
        while i < self.tree.len() {
            self.tree[i] = self.tree[i].wrapping_add_signed(delta);
            i += i & i.wrapping_neg();
        }
    }

    /// The rank of the k-th smallest occurrence (0-based).
    fn kth(&self, k: u32) -> usize {
        let (mut pos, mut left, mut step) = (0usize, k, self.top);
        while step > 0 {
            let next = pos + step;
            if next < self.tree.len() && self.tree[next] <= left {
                pos = next;
                left -= self.tree[next];
            }
            step >>= 1;
        }
        pos
    }
}

/// Median filter with the edge pixels replicated: every output pixel is the element `len / 2` of
/// its `(2r+1)^2` window sorted with `f32::total_cmp`, the window reaching past the frame repeating
/// the nearest edge pixel. Exact for any radius.
///
/// Small windows select the element directly; larger ones slide Huang's window along each row over
/// the ranks of the plane in a Fenwick tree, `O(r log n)` per pixel instead of the `O(r^2 log r)` of
/// a sort, so a radius of hundreds of pixels stays practical. Bands of rows run on every core.
pub fn median_replicate(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let n = w * h;
    let mut dst = vec![0f32; n];
    if n == 0 || src.len() < n {
        return dst;
    }
    let side = 2 * r + 1;
    let clamp = |v: isize, hi: usize| v.clamp(0, hi as isize - 1) as usize;
    if r <= 3 {
        crate::parx::chunks_mut_enum_init(
            &mut dst[..],
            w,
            || Vec::with_capacity(side * side),
            |y, row, buf| {
                for (x, out) in row.iter_mut().enumerate() {
                    buf.clear();
                    for dy in -(r as isize)..=r as isize {
                        let yy = clamp(y as isize + dy, h);
                        for dx in -(r as isize)..=r as isize {
                            buf.push(src[yy * w + clamp(x as isize + dx, w)]);
                        }
                    }
                    let mid = buf.len() / 2;
                    *out = *buf.select_nth_unstable_by(mid, f32::total_cmp).1;
                }
            },
        );
        return dst;
    }
    // The ranks of the plane: ties keep the order of the samples, so equal values (equal bits
    // under `total_cmp`) stay interchangeable and the median is the same value a sort gives.
    let mut order: Vec<u32> = (0..n as u32).collect();
    if n >= astrot_par::MIN_LEN {
        order.par_sort_unstable_by(|a, b| src[*a as usize].total_cmp(&src[*b as usize]).then(a.cmp(b)));
    } else {
        order.sort_unstable_by(|a, b| src[*a as usize].total_cmp(&src[*b as usize]).then(a.cmp(b)));
    }
    let mut rank = vec![0u32; n];
    for (pos, &i) in order.iter().enumerate() {
        rank[i as usize] = pos as u32;
    }
    let k = (side * side / 2) as u32;
    let rows_per_band = h.div_ceil(rayon::current_num_threads().max(1) * 4).max(1);
    crate::parx::chunks_mut_enum(&mut dst[..], rows_per_band * w, |band, out| {
        let mut counts = RankCounts::new(n);
        let mut rows = Vec::with_capacity(side);
        let y0 = band * rows_per_band;
        for (dyr, row) in out.chunks_mut(w).enumerate() {
            let y = y0 + dyr;
            rows.clear();
            rows.extend((-(r as isize)..=r as isize).map(|dy| clamp(y as isize + dy, h) * w));
            for &ry in &rows {
                for dx in -(r as isize)..=r as isize {
                    counts.add(rank[ry + clamp(dx, w)] as usize, 1);
                }
            }
            for x in 0..w {
                row[x] = src[order[counts.kth(k)] as usize];
                if x + 1 < w {
                    let (gone, come) = (clamp(x as isize - r as isize, w), clamp(x as isize + 1 + r as isize, w));
                    for &ry in &rows {
                        counts.add(rank[ry + gone] as usize, -1);
                        counts.add(rank[ry + come] as usize, 1);
                    }
                }
            }
            // empty the tree for the next row
            let last = w - 1;
            for &ry in &rows {
                for dx in -(r as isize)..=r as isize {
                    counts.add(rank[ry + clamp(last as isize + dx, w)] as usize, -1);
                }
            }
        }
    });
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The definition: sort each replicated window.
    fn brute(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
        let mut out = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut win = Vec::new();
                for dy in -(r as isize)..=r as isize {
                    let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                    for dx in -(r as isize)..=r as isize {
                        win.push(src[yy * w + (x as isize + dx).clamp(0, w as isize - 1) as usize]);
                    }
                }
                win.sort_by(f32::total_cmp);
                out[y * w + x] = win[win.len() / 2];
            }
        }
        out
    }

    #[test]
    fn the_replicated_median_matches_the_sorted_window_bit_for_bit() {
        let (w, h) = (23usize, 17usize);
        // values with ties, signed zeros and a NaN, as the frames carry them
        let src: Vec<f32> = (0..w * h)
            .map(|i| match i % 29 {
                0 => f32::NAN,
                1 => -0.0,
                2 => 0.0,
                _ => ((i * 7919) % 97) as f32 / 97.0,
            })
            .collect();
        for r in [0usize, 1, 3, 4, 7, 12, 30] {
            let fast = median_replicate(&src, w, h, r);
            let slow = brute(&src, w, h, r);
            assert!(fast.iter().zip(&slow).all(|(a, b)| a.to_bits() == b.to_bits()), "radius {r}");
        }
    }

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
