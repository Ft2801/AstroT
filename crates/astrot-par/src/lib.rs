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

//! The element loops of the AstroT crates over whole buffers, run on every core. Each element is
//! computed from its own samples, so the result is the one of the loop in order, bit for bit; a
//! buffer shorter than [`MIN_LEN`] stays on the calling thread (a kernel, a pixel, a row).
//!
//! Every block of elements runs through a kernel compiled once per instruction set (AVX2 with
//! FMA and SSE4.1 on x86-64, NEON on AArch64, and the baseline of the target), the processor
//! picking the widest it supports on the first call. The closure of the caller is inlined into
//! the kernel, so its arithmetic is vectorized for that set. The floating point results do not
//! change: Rust never fuses a multiply and an add on its own and the vectorizer keeps the order of
//! every sum, so the wider code computes the same numbers as the baseline one.

pub mod middle;
pub mod rank;
pub mod stop;
pub mod taps;
pub mod weight;

use multiversion::multiversion;
use rayon::prelude::*;

/// The length from which a loop is split over the cores.
pub const MIN_LEN: usize = 1 << 15;
/// The elements a core takes at once.
const BLOCK: usize = 1 << 13;

#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_each<T, F: Fn(&mut T)>(s: &mut [T], f: &F) {
    for v in s.iter_mut() {
        f(v);
    }
}

#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_each_enum<T, F: Fn(usize, &mut T)>(s: &mut [T], base: usize, f: &F) {
    for (i, v) in s.iter_mut().enumerate() {
        f(base + i, v);
    }
}

#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_zip<T, U, F: Fn(&mut T, &U)>(s: &mut [T], o: &[U], f: &F) {
    for (a, b) in s.iter_mut().zip(o.iter()) {
        f(a, b);
    }
}

#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_zip_mut<T, U, F: Fn(&mut T, &mut U)>(s: &mut [T], o: &mut [U], f: &F) {
    for (a, b) in s.iter_mut().zip(o.iter_mut()) {
        f(a, b);
    }
}

#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_enum2<A, B, F: Fn(usize, &mut A, &mut B)>(a: &mut [A], b: &mut [B], base: usize, f: &F) {
    for (i, (x, y)) in a.iter_mut().zip(b.iter_mut()).enumerate() {
        f(base + i, x, y);
    }
}

#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_enum3<A, B, C, F: Fn(usize, &mut A, &mut B, &mut C)>(a: &mut [A], b: &mut [B], c: &mut [C], base: usize, f: &F) {
    for (i, ((x, y), z)) in a.iter_mut().zip(b.iter_mut()).zip(c.iter_mut()).enumerate() {
        f(base + i, x, y, z);
    }
}

/// Runs `f` compiled for the widest instruction set of the processor: the body of a loop that is
/// split over the cores by its own rayon iterator (a row of the stack with its scratch buffers)
/// is inlined here and vectorized like the element kernels, with the same results.
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
pub fn simd<R, F: FnOnce() -> R>(f: F) -> R {
    f()
}

/// The rows of a block: `f(first + i, row)` for each chunk of `n` (the last one shorter when
/// `exact` is off and the length is not a multiple of `n`, left out when it is on).
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_rows<T, F: Fn(usize, &mut [T])>(s: &mut [T], n: usize, first: usize, exact: bool, f: &F) {
    if exact {
        for (i, c) in s.chunks_exact_mut(n).enumerate() {
            f(first + i, c);
        }
    } else {
        for (i, c) in s.chunks_mut(n).enumerate() {
            f(first + i, c);
        }
    }
}

/// The rows of a block with a per-worker scratch value.
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_rows_init<T, S, F: Fn(usize, &mut [T], &mut S)>(s: &mut [T], n: usize, first: usize, exact: bool, scratch: &mut S, f: &F) {
    if exact {
        for (i, c) in s.chunks_exact_mut(n).enumerate() {
            f(first + i, c, scratch);
        }
    } else {
        for (i, c) in s.chunks_mut(n).enumerate() {
            f(first + i, c, scratch);
        }
    }
}

/// The rows of two slices in lockstep.
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_rows2<A, B, F: Fn(usize, &mut [A], &mut [B])>(a: &mut [A], b: &mut [B], n: usize, first: usize, f: &F) {
    for (i, (ra, rb)) in a.chunks_mut(n).zip(b.chunks_mut(n)).enumerate() {
        f(first + i, ra, rb);
    }
}

