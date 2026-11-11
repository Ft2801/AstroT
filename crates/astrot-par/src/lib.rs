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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! The element loops of the AstroT crates over whole buffers, run on every core. Each element is
//! computed from its own samples, so the result is the one of the loop in order, bit for bit; a
//! buffer shorter than [`MIN_LEN`] stays on the calling thread (a kernel, a pixel, a row).

use rayon::prelude::*;

/// The length from which a loop is split over the cores.
pub const MIN_LEN: usize = 1 << 15;
/// The elements a core takes at once.
const BLOCK: usize = 1 << 13;

/// `for v in s.iter_mut()`.
pub fn each_mut<T: Send>(s: &mut [T], f: impl Fn(&mut T) + Sync + Send) {
    if s.len() < MIN_LEN {
        s.iter_mut().for_each(f);
    } else {
        s.par_iter_mut().with_min_len(BLOCK).for_each(f);
    }
}

/// `for (i, v) in s.iter_mut().enumerate()`.
pub fn each_mut_enum<T: Send>(s: &mut [T], f: impl Fn(usize, &mut T) + Sync + Send) {
    if s.len() < MIN_LEN {
        s.iter_mut().enumerate().for_each(|(i, v)| f(i, v));
    } else {
        s.par_iter_mut().with_min_len(BLOCK).enumerate().for_each(|(i, v)| f(i, v));
    }
}

/// `for (a, b) in s.iter_mut().zip(o.iter())`: as far as the shorter of the two.
pub fn each_mut_zip<T: Send, U: Sync>(s: &mut [T], o: &[U], f: impl Fn(&mut T, &U) + Sync + Send) {
    let n = s.len().min(o.len());
    let (s, o) = (&mut s[..n], &o[..n]);
    if n < MIN_LEN {
        s.iter_mut().zip(o.iter()).for_each(|(a, b)| f(a, b));
    } else {
        s.par_iter_mut().with_min_len(BLOCK).zip(o.par_iter()).for_each(|(a, b)| f(a, b));
    }
}

/// `for (a, b) in s.iter_mut().zip(o.iter_mut())`.
pub fn each_mut_zip_mut<T: Send, U: Send>(s: &mut [T], o: &mut [U], f: impl Fn(&mut T, &mut U) + Sync + Send) {
    let n = s.len().min(o.len());
    let (s, o) = (&mut s[..n], &mut o[..n]);
    if n < MIN_LEN {
        s.iter_mut().zip(o.iter_mut()).for_each(|(a, b)| f(a, b));
    } else {
        s.par_iter_mut().with_min_len(BLOCK).zip(o.par_iter_mut()).for_each(|(a, b)| f(a, b));
    }
}

/// `for c in s.chunks_exact_mut(n)`.
pub fn chunks_exact_mut<T: Send>(s: &mut [T], n: usize, f: impl Fn(&mut [T]) + Sync + Send) {
    if n == 0 {
        return;
    }
    if s.len() < MIN_LEN {
        s.chunks_exact_mut(n).for_each(f);
    } else {
        s.par_chunks_exact_mut(n).with_min_len((BLOCK / n).max(1)).for_each(f);
    }
}

/// `for c in s.chunks_mut(n)`.
pub fn chunks_mut<T: Send>(s: &mut [T], n: usize, f: impl Fn(&mut [T]) + Sync + Send) {
    if n == 0 {
        return;
    }
    if s.len() < MIN_LEN {
        s.chunks_mut(n).for_each(f);
    } else {
        s.par_chunks_mut(n).with_min_len((BLOCK / n).max(1)).for_each(f);
    }
}

/// `for (i, c) in s.chunks_mut(n).enumerate()` (a row loop when `n` is the width).
pub fn chunks_mut_enum<T: Send>(s: &mut [T], n: usize, f: impl Fn(usize, &mut [T]) + Sync + Send) {
    if n == 0 {
        return;
    }
    if s.len() < MIN_LEN {
        s.chunks_mut(n).enumerate().for_each(|(i, c)| f(i, c));
    } else {
        s.par_chunks_mut(n).enumerate().for_each(|(i, c)| f(i, c));
    }
}

/// `for (i, c) in s.chunks_exact_mut(n).enumerate()`.
pub fn chunks_exact_mut_enum<T: Send>(s: &mut [T], n: usize, f: impl Fn(usize, &mut [T]) + Sync + Send) {
    if n == 0 {
        return;
    }
    if s.len() < MIN_LEN {
        s.chunks_exact_mut(n).enumerate().for_each(|(i, c)| f(i, c));
    } else {
        s.par_chunks_exact_mut(n).enumerate().for_each(|(i, c)| f(i, c));
    }
}

/// `v.sort_by(f32::total_cmp)`: a total order, so the sorted buffer is the same whichever way it
/// is sorted; a long one is sorted on every core.
pub fn sort_total(v: &mut [f32]) {
    if v.len() < MIN_LEN {
        v.sort_unstable_by(f32::total_cmp);
    } else {
        v.par_sort_unstable_by(f32::total_cmp);
    }
}

