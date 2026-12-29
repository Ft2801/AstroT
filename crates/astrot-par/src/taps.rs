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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! Sums over the neighbours of every sample: the convolutions of the suite.
//!
//! A loop over the taps for one sample, then for the next, uses one lane of the processor and, along
//! a column, jumps a whole row at every tap. Here [`LANES`] samples go through the taps side by
//! side. Each sample still adds its own taps in the order given, one after the other, so the result
//! is the one of the plain loop, bit for bit; only the order in which the samples are worked out
//! changes. The columns are taken in strips narrow enough for the rows of the kernel to stay in the
//! cache from one output row to the next.

use multiversion::multiversion;
use rayon::prelude::*;

use crate::stop;

/// The samples worked out side by side.
const LANES: usize = 32;
/// The bytes of the rows of a kernel kept in the cache of a core while a strip goes down.
const STRIP_BYTES: usize = 192 << 10;
/// The most rows of a strip a core takes at once.
const BAND: usize = 64;

/// `out[x] = end(step(.. step(first(src[at + x]), k0, src[o0 + x]) .., kn, src[on + x]))` for the
/// taps `(k, o)` of `rest` in their order.
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
pub fn sums<T: Copy, K: Copy, A: Copy + Default, O>(
    src: &[T],
    out: &mut [O],
    at: usize,
    rest: &[(K, usize)],
    first: impl Fn(T) -> A,
    step: impl Fn(A, K, T) -> A,
    end: impl Fn(A) -> O,
) {
    let mut x = 0;
    let (blocks, last) = out.as_chunks_mut::<LANES>();
    for o in blocks {
        let mut acc = [A::default(); LANES];
        for (a, &v) in acc.iter_mut().zip(&src[at + x..at + x + LANES]) {
            *a = first(v);
        }
        for &(k, from) in rest {
            for (a, &v) in acc.iter_mut().zip(&src[from + x..from + x + LANES]) {
                *a = step(*a, k, v);
            }
        }
        for (o, &a) in o.iter_mut().zip(&acc) {
            *o = end(a);
        }
        x += LANES;
    }
    for o in last {
        let mut a = first(src[at + x]);
        for &(k, from) in rest {
            a = step(a, k, src[from + x]);
        }
        *o = end(a);
        x += 1;
    }
}

/// [`sums`] of a symmetric kernel: every tap `(k, o, p)` takes the two samples at `o` and `p`.
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
pub fn pairs<T: Copy, K: Copy, A: Copy + Default, O>(
    src: &[T],
    out: &mut [O],
    at: usize,
    rest: &[(K, usize, usize)],
    first: impl Fn(T) -> A,
    step: impl Fn(A, K, T, T) -> A,
    end: impl Fn(A) -> O,
) {
    let mut x = 0;
    let (blocks, last) = out.as_chunks_mut::<LANES>();
    for o in blocks {
        let mut acc = [A::default(); LANES];
        for (a, &v) in acc.iter_mut().zip(&src[at + x..at + x + LANES]) {
            *a = first(v);
        }
        for &(k, p, q) in rest {
            let (p, q) = (&src[p + x..p + x + LANES], &src[q + x..q + x + LANES]);
            for ((a, &v), &w) in acc.iter_mut().zip(p).zip(q) {
                *a = step(*a, k, v, w);
            }
        }
        for (o, &a) in o.iter_mut().zip(&acc) {
            *o = end(a);
        }
        x += LANES;
    }
    for o in last {
        let mut a = first(src[at + x]);
        for &(k, p, q) in rest {
            a = step(a, k, src[p + x], src[q + x]);
        }
        *o = end(a);
        x += 1;
    }
}

/// `row` with `margin` samples before and after it, taken where `index` says the positions outside
/// `0..row.len()` are: the sample `x` of the row is at `x + margin` of `line`.
pub fn extend<T: Copy, U>(line: &mut Vec<U>, row: &[T], margin: usize, index: impl Fn(i64) -> usize, of: impl Fn(T) -> U) {
    let (n, m) = (row.len() as i64, margin as i64);
    line.clear();
    line.reserve(row.len() + 2 * margin);
    line.extend((-m..0).map(|i| of(row[index(i)])));
    line.extend(row.iter().map(|&v| of(v)));
    line.extend((n..n + m).map(|i| of(row[index(i)])));
}