/// The rows of three slices in lockstep.
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn kernel_rows3<A, B, C, F: Fn(usize, &mut [A], &mut [B], &mut [C])>(a: &mut [A], b: &mut [B], c: &mut [C], n: usize, first: usize, f: &F) {
    for (i, ((ra, rb), rc)) in a.chunks_mut(n).zip(b.chunks_mut(n)).zip(c.chunks_mut(n)).enumerate() {
        f(first + i, ra, rb, rc);
    }
}

/// The rows of `s` in blocks of whole rows, on every core when the buffer is long.
fn rows<T: Send>(s: &mut [T], n: usize, exact: bool, f: &(impl Fn(usize, &mut [T]) + Sync + Send)) {
    if n == 0 {
        return;
    }
    if s.len() < MIN_LEN {
        kernel_rows(s, n, 0, exact, f);
    } else {
        let per = (BLOCK / n).max(1);
        s.par_chunks_mut(n * per).enumerate().for_each(|(k, block)| kernel_rows(block, n, k * per, exact, f));
    }
}

/// The rows of `s` with a per-worker scratch value allocated once per thread instead of per row.
fn rows_init<T: Send, S>(
    s: &mut [T],
    n: usize,
    exact: bool,
    init: &(impl Fn() -> S + Sync + Send),
    f: &(impl Fn(usize, &mut [T], &mut S) + Sync + Send),
) {
    if n == 0 {
        return;
    }
    if s.len() < MIN_LEN {
        let mut scratch = init();
        kernel_rows_init(s, n, 0, exact, &mut scratch, f);
    } else {
        let per = (BLOCK / n).max(1);
        s.par_chunks_mut(n * per)
            .enumerate()
            .for_each_init(init, |scratch, (k, block)| kernel_rows_init(block, n, k * per, exact, scratch, f));
    }
}

/// `for v in s.iter_mut()`.
pub fn each_mut<T: Send>(s: &mut [T], f: impl Fn(&mut T) + Sync + Send) {
    stop::point();
    if s.len() < MIN_LEN {
        kernel_each(s, &f);
    } else {
        s.par_chunks_mut(BLOCK).for_each(|c| kernel_each(c, &f));
    }
}

/// `for (i, v) in s.iter_mut().enumerate()`.
pub fn each_mut_enum<T: Send>(s: &mut [T], f: impl Fn(usize, &mut T) + Sync + Send) {
    stop::point();
    if s.len() < MIN_LEN {
        kernel_each_enum(s, 0, &f);
    } else {
        s.par_chunks_mut(BLOCK).enumerate().for_each(|(k, c)| kernel_each_enum(c, k * BLOCK, &f));
    }
}

/// `for (a, b) in s.iter_mut().zip(o.iter())`: as far as the shorter of the two.
pub fn each_mut_zip<T: Send, U: Sync>(s: &mut [T], o: &[U], f: impl Fn(&mut T, &U) + Sync + Send) {
    stop::point();
    let n = s.len().min(o.len());
    let (s, o) = (&mut s[..n], &o[..n]);
    if n < MIN_LEN {
        kernel_zip(s, o, &f);
    } else {
        s.par_chunks_mut(BLOCK).zip(o.par_chunks(BLOCK)).for_each(|(a, b)| kernel_zip(a, b, &f));
    }
}

/// `for (a, b) in s.iter_mut().zip(o.iter_mut())`.
pub fn each_mut_zip_mut<T: Send, U: Send>(s: &mut [T], o: &mut [U], f: impl Fn(&mut T, &mut U) + Sync + Send) {
    stop::point();
    let n = s.len().min(o.len());
    let (s, o) = (&mut s[..n], &mut o[..n]);
    if n < MIN_LEN {
        kernel_zip_mut(s, o, &f);
    } else {
        s.par_chunks_mut(BLOCK).zip(o.par_chunks_mut(BLOCK)).for_each(|(a, b)| kernel_zip_mut(a, b, &f));
    }
}

/// `for c in s.chunks_exact_mut(n)`.
pub fn chunks_exact_mut<T: Send>(s: &mut [T], n: usize, f: impl Fn(&mut [T]) + Sync + Send) {
    stop::point();
    rows(s, n, true, &|_, c: &mut [T]| f(c));
}

/// `for c in s.chunks_mut(n)`.
pub fn chunks_mut<T: Send>(s: &mut [T], n: usize, f: impl Fn(&mut [T]) + Sync + Send) {
    stop::point();
    rows(s, n, false, &|_, c: &mut [T]| f(c));
}

