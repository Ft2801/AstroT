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

//! The `qsort` of the Windows C runtime. It is not stable: where elements compare equal, what the
//! reference finds at the top of a sorted list depends on this algorithm.

use std::cmp::Ordering;

const CUTOFF: usize = 8;

fn shortsort<T>(v: &mut [T], lo: usize, mut hi: usize, cmp: &impl Fn(&T, &T) -> Ordering) {
    while hi > lo {
        let mut max = lo;
        for p in lo + 1..=hi {
            if cmp(&v[p], &v[max]) == Ordering::Greater {
                max = p;
            }
        }
        v.swap(max, hi);
        hi -= 1;
    }
}

/// Sorts `v` exactly as `qsort` does, with its order among the elements that compare equal.
pub fn qsort<T>(v: &mut [T], cmp: impl Fn(&T, &T) -> Ordering) {
    // The C runtime of Linux and macOS keeps equal elements in their order.
    if !cfg!(windows) {
        v.sort_by(|a, b| cmp(a, b));
        return;
    }
    if v.len() < 2 {
        return;
    }
    // Signed positions: the partition walks one step past either end of a range.
    let at = |i: isize| i as usize;
    let mut stack: Vec<(isize, isize)> = Vec::new();
    let (mut lo, mut hi) = (0isize, v.len() as isize - 1);
    loop {
        let size = (hi - lo) as usize + 1;
        if size <= CUTOFF {
            shortsort(v, at(lo), at(hi), &cmp);
        } else {
            let mut mid = lo + (size / 2) as isize;
            if cmp(&v[at(lo)], &v[at(mid)]) == Ordering::Greater {
                v.swap(at(lo), at(mid));
            }
            if cmp(&v[at(lo)], &v[at(hi)]) == Ordering::Greater {
                v.swap(at(lo), at(hi));
            }
            if cmp(&v[at(mid)], &v[at(hi)]) == Ordering::Greater {
                v.swap(at(mid), at(hi));
            }
            let (mut loguy, mut higuy) = (lo, hi);
            loop {
                if mid > loguy {
                    loop {
                        loguy += 1;
                        if !(loguy < mid && cmp(&v[at(loguy)], &v[at(mid)]) != Ordering::Greater) {
                            break;
                        }
                    }
                }
                if mid <= loguy {
                    loop {
                        loguy += 1;
                        if !(loguy <= hi && cmp(&v[at(loguy)], &v[at(mid)]) != Ordering::Greater) {
                            break;
                        }
                    }
                }
                loop {
                    higuy -= 1;
                    if !(higuy > mid && cmp(&v[at(higuy)], &v[at(mid)]) == Ordering::Greater) {
                        break;
                    }
                }
                if higuy < loguy {
                    break;
                }
                v.swap(at(loguy), at(higuy));
                if mid == higuy {
                    mid = loguy;
                }
            }
            higuy += 1;
            if mid < higuy {
                loop {
                    higuy -= 1;
                    if !(higuy > mid && cmp(&v[at(higuy)], &v[at(mid)]) == Ordering::Equal) {
                        break;
                    }
                }
            }
            if mid >= higuy {
                loop {
                    higuy -= 1;
                    if !(higuy > lo && cmp(&v[at(higuy)], &v[at(mid)]) == Ordering::Equal) {
                        break;
                    }
                }
            }
            if higuy - lo >= hi - loguy {
                if lo < higuy {
                    stack.push((lo, higuy));
                }
                if loguy < hi {
                    lo = loguy;
                    continue;
                }
            } else {
                if loguy < hi {
                    stack.push((loguy, hi));
                }
                if lo < higuy {
                    hi = higuy;
                    continue;
                }
            }
        }
        match stack.pop() {
            Some((l, h)) => (lo, hi) = (l, h),
            None => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sorts_any_list() {
        let mut state = 12345u64;
        for n in [0usize, 1, 2, 7, 8, 9, 100, 5000] {
            let mut v: Vec<u32> = (0..n)
                .map(|_| {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    (state >> 40) as u32 % 50
                })
                .collect();
            let mut expected = v.clone();
            expected.sort_unstable();
            qsort(&mut v, |a, b| a.cmp(b));
            assert_eq!(v, expected);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn equal_elements_keep_their_order_outside_windows() {
        let mut v = vec![(1, 0), (1, 1), (0, 2), (1, 3)];
        qsort(&mut v, |a, b| a.0.cmp(&b.0));
        assert_eq!(v, vec![(0, 2), (1, 0), (1, 1), (1, 3)]);
    }

    #[cfg(windows)]
    #[test]
    fn the_order_of_equal_elements_is_that_of_the_selection_sort_below_the_cutoff() {
        // Each pass moves the last of the largest elements found first: (key, position).
        let mut v = vec![(1, 0), (1, 1), (0, 2), (1, 3)];
        qsort(&mut v, |a, b| a.0.cmp(&b.0));
        assert_eq!(v, vec![(0, 2), (1, 1), (1, 3), (1, 0)]);
    }
}