/// The rows of `dst`, `w` samples wide, in strips: `f(y, x0, part)` for the samples from `x0` of the
/// row `y`, on every core. `taps` rows of `size` bytes a sample are read for each output row, and the
/// strips are as wide as the cache of a core holds for them. `scratch` is made once per thread.
pub fn strips<T: Send, S>(
    dst: &mut [T],
    w: usize,
    taps: usize,
    size: usize,
    scratch: impl Fn() -> S + Sync + Send,
    f: impl Fn(usize, usize, &mut [T], &mut S) + Sync + Send,
) {
    stop::point();
    if w == 0 || dst.is_empty() {
        return;
    }
    let h = dst.len().div_ceil(w);
    let band = h.div_ceil(4 * rayon::current_num_threads().max(1)).clamp(1, BAND);
    let strip = (STRIP_BYTES / ((taps + band) * size).max(1)).next_multiple_of(LANES).clamp(4 * LANES, w.max(4 * LANES));
    let work = |first: usize, rows: &mut [T], s: &mut S| {
        for x0 in (0..w).step_by(strip) {
            for (i, row) in rows.chunks_mut(w).enumerate() {
                let x1 = (x0 + strip).min(row.len());
                if x0 < x1 {
                    f(first + i, x0, &mut row[x0..x1], s);
                }
            }
        }
    };
    if dst.len() < crate::MIN_LEN {
        work(0, dst, &mut scratch());
    } else {
        dst.par_chunks_mut(band * w).enumerate().for_each_init(scratch, |s, (k, rows)| work(k * band, rows, s));
    }
}

/// `dst`, `w` samples wide, in strips of whole columns, one to a core: `f(x0, rows)` with the part of
/// every row from the column `x0`. For what runs down the columns and depends on the row above.
pub fn columns<T: Send>(dst: &mut [T], w: usize, f: impl Fn(usize, &mut [&mut [T]]) + Sync + Send) {
    /// The columns of a strip.
    const WIDE: usize = 8 * LANES;
    stop::point();
    if w == 0 || dst.is_empty() {
        return;
    }
    let small = dst.len() < crate::MIN_LEN;
    let wide = if small { w } else { WIDE };
    let h = dst.len().div_ceil(w);
    let mut parts: Vec<Vec<&mut [T]>> = (0..w.div_ceil(wide)).map(|_| Vec::with_capacity(h)).collect();
    for row in dst.chunks_mut(w) {
        for (part, piece) in parts.iter_mut().zip(row.chunks_mut(wide)) {
            part.push(piece);
        }
    }
    if small {
        parts.iter_mut().enumerate().for_each(|(i, rows)| f(i * wide, rows));
    } else {
        parts.par_iter_mut().enumerate().for_each(|(i, rows)| f(i * wide, rows));
    }
}

/// One tap of a kernel over a plane: its weight and the sample it takes, from the one worked out, in
/// columns and in rows.
pub type Tap<K> = (K, isize, isize);

