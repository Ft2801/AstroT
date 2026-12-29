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

//! The medians of the square windows around every sample.
//!
//! Finding the middle of each window by itself sorts the same samples again and again and keeps the
//! processor guessing at every comparison. Here the columns of the windows are put in order once for
//! all the windows they belong to, and the rest is a fixed list of exchanges, the same for every
//! window, that [`LANES`] windows go through side by side. The median of an odd window is one of its
//! samples, so the way it is found does not change it.

use multiversion::multiversion;

use crate::taps;

/// The windows worked out side by side.
const LANES: usize = 16;

/// Two places put in order: the lesser goes to the first, the greater to the second.
#[derive(Debug, Clone, Copy)]
struct Exchange {
    a: u8,
    b: u8,
    /// Which of the two are read again: the first, the second or both.
    keep: (bool, bool),
}

/// The exchanges that sort `n` places (Batcher's odd-even merge).
fn sorting(n: usize) -> Vec<(usize, usize)> {
    let mut list = Vec::new();
    let t = n.next_power_of_two();
    let mut p = t / 2;
    while p > 0 {
        let (mut q, mut r, mut d) = (t / 2, 0, p);
        loop {
            list.extend((0..n.saturating_sub(d)).filter(|i| i & p == r).map(|i| (i, i + d)));
            if q == p {
                break;
            }
            d = q - p;
            q /= 2;
            r = p;
        }
        p /= 2;
    }
    list
}

/// Marks the results of `list` that are read again, the places `wanted` at the end, and drops the
/// exchanges none of whose results is.
fn alive(list: &[(usize, usize)], places: usize, wanted: impl Fn(usize) -> bool) -> Vec<Exchange> {
    let mut needed: Vec<bool> = (0..places).map(wanted).collect();
    let mut out = Vec::new();
    for &(a, b) in list.iter().rev() {
        let keep = (needed[a], needed[b]);
        if keep != (false, false) {
            out.push(Exchange { a: a as u8, b: b as u8, keep });
            (needed[a], needed[b]) = (true, true);
        }
    }
    out.reverse();
    out
}

/// The exchanges that leave the median of a window of `k` sorted columns (place `row * k + column`)
/// in the place given with them.
fn middle_of(k: usize) -> (Vec<Exchange>, usize) {
    let n = k * k;
    let mut list = Vec::new();
    for row in 0..k {
        list.extend(sorting(k).into_iter().map(|(a, b)| (row * k + a, row * k + b)));
    }
    // with the rows in order too, a sample is known to follow all those above and before it, and to
    // come before all those below and after it: what cannot be the middle one is left out
    let half = n / 2;
    let mut rest: Vec<usize> = (0..n).filter(|i| (i / k + 1) * (i % k + 1) <= half + 1 && (k - i / k) * (k - i % k) <= half + 1).collect();
    // the least and the greatest of just over half of the samples left are not the middle one either:
    // they go, another sample comes in, until three are left
    let mut held: Vec<usize> = rest.drain(..rest.len() / 2 + 2.min(rest.len() - rest.len() / 2)).collect();
    while held.len() > 1 {
        let (s, last) = (held.len(), held.len() - 1);
        list.extend((0..s / 2).map(|i| (held[i], held[last - i])));
        let low = s.div_ceil(2);
        list.extend((1..low).map(|i| (held[0], held[i])));
        list.extend((s / 2..last).map(|i| (held[i], held[last])));
        held.pop();
        held.remove(0);
        if !rest.is_empty() {
            held.push(rest.remove(0));
        }
    }
    let at = held.first().copied().unwrap_or(0);
    (alive(&list, n, |i| i == at), at)
}

/// Puts two places in order in every lane.
#[inline(always)]
fn exchange<const N: usize>(places: &mut [[i32; N]], e: Exchange) {
    let (a, b) = (places[usize::from(e.a)], places[usize::from(e.b)]);
    if e.keep.0 {
        for (o, (x, y)) in places[usize::from(e.a)].iter_mut().zip(a.iter().zip(&b)) {
            *o = *x.min(y);
        }
    }
    if e.keep.1 {
        for (o, (x, y)) in places[usize::from(e.b)].iter_mut().zip(a.iter().zip(&b)) {
            *o = *x.max(y);
        }
    }
}

/// Sorts the columns of the `k` rows of `lines`, each `n` long.
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn sort_columns(lines: &mut [i32], n: usize, sort: &[(usize, usize)]) {
    for &(a, b) in sort {
        let (first, second) = lines.split_at_mut(b * n);
        for (x, y) in first[a * n..(a + 1) * n].iter_mut().zip(&mut second[..n]) {
            (*x, *y) = ((*x).min(*y), (*x).max(*y));
        }
    }
}