/// `for (i, c) in s.chunks_mut(n).enumerate()` (a row loop when `n` is the width).
pub fn chunks_mut_enum<T: Send>(s: &mut [T], n: usize, f: impl Fn(usize, &mut [T]) + Sync + Send) {
    stop::point();
    rows(s, n, false, &f);
}

/// `for (i, c) in s.chunks_exact_mut(n).enumerate()`.
pub fn chunks_exact_mut_enum<T: Send>(s: &mut [T], n: usize, f: impl Fn(usize, &mut [T]) + Sync + Send) {
    stop::point();
    rows(s, n, true, &f);
}

/// Like [`chunks_mut_enum`], with one scratch value created per worker thread via `init`.
pub fn chunks_mut_enum_init<T: Send, S>(
    s: &mut [T],
    n: usize,
    init: impl Fn() -> S + Sync + Send,
    f: impl Fn(usize, &mut [T], &mut S) + Sync + Send,
) {
    stop::point();
    rows_init(s, n, false, &init, &f);
}

/// Like [`chunks_exact_mut_enum`], with one scratch value created per worker thread via `init`.
pub fn chunks_exact_mut_enum_init<T: Send, S>(
    s: &mut [T],
    n: usize,
    init: impl Fn() -> S + Sync + Send,
    f: impl Fn(usize, &mut [T], &mut S) + Sync + Send,
) {
    stop::point();
    rows_init(s, n, true, &init, &f);
}

/// Like [`chunks_mut_enum_init`], for the rows whose work is greater than their length tells: `cost`
/// is the number of samples a row goes through, and it decides how the rows are shared out.
pub fn costly_rows_init<T: Send, S>(
    s: &mut [T],
    n: usize,
    cost: usize,
    init: impl Fn() -> S + Sync + Send,
    f: impl Fn(usize, &mut [T], &mut S) + Sync + Send,
) {
    stop::point();
    if n == 0 {
        return;
    }
    if s.len().div_ceil(n) * cost < MIN_LEN {
        kernel_rows_init(s, n, 0, false, &mut init(), &f);
    } else {
        let per = (BLOCK / cost.max(1)).max(1);
        s.par_chunks_mut(n * per)
            .enumerate()
            .for_each_init(&init, |scratch, (k, block)| kernel_rows_init(block, n, k * per, false, scratch, &f));
    }
}

/// Row loop over two slices in lockstep, avoiding per-pixel index division and modulo.
pub fn chunks_mut_enum2<A: Send, B: Send>(a: &mut [A], b: &mut [B], n: usize, f: impl Fn(usize, &mut [A], &mut [B]) + Sync + Send) {
    stop::point();
    if n == 0 {
        return;
    }
    let len = a.len().min(b.len());
    let (a, b) = (&mut a[..len], &mut b[..len]);
    if len < MIN_LEN {
        kernel_rows2(a, b, n, 0, &f);
    } else {
        let per = (BLOCK / n).max(1);
        a.par_chunks_mut(n * per).zip(b.par_chunks_mut(n * per)).enumerate().for_each(|(k, (ba, bb))| kernel_rows2(ba, bb, n, k * per, &f));
    }
}

/// Row loop over three slices in lockstep, avoiding per-pixel index division and modulo.
pub fn chunks_mut_enum3<A: Send, B: Send, C: Send>(
    a: &mut [A],
    b: &mut [B],
    c: &mut [C],
    n: usize,
    f: impl Fn(usize, &mut [A], &mut [B], &mut [C]) + Sync + Send,
) {
    stop::point();
    if n == 0 {
        return;
    }
    let len = a.len().min(b.len()).min(c.len());
    let (a, b, c) = (&mut a[..len], &mut b[..len], &mut c[..len]);
    if len < MIN_LEN {
        kernel_rows3(a, b, c, n, 0, &f);
    } else {
        let per = (BLOCK / n).max(1);
        a.par_chunks_mut(n * per)
            .zip(b.par_chunks_mut(n * per))
            .zip(c.par_chunks_mut(n * per))
            .enumerate()
            .for_each(|(k, ((ba, bb), bc))| kernel_rows3(ba, bb, bc, n, k * per, &f));
    }
}

/// `v.sort_by(f32::total_cmp)`: a total order, so the sorted buffer is the same whichever way it
/// is sorted; a long one is sorted on every core.
pub fn sort_total(v: &mut [f32]) {
    stop::point();
    if v.len() < MIN_LEN {
        v.sort_unstable_by(f32::total_cmp);
    } else {
        v.par_sort_unstable_by(f32::total_cmp);
    }
}