/// `v.sort_by(f64::total_cmp)`.
pub fn sort_total64(v: &mut [f64]) {
    if v.len() < MIN_LEN {
        v.sort_unstable_by(f64::total_cmp);
    } else {
        v.par_sort_unstable_by(f64::total_cmp);
    }
}

/// `v.sort_by(cmp)`: a stable sort gives one order only, so the long buffers are sorted on every
/// core with the same result.
pub fn sort_stable<T: Send>(v: &mut [T], cmp: impl Fn(&T, &T) -> std::cmp::Ordering + Sync) {
    if v.len() < MIN_LEN {
        v.sort_by(cmp);
    } else {
        v.par_sort_by(cmp);
    }
}

/// `(0..n).map(f).collect::<Vec<_>>()`, in order.
pub fn collect_range<U: Send>(n: usize, f: impl Fn(usize) -> U + Sync + Send) -> Vec<U> {
    if n < MIN_LEN { (0..n).map(f).collect() } else { (0..n).into_par_iter().with_min_len(BLOCK).map(f).collect() }
}

/// `s.iter().map(f).collect::<Vec<_>>()`, in order.
pub fn map_collect<T: Sync, U: Send>(s: &[T], f: impl Fn(&T) -> U + Sync + Send) -> Vec<U> {
    if s.len() < MIN_LEN { s.iter().map(f).collect() } else { s.par_iter().with_min_len(BLOCK).map(f).collect() }
}

/// `for i in 0..n { a[i] = ...; b[i] = ...; }` with the two slices written at `i` only.
pub fn each_mut_enum2<A: Send, B: Send>(a: &mut [A], b: &mut [B], f: impl Fn(usize, &mut A, &mut B) + Sync + Send) {
    let n = a.len().min(b.len());
    let (a, b) = (&mut a[..n], &mut b[..n]);
    if n < MIN_LEN {
        a.iter_mut().zip(b.iter_mut()).enumerate().for_each(|(i, (x, y))| f(i, x, y));
    } else {
        a.par_iter_mut().with_min_len(BLOCK).zip(b.par_iter_mut()).enumerate().for_each(|(i, (x, y))| f(i, x, y));
    }
}

/// The same with three slices.
pub fn each_mut_enum3<A: Send, B: Send, C: Send>(
    a: &mut [A],
    b: &mut [B],
    c: &mut [C],
    f: impl Fn(usize, &mut A, &mut B, &mut C) + Sync + Send,
) {
    let n = a.len().min(b.len()).min(c.len());
    let (a, b, c) = (&mut a[..n], &mut b[..n], &mut c[..n]);
    if n < MIN_LEN {
        a.iter_mut().zip(b.iter_mut()).zip(c.iter_mut()).enumerate().for_each(|(i, ((x, y), z))| f(i, x, y, z));
    } else {
        a.par_iter_mut()
            .with_min_len(BLOCK)
            .zip(b.par_iter_mut())
            .zip(c.par_iter_mut())
            .enumerate()
            .for_each(|(i, ((x, y), z))| f(i, x, y, z));
    }
}

/// A histogram of `bins` counts: `bin` gives the bin of a sample (or none), and the counts of
/// the blocks are added together, so the histogram is the same as the one counted in order.
pub fn histogram<T: Sync>(s: &[T], bins: usize, bin: impl Fn(&T) -> Option<usize> + Sync + Send) -> Vec<u64> {
    let count = |part: &[T]| {
        let mut h = vec![0u64; bins];
        for v in part {
            if let Some(b) = bin(v) {
                if b < bins {
                    h[b] += 1;
                }
            }
        }
        h
    };
    if s.len() < MIN_LEN {
        return count(s);
    }
    s.par_chunks(1 << 16).map(count).reduce(
        || vec![0u64; bins],
        |mut a, b| {
            for (x, y) in a.iter_mut().zip(&b) {
                *x += *y;
            }
            a
        },
    )
}

/// How many samples `pred` holds for, counted on every core.
pub fn count<T: Sync>(s: &[T], pred: impl Fn(&T) -> bool + Sync + Send) -> usize {
    if s.len() < MIN_LEN { s.iter().filter(|v| pred(v)).count() } else { s.par_iter().filter(|v| pred(v)).count() }
}

/// `a.partial_cmp(&b)` for the numbers, NaN after every number (and equal to another NaN): the
/// order of a list without NaN is the one `partial_cmp` gives, and a list with NaN still has a
/// consistent order, which the sorts of the standard library require.
pub fn cmp_nan_last<T: PartialOrd>(a: T, b: T) -> std::cmp::Ordering {
    #[allow(clippy::eq_op)]
    match a.partial_cmp(&b) {
        Some(o) => o,
        None => (a != a).cmp(&(b != b)),
    }
}