/// The medians of the windows whose first column is each of the first `out.len()` ones of `lines`.
#[multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn middles(lines: &[i32], n: usize, k: usize, list: &[Exchange], at: usize, out: &mut [i32], places: &mut [[i32; LANES]]) {
    for (block, o) in out.chunks_mut(LANES).enumerate() {
        let x = block * LANES;
        for (row, places) in places.chunks_exact_mut(k).enumerate() {
            for (column, place) in places.iter_mut().enumerate() {
                let from = &lines[row * n + x + column..][..o.len()];
                if let Ok(from) = <&[i32; LANES]>::try_from(from) {
                    *place = *from;
                } else {
                    place[..from.len()].copy_from_slice(from);
                }
            }
        }
        for &e in list {
            exchange(places, e);
        }
        o.copy_from_slice(&places[at][..o.len()]);
    }
}

/// The largest side of a window [`medians`] takes.
pub const WIDEST: usize = 15;

/// The median of the window of side `k` (odd, up to [`WIDEST`]) around every sample of a plane `w`
/// samples wide, on every core. `key` turns a sample into a number in the same order and `end` makes the
/// result of the key of the median and of the sample itself; where the window leaves the plane,
/// `edge(x, y)` gives the result.
pub fn medians<T: Copy + Sync, O: Send>(
    src: &[T],
    dst: &mut [O],
    w: usize,
    k: usize,
    key: impl Fn(T) -> i32 + Sync + Send,
    end: impl Fn(i32, T) -> O + Sync + Send,
    edge: impl Fn(usize, usize) -> O + Sync + Send,
) {
    assert!(k % 2 == 1 && k <= WIDEST);
    let (r, h) = (k / 2, src.len() / w.max(1));
    let sort: Vec<(usize, usize)> = sorting(k);
    let (list, at) = middle_of(k);
    let scratch = || (Vec::new(), Vec::new(), vec![[0i32; LANES]; k * k]);
    taps::strips(
        dst,
        w,
        k,
        size_of::<i32>(),
        scratch,
        |y, x0, out, (lines, found, places): &mut (Vec<i32>, Vec<i32>, Vec<[i32; LANES]>)| {
            let inside = if y >= r && y + r < h { r..w.saturating_sub(r) } else { 0..0 };
            let (a, b) = (inside.start.max(x0), inside.end.min(x0 + out.len()));
            if a >= b {
                return out.iter_mut().enumerate().for_each(|(i, o)| *o = edge(x0 + i, y));
            }
            let n = b - a + 2 * r;
            lines.clear();
            for row in y - r..=y + r {
                lines.extend(src[row * w + a - r..][..n].iter().map(|&v| key(v)));
            }
            sort_columns(lines, n, &sort);
            found.resize(b - a, 0);
            middles(lines, n, k, &list, at, found, places);
            let (before, others) = out.split_at_mut(a - x0);
            let (middle, after) = others.split_at_mut(b - a);
            before.iter_mut().enumerate().for_each(|(i, o)| *o = edge(x0 + i, y));
            for ((o, &m), &v) in middle.iter_mut().zip(found.iter()).zip(&src[y * w + a..]) {
                *o = end(m, v);
            }
            after.iter_mut().enumerate().for_each(|(i, o)| *o = edge(b + i, y));
        },
    );
}

/// The place of a sample in the order of `f32::total_cmp`, as a number.
#[inline(always)]
pub fn key_of(v: f32) -> i32 {
    let bits = v.to_bits() as i32;
    bits ^ ((bits >> 31) as u32 >> 1) as i32
}

/// The sample of a [`key_of`].
#[inline(always)]
pub fn of_key(key: i32) -> f32 {
    f32::from_bits((key ^ ((key >> 31) as u32 >> 1) as i32) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_give_the_middle_sample_of_their_sorted_list() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for k in (1..=WIDEST).step_by(2) {
            for (w, h) in [(k, k), (k + 40, k + 9), (4, 40), (211, 160)] {
                if w * h > 40 * 1000 && k > 7 {
                    continue;
                }
                // few values, repeated often, or all different; numbers of every kind
                let odd = [f32::NAN, -f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.0, 0.0, f32::MIN_POSITIVE, -1.0];
                let src: Vec<f32> = (0..w * h)
                    .map(|i| match next() % 8 {
                        0 => odd[(next() % 8) as usize],
                        1..=3 => (next() % 5) as f32,
                        _ => (next() % 100_000) as f32 / 997.0 - i as f32 / 500.0,
                    })
                    .collect();
                let mut got = vec![0f32; w * h];
                medians(&src, &mut got, w, k, key_of, |m, _| of_key(m), |_, _| 7.5);
                let r = k / 2;
                for (i, v) in got.iter().enumerate() {
                    let (x, y) = (i % w, i / w);
                    let want = if x < r || y < r || x + r >= w || y + r >= h {
                        7.5
                    } else {
                        let mut all: Vec<f32> = (y - r..=y + r).flat_map(|y| src[y * w + x - r..=y * w + x + r].to_vec()).collect();
                        all.sort_by(f32::total_cmp);
                        all[k * k / 2]
                    };
                    assert_eq!(v.to_bits(), want.to_bits(), "{k} {w}x{h} at {x} {y}");
                }
            }
        }
    }
}