/// The two middle order statistics of `v` in the order of `f32::total_cmp`:
/// `(sorted[(n - 1) / 2], sorted[n / 2])`, the same element twice for an odd count; `None` when
/// `v` is empty. A selection instead of a sort (`v` is reordered): under a total order two
/// samples that compare equal have the same bits, so these are the very values of the sorted
/// buffer.
pub fn mid_pair_total(v: &mut [f32]) -> Option<(f32, f32)> {
    stop::point();
    let n = v.len();
    if n == 0 {
        return None;
    }
    if n >= 1 << 17 {
        let [lo, hi] = rank::total(v, [(n - 1) / 2, n / 2]);
        return Some((lo, hi));
    }
    let (left, m, _) = v.select_nth_unstable_by(n / 2, f32::total_cmp);
    let hi = *m;
    let lo = if n.is_multiple_of(2) { left.iter().copied().max_by(f32::total_cmp).unwrap_or(hi) } else { hi };
    Some((lo, hi))
}

/// [`mid_pair_total`] for `f64` samples (`f64::total_cmp`).
pub fn mid_pair_total64(v: &mut [f64]) -> Option<(f64, f64)> {
    stop::point();
    let n = v.len();
    if n == 0 {
        return None;
    }
    let (left, m, _) = v.select_nth_unstable_by(n / 2, f64::total_cmp);
    let hi = *m;
    let lo = if n.is_multiple_of(2) { left.iter().copied().max_by(f64::total_cmp).unwrap_or(hi) } else { hi };
    Some((lo, hi))
}

/// `v.sort_by(f64::total_cmp)`.
pub fn sort_total64(v: &mut [f64]) {
    stop::point();
    if v.len() < MIN_LEN {
        v.sort_unstable_by(f64::total_cmp);
    } else {
        v.par_sort_unstable_by(f64::total_cmp);
    }
}

/// `v.sort_by(cmp)`: a stable sort gives one order only, so the long buffers are sorted on every
/// core with the same result.
pub fn sort_stable<T: Send>(v: &mut [T], cmp: impl Fn(&T, &T) -> std::cmp::Ordering + Sync) {
    stop::point();
    if v.len() < MIN_LEN {
        v.sort_by(cmp);
    } else {
        v.par_sort_by(cmp);
    }
}

/// `(0..n).map(f).collect::<Vec<_>>()`, in order. The values are written over a buffer of the empty
/// ones, so that the loop runs through the kernels as the others do.
pub fn collect_range<U: Send + Clone + Default>(n: usize, f: impl Fn(usize) -> U + Sync + Send) -> Vec<U> {
    let mut out = vec![U::default(); n];
    each_mut_enum(&mut out, |i, v| *v = f(i));
    out
}

/// `s.iter().map(f).collect::<Vec<_>>()`, in order.
pub fn map_collect<T: Sync, U: Send + Clone + Default>(s: &[T], f: impl Fn(&T) -> U + Sync + Send) -> Vec<U> {
    let mut out = vec![U::default(); s.len()];
    each_mut_zip(&mut out, s, |v, x| *v = f(x));
    out
}

/// `s.to_vec()`, copied on every core.
pub fn copied<T: Copy + Default + Send + Sync>(s: &[T]) -> Vec<T> {
    map_collect(s, |v| *v)
}

/// `parts.concat()`, copied on every core: the planes of an image one after the other.
pub fn concat<T: Copy + Default + Send + Sync>(parts: &[Vec<T>]) -> Vec<T> {
    let mut out = vec![T::default(); parts.iter().map(Vec::len).sum()];
    let mut rest = &mut out[..];
    for part in parts {
        let (to, after) = rest.split_at_mut(part.len());
        each_mut_zip(to, part, |v, x| *v = *x);
        rest = after;
    }
    out
}

/// [`collect_range`] for a few long pieces of work (a plane, a frame, a line): each one goes to a
/// core, however short the list is. A stop is seen between one piece and the next.
pub fn task_range<U: Send>(n: usize, f: impl Fn(usize) -> U + Sync + Send) -> Vec<U> {
    let token = stop::token();
    token.point();
    let one = |i: usize| {
        token.point();
        f(i)
    };
    if n < 2 { (0..n).map(one).collect() } else { (0..n).into_par_iter().map(one).collect() }
}