/// A kernel over a plane `w` samples wide, on every core: each sample adds the `taps` in their order,
/// the first one through `first`. Where the kernel leaves the plane, `edge(x, y)` gives the sample.
#[allow(clippy::too_many_arguments)]
pub fn plane<T: Copy + Sync, K: Copy + Sync + Send, A: Copy + Default, O: Send>(
    src: &[T],
    dst: &mut [O],
    w: usize,
    taps: &[Tap<K>],
    first: impl Fn(T) -> A + Sync + Send,
    step: impl Fn(A, K, T) -> A + Sync + Send,
    end: impl Fn(A) -> O + Sync + Send,
    edge: impl Fn(usize, usize) -> O + Sync + Send,
) {
    let Some(((_, fx, fy), rest)) = taps.split_first() else { return };
    let span = |of: fn(&Tap<K>) -> isize| {
        let at = taps.iter().map(of);
        (at.clone().min().unwrap_or(0).min(0).unsigned_abs(), at.max().unwrap_or(0).max(0) as usize)
    };
    let ((left, right), (up, down)) = (span(|t| t.1), span(|t| t.2));
    let h = src.len() / w.max(1);
    strips(dst, w, up + down + 1, size_of::<T>(), Vec::new, |y, x0, out, offsets: &mut Vec<(K, usize)>| {
        let inside = if y >= up && y + down < h { left..w.saturating_sub(right) } else { 0..0 };
        let (a, b) = (inside.start.max(x0), inside.end.min(x0 + out.len()));
        if a >= b {
            return out.iter_mut().enumerate().for_each(|(i, o)| *o = edge(x0 + i, y));
        }
        let at = |dx: isize, dy: isize| (y * w + a).wrapping_add_signed(dy * w as isize + dx);
        offsets.clear();
        offsets.extend(rest.iter().map(|&(k, dx, dy)| (k, at(dx, dy))));
        let (before, others) = out.split_at_mut(a - x0);
        let (middle, after) = others.split_at_mut(b - a);
        before.iter_mut().enumerate().for_each(|(i, o)| *o = edge(x0 + i, y));
        sums(src, middle, at(*fx, *fy), offsets, &first, &step, &end);
        after.iter_mut().enumerate().for_each(|(i, o)| *o = edge(b + i, y));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: usize, h: usize) -> Vec<f32> {
        (0..w * h).map(|i| ((i * 2_654_435_761) % 1_000_003) as f32 / 1_000_003.0 - 0.2).collect()
    }

    fn mirrored(p: i64, n: usize) -> usize {
        let n = n as i64;
        let p = if p < 0 { -p } else { p };
        (if p >= n { 2 * n - 2 - p } else { p }) as usize
    }

    #[test]
    fn the_lanes_add_the_taps_in_the_order_of_the_plain_loop() {
        for (w, h) in [(7usize, 5usize), (31, 9), (32, 9), (33, 40), (701, 97)] {
            let src = picture(w, h);
            for half in [1usize, 2, 4] {
                let k: Vec<f32> = (0..=2 * half).map(|i| 0.31 / (1.0 + i as f32)).collect();
                // along the rows
                let mut want = vec![0f32; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let mut s = 0f32;
                        for (j, kj) in k.iter().enumerate() {
                            s += kj * src[y * w + mirrored(x as i64 + j as i64 - half as i64, w)];
                        }
                        want[y * w + x] = s;
                    }
                }
                let rest: Vec<(f32, usize)> = k.iter().copied().enumerate().skip(1).map(|(j, k)| (k, j)).collect();
                let mut got = vec![0f32; w * h];
                crate::chunks_mut_enum_init(&mut got, w, Vec::new, |y, out, line| {
                    extend(line, &src[y * w..(y + 1) * w], half, |i| mirrored(i, w), |v| v);
                    sums(line, out, 0, &rest, |v| 0.0 + k[0] * v, |a, k, v| a + k * v, |a| a);
                });
                assert!(want.iter().zip(&got).all(|(a, b)| a.to_bits() == b.to_bits()), "rows {w}x{h} {half}");
                // along the columns, the taps in pairs around the centre
                let row = |y: i64| mirrored(y, h) * w;
                for y in 0..h as i64 {
                    for x in 0..w {
                        let mut s = k[half] * src[row(y) + x];
                        for j in 1..=half as i64 {
                            s = f32::mul_add(k[half + j as usize], src[row(y + j) + x] + src[row(y - j) + x], s);
                        }
                        want[y as usize * w + x] = s;
                    }
                }
                strips(&mut got, w, 2 * half + 1, 4, Vec::new, |y, x0, out, rest: &mut Vec<_>| {
                    rest.clear();
                    let y = y as i64;
                    rest.extend((1..=half as i64).map(|j| (k[half + j as usize], row(y + j) + x0, row(y - j) + x0)));
                    pairs(&src, out, row(y) + x0, rest, |v| k[half] * v, |a, k, p, q| f32::mul_add(k, p + q, a), |a| a);
                });
                assert!(want.iter().zip(&got).all(|(a, b)| a.to_bits() == b.to_bits()), "columns {w}x{h} {half}");
            }
        }
    }

    #[test]
    fn a_kernel_over_a_plane_is_the_plain_loop() {
        for (w, h) in [(3usize, 4usize), (9, 200), (300, 7), (250, 201)] {
            let src = picture(w, h);
            let taps: Vec<Tap<f32>> =
                (-2..=1).flat_map(|dx| (-1..=2).map(move |dy| (0.07 * (dx * 3 + dy) as f32 + 0.21, dx as isize, dy as isize))).collect();
            let sum = |x: usize, y: usize| {
                let mut s = 0f32;
                for &(k, dx, dy) in &taps {
                    let (sx, sy) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    if sx < w && sy < h {
                        s += k * src[sy * w + sx];
                    }
                }
                s
            };
            let mut got = vec![0f32; w * h];
            plane(&src, &mut got, w, &taps, |v| 0.0 + taps[0].0 * v, |s, k, v| s + k * v, |s| s, sum);
            assert!(got.iter().enumerate().all(|(i, v)| v.to_bits() == sum(i % w, i / w).to_bits()), "{w}x{h}");
        }
    }
}