/// [`map_collect`] for a few long pieces of work.
pub fn tasks<T: Sync, U: Send>(s: &[T], f: impl Fn(&T) -> U + Sync + Send) -> Vec<U> {
    task_range(s.len(), |i| f(&s[i]))
}

/// [`each_mut`] for a few long pieces of work.
pub fn each_task<T: Send>(s: &mut [T], f: impl Fn(&mut T) + Sync + Send) {
    let token = stop::token();
    token.point();
    let one = |v: &mut T| {
        token.point();
        f(v);
    };
    if s.len() < 2 { s.iter_mut().for_each(one) } else { s.par_iter_mut().for_each(one) }
}

/// `for i in 0..n { a[i] = ...; b[i] = ...; }` with the two slices written at `i` only.
pub fn each_mut_enum2<A: Send, B: Send>(a: &mut [A], b: &mut [B], f: impl Fn(usize, &mut A, &mut B) + Sync + Send) {
    stop::point();
    let n = a.len().min(b.len());
    let (a, b) = (&mut a[..n], &mut b[..n]);
    if n < MIN_LEN {
        kernel_enum2(a, b, 0, &f);
    } else {
        a.par_chunks_mut(BLOCK).zip(b.par_chunks_mut(BLOCK)).enumerate().for_each(|(k, (x, y))| kernel_enum2(x, y, k * BLOCK, &f));
    }
}

/// The same with three slices.
pub fn each_mut_enum3<A: Send, B: Send, C: Send>(
    a: &mut [A],
    b: &mut [B],
    c: &mut [C],
    f: impl Fn(usize, &mut A, &mut B, &mut C) + Sync + Send,
) {
    stop::point();
    let n = a.len().min(b.len()).min(c.len());
    let (a, b, c) = (&mut a[..n], &mut b[..n], &mut c[..n]);
    if n < MIN_LEN {
        kernel_enum3(a, b, c, 0, &f);
    } else {
        a.par_chunks_mut(BLOCK)
            .zip(b.par_chunks_mut(BLOCK))
            .zip(c.par_chunks_mut(BLOCK))
            .enumerate()
            .for_each(|(k, ((x, y), z))| kernel_enum3(x, y, z, k * BLOCK, &f));
    }
}

/// A histogram of `bins` counts: `bin` gives the bin of a sample (or none), and the counts of
/// the blocks are added together, so the histogram is the same as the one counted in order.
pub fn histogram<T: Sync>(s: &[T], bins: usize, bin: impl Fn(&T) -> Option<usize> + Sync + Send) -> Vec<u64> {
    stop::point();
    let count = |part: &[T]| {
        let mut h = vec![0u64; bins];
        for v in part {
            if let Some(b) = bin(v)
                && b < bins
            {
                h[b] += 1;
            }
        }
        h
    };
    if s.len() < MIN_LEN {
        return count(s);
    }
    // one histogram per worker, not per block: with many bins the blocks would spend their time
    // clearing and adding up tables; the counts are integers, the same in any order
    s.par_chunks(1 << 16)
        .fold(
            || vec![0u64; bins],
            |mut h, part| {
                for v in part {
                    if let Some(b) = bin(v)
                        && b < bins
                    {
                        h[b] += 1;
                    }
                }
                h
            },
        )
        .reduce(
            || vec![0u64; bins],
            |mut a, b| {
                for (x, y) in a.iter_mut().zip(&b) {
                    *x += *y;
                }
                a
            },
        )
}

/// The smallest and the largest sample, those that are not numbers left out: infinity and its opposite
/// when there is none.
pub fn extremes(s: &[f32]) -> (f32, f32) {
    stop::point();
    let none = (f32::INFINITY, f32::NEG_INFINITY);
    let wider = |(lo, hi): (f32, f32), (a, b): (f32, f32)| (lo.min(a), hi.max(b));
    let of = |part: &[f32]| {
        simd(|| {
            let (blocks, rest) = part.as_chunks::<16>();
            let (mut lo, mut hi) = ([none.0; 16], [none.1; 16]);
            for block in blocks {
                for ((lo, hi), v) in lo.iter_mut().zip(&mut hi).zip(block) {
                    *lo = if *v < *lo { *v } else { *lo };
                    *hi = if *v > *hi { *v } else { *hi };
                }
            }
            lo.into_iter().zip(hi).chain(rest.iter().map(|v| (*v, *v))).fold(none, wider)
        })
    };
    if s.len() < MIN_LEN { of(s) } else { s.par_chunks(BLOCK).map(of).reduce(|| none, wider) }
}

/// What `of` finds in every block of `s`, in the order of the blocks: `of` gets the index of the first
/// sample of the block and the block. For the sums and the searches whose result does not depend on
/// how the samples are grouped (whole numbers, extremes, the first of the equals).
pub fn blocks<T: Sync, R: Send>(s: &[T], of: impl Fn(usize, &[T]) -> R + Sync + Send) -> Vec<R> {
    stop::point();
    if s.is_empty() {
        return Vec::new();
    }
    if s.len() < MIN_LEN {
        return vec![simd(|| of(0, s))];
    }
    let per = 1 << 16;
    s.par_chunks(per).enumerate().map(|(k, part)| simd(|| of(k * per, part))).collect()
}

/// What `keep` makes of the samples it accepts, in their order.
pub fn gather<T: Sync, U: Send + Copy>(s: &[T], keep: impl Fn(usize, &T) -> Option<U> + Sync + Send) -> Vec<U> {
    let mut parts = blocks(s, |first, part| part.iter().enumerate().filter_map(|(i, v)| keep(first + i, v)).collect::<Vec<U>>());
    if parts.len() == 1 { parts.pop().unwrap_or_default() } else { parts.concat() }
}

/// What `row` appends for each of `n` rows of about `width` samples, the rows in their order.
pub fn gather_rows<U: Send + Copy>(n: usize, width: usize, row: impl Fn(usize, &mut Vec<U>) + Sync + Send) -> Vec<U> {
    stop::point();
    let some = |from: usize, to: usize| {
        let mut out = Vec::new();
        simd(|| (from..to).for_each(|y| row(y, &mut out)));
        out
    };
    let per = ((1 << 16) / width.max(1)).max(1);
    if n * width.max(1) < MIN_LEN || n <= per {
        return some(0, n);
    }
    (0..n.div_ceil(per)).into_par_iter().map(|k| some(k * per, ((k + 1) * per).min(n))).collect::<Vec<_>>().concat()
}

/// Moves the samples `keep` accepts to the front of `s`, in their order, and tells how many they are.
pub fn retain<T: Copy + Send>(s: &mut [T], keep: impl Fn(T) -> bool + Sync + Send) -> usize {
    stop::point();
    let pack = |part: &mut [T]| {
        let mut n = 0;
        for i in 0..part.len() {
            let v = part[i];
            if keep(v) {
                part[n] = v;
                n += 1;
            }
        }
        n
    };
    if s.len() < MIN_LEN {
        return pack(s);
    }
    let per = 1 << 16;
    let kept: Vec<usize> = s.par_chunks_mut(per).map(pack).collect();
    let mut n = 0;
    for (k, count) in kept.into_iter().enumerate() {
        s.copy_within(k * per..k * per + count, n);
        n += count;
    }
    n
}

/// Whether `pred` holds for one sample at least.
pub fn any<T: Sync>(s: &[T], pred: impl Fn(&T) -> bool + Sync + Send) -> bool {
    stop::point();
    if s.len() < MIN_LEN { s.iter().any(pred) } else { s.par_chunks(1 << 16).any(|part| part.iter().any(&pred)) }
}

/// Turns the rows of a plane upside down, in place.
pub fn flip_rows<T: Send>(plane: &mut [T], width: usize) {
    stop::point();
    if width == 0 {
        return;
    }
    let height = plane.len() / width;
    let (top, rest) = plane[..height * width].split_at_mut(height / 2 * width);
    let bottom = &mut rest[height % 2 * width..];
    let per = (BLOCK / width).max(1);
    if top.len() < MIN_LEN {
        top.chunks_exact_mut(width).zip(bottom.chunks_exact_mut(width).rev()).for_each(|(a, b)| a.swap_with_slice(b));
    } else {
        top.par_chunks_exact_mut(width)
            .zip(bottom.par_chunks_exact_mut(width).rev())
            .with_min_len(per)
            .for_each(|(a, b)| a.swap_with_slice(b));
    }
}

/// How many samples `pred` holds for, counted on every core.
pub fn count<T: Sync>(s: &[T], pred: impl Fn(&T) -> bool + Sync + Send) -> usize {
    stop::point();
    if s.len() < MIN_LEN { s.iter().filter(|v| pred(v)).count() } else { s.par_iter().filter(|v| pred(v)).count() }
}

/// `a.partial_cmp(&b)` for the numbers, NaN after every number (and equal to another NaN): the
/// order of a list without NaN is the one `partial_cmp` gives, and a list with NaN still has a
/// consistent order, which the sorts of the standard library require.
pub fn cmp_nan_last<T: PartialOrd>(a: T, b: T) -> std::cmp::Ordering {
    stop::point();
    #[allow(clippy::eq_op)]
    match a.partial_cmp(&b) {
        Some(o) => o,
        None => (a != a).cmp(&(b != b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes_are_joined_in_their_order_and_costly_rows_see_their_index() {
        let parts: Vec<Vec<u32>> = vec![(0..50_000).collect(), Vec::new(), (7..40_000).collect()];
        assert_eq!(concat(&parts), parts.concat());
        assert_eq!(copied(&parts[2]), parts[2]);
        for cost in [1, 1 << 20] {
            let mut rows = vec![0usize; 103];
            costly_rows_init(&mut rows, 10, cost, || 1usize, |i, row, one| row.fill(i + *one));
            assert!(rows.iter().enumerate().all(|(k, v)| *v == k / 10 + 1), "{rows:?}");
        }
    }

    #[test]
    fn the_extremes_leave_out_what_is_not_a_number() {
        assert_eq!(extremes(&[]), (f32::INFINITY, f32::NEG_INFINITY));
        for n in [3usize, 40, 200_003] {
            let mut v: Vec<f32> = (0..n).map(|i| (i * 7919 % 10_007) as f32).collect();
            v[n / 2] = f32::NAN;
            (v[0], v[n - 1]) = (-3.0, 2e6);
            assert_eq!(extremes(&v), (-3.0, 2e6));
        }
    }

    #[test]
    fn the_middle_pair_by_selection_is_the_one_of_the_sorted_buffer() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for n in [1usize, 2, 3, 4, 7, 8, 100, 101, 4096, 4097] {
            for _ in 0..20 {
                // repeated values, signed zeros, NaNs of both signs and infinities
                let pool = [0.0f32, -0.0, 1.0, -1.0, f32::NAN, -f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5, 0.25];
                let v: Vec<f32> = (0..n)
                    .map(|_| if next() % 4 == 0 { pool[(next() % 10) as usize] } else { (next() % 1000) as f32 / 37.0 - 13.0 })
                    .collect();
                let mut sorted = v.clone();
                sorted.sort_by(f32::total_cmp);
                let mut work = v.clone();
                let (lo, hi) = super::mid_pair_total(&mut work).unwrap_or((0.0, 0.0));
                assert_eq!((lo.to_bits(), hi.to_bits()), (sorted[(n - 1) / 2].to_bits(), sorted[n / 2].to_bits()), "n {n}");
                let v64: Vec<f64> = v.iter().map(|&x| f64::from(x)).collect();
                let mut s64 = v64.clone();
                s64.sort_by(f64::total_cmp);
                let mut w64 = v64.clone();
                let (lo, hi) = super::mid_pair_total64(&mut w64).unwrap_or((0.0, 0.0));
                assert_eq!((lo.to_bits(), hi.to_bits()), (s64[(n - 1) / 2].to_bits(), s64[n / 2].to_bits()), "n {n}");
            }
        }
        assert!(super::mid_pair_total(&mut []).is_none());
    }

    /// The lengths around the thresholds: serial, the first parallel one, a partial last block.
    const LENS: [usize; 5] = [0, 7, MIN_LEN - 1, MIN_LEN, MIN_LEN + BLOCK + 13];

    fn sample(n: usize) -> Vec<f32> {
        (0..n).map(|i| ((i * 2_654_435_761) % 1_000_003) as f32 / 1_000_003.0 + 0.25).collect()
    }

    /// Every helper gives the loop in order bit for bit, whichever kernel the processor runs.
    #[test]
    fn the_helpers_match_the_loops_in_order() {
        for n in LENS {
            let src = sample(n);
            let f = |v: f32| (v * 1.7 + 0.3).sqrt().mul_add(0.5, v.ln_1p()) / (1.0 + v * v);
            let want: Vec<f32> = src.iter().map(|&v| f(v)).collect();
            let mut a = src.clone();
            each_mut(&mut a, |v| *v = f(*v));
            assert_eq!(
                a.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "each_mut {n}"
            );
            let mut b = vec![0.0f32; n];
            each_mut_enum(&mut b, |i, v| *v = f(src[i]) + i as f32);
            assert!(b.iter().enumerate().all(|(i, v)| v.to_bits() == (want[i] + i as f32).to_bits()), "each_mut_enum {n}");
            let mut c = vec![0.0f32; n];
            each_mut_zip(&mut c, &src, |o, &v| *o = f(v));
            assert_eq!(c, want, "each_mut_zip {n}");
            let (mut d, mut e) = (src.clone(), vec![0u32; n]);
            each_mut_enum2(&mut d, &mut e, |i, x, y| {
                *x = f(*x);
                *y = i as u32;
            });
            assert!(d == want && e.iter().enumerate().all(|(i, &y)| y as usize == i), "each_mut_enum2 {n}");
            assert_eq!(map_collect(&src, |&v| f(v)), want, "map_collect {n}");
        }
    }

    /// The row helpers see every row once with its index, the short last row included or left
    /// out as `chunks_mut` and `chunks_exact_mut` do.
    #[test]
    fn the_row_helpers_keep_the_rows_and_their_order() {
        for (len, w) in [(MIN_LEN + 5 * 997 + 3, 997usize), (100, 9), (MIN_LEN * 2, 1 << 14), (MIN_LEN + 1, 1)] {
            let mut a = vec![0usize; len];
            chunks_mut_enum(&mut a, w, |y, row| {
                for (x, v) in row.iter_mut().enumerate() {
                    *v = y * w + x + 1;
                }
            });
            assert!(a.iter().enumerate().all(|(i, &v)| v == i + 1), "chunks_mut_enum {len} {w}");
            let mut b = vec![0usize; len];
            chunks_exact_mut_enum(&mut b, w, |y, row| row.iter_mut().for_each(|v| *v = y + 1));
            let full = len / w * w;
            assert!(
                b[..full].iter().enumerate().all(|(i, &v)| v == i / w + 1) && b[full..].iter().all(|&v| v == 0),
                "chunks_exact {len} {w}"
            );
        }
    }

    #[test]
    fn the_gathered_samples_keep_their_order() {
        for n in LENS {
            let src = sample(n);
            let keep = |v: f32| v > 0.6 && v < 1.1;
            let want: Vec<f32> = src.iter().copied().filter(|v| keep(*v)).collect();
            assert_eq!(gather(&src, |i, v| keep(*v).then(|| src[i])), want, "gather {n}");
            let mut packed = src.clone();
            let kept = retain(&mut packed, keep);
            assert_eq!(packed[..kept], want, "retain {n}");
            assert_eq!(any(&src, |v| *v == src[n / 2]), n > 0, "any {n}");
            assert!(!any(&src, |v| *v < 0.0), "any {n}");
            let sum: usize = blocks(&src, |first, part| (first..first + part.len()).sum::<usize>()).into_iter().sum();
            assert_eq!(sum, (0..n).sum::<usize>(), "blocks {n}");
        }
        for (h, w) in [(0usize, 5usize), (7, 3), (700, 311), (3, 90_001)] {
            let src: Vec<usize> = (0..w * h).collect();
            assert_eq!(gather_rows(h, w, |y, out| out.extend_from_slice(&src[y * w..(y + 1) * w])), src, "gather_rows {h} {w}");
            let mut turned = src.clone();
            flip_rows(&mut turned, w);
            let want: Vec<usize> = src.chunks(w).rev().flatten().copied().collect();
            assert_eq!(turned, want, "flip_rows {h} {w}");
        }
    }

    #[test]
    fn few_long_pieces_keep_their_order() {
        for n in [0usize, 1, 2, 7, 300] {
            let want: Vec<usize> = (0..n).map(|i| i * i).collect();
            assert_eq!(task_range(n, |i| i * i), want);
            let mut items: Vec<usize> = (0..n).collect();
            assert_eq!(tasks(&items, |i| i * i), want);
            each_task(&mut items, |v| *v *= *v);
            assert_eq!(items, want);
        }
    }

    #[test]
    fn two_long_pieces_run_together() {
        // each one waits for the other: one after the other they would never end
        if rayon::current_num_threads() < 2 {
            return;
        }
        let here = std::sync::atomic::AtomicUsize::new(0);
        let met = task_range(2, |_| {
            here.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let start = std::time::Instant::now();
            while here.load(std::sync::atomic::Ordering::SeqCst) < 2 && start.elapsed().as_secs() < 20 {
                std::thread::yield_now();
            }
            here.load(std::sync::atomic::Ordering::SeqCst) == 2
        });
        assert_eq!(met, [true, true]);
    }
}
