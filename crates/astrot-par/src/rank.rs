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

//! Order statistics of long buffers (medians and percentiles of a whole image) without a copy and on
//! every core: the samples are counted by the upper half of their bits, then those that share it with
//! the one looked for by the lower half. The value is the one of the sorted buffer, bit for bit.

/// The samples from which counting is quicker than a selection on a copy.
const LONG: usize = 1 << 17;

/// The place of a sample in the order of `f32::total_cmp`, as a whole number.
fn key(v: f32) -> u32 {
    let bits = v.to_bits();
    if bits >> 31 == 1 { !bits } else { bits | 1 << 31 }
}

/// The sample [`key`] comes from.
fn sample(key: u32) -> f32 {
    f32::from_bits(if key >> 31 == 1 { key & !(1 << 31) } else { !key })
}

/// `sorted[k]` for each of `ranks`, all under the length of `v`, in the order of `f32::total_cmp`.
pub fn total<const N: usize>(v: &[f32], ranks: [usize; N]) -> [f32; N] {
    of(v, ranks, key)
}

/// [`total`] with the samples that are not numbers after all the others, whatever their sign.
pub fn nan_last<const N: usize>(v: &[f32], ranks: [usize; N]) -> [f32; N] {
    of(v, ranks, |v| if v.is_nan() { key(f32::NAN) } else { key(v) })
}

fn of<const N: usize>(v: &[f32], ranks: [usize; N], key: impl Fn(f32) -> u32 + Sync + Send) -> [f32; N] {
    if v.len() < LONG {
        let mut copy: Vec<u32> = v.iter().map(|v| key(*v)).collect();
        return ranks.map(|k| sample(*copy.select_nth_unstable(k).1));
    }
    // the bin of the sample of rank `k` and how many samples come before it
    let find = |bins: &[u64], k: u64| {
        let mut before = 0;
        for (bin, n) in bins.iter().enumerate() {
            if before + n > k {
                return (bin as u32, before);
            }
            before += n;
        }
        (u32::from(u16::MAX), before)
    };
    let upper = super::histogram(v, 1 << 16, |v| Some((key(*v) >> 16) as usize));
    let mut lower: Option<(u32, Vec<u64>)> = None;
    ranks.map(|k| {
        let (top, before) = find(&upper, k as u64);
        if lower.as_ref().is_none_or(|(of, _)| *of != top) {
            let bin = |v: &f32| Some(key(*v)).filter(|k| k >> 16 == top).map(|k| (k & 0xFFFF) as usize);
            lower = Some((top, super::histogram(v, 1 << 16, bin)));
        }
        let low = lower.as_ref().map_or(0, |(_, bins)| find(bins, k as u64 - before).0);
        sample(top << 16 | low)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ranks_are_those_of_the_sorted_buffer() {
        let odd = [f32::NAN, -f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.0, 1e-40];
        for n in [1usize, 2, 501, LONG + 1, 3 * LONG] {
            let make = |i: usize| {
                let r = (i as u32).wrapping_mul(2_654_435_761);
                if r.is_multiple_of(97) {
                    odd[r as usize / 97 % odd.len()]
                } else {
                    0.1 + (r >> 12) as f32 * 1e-8 - f32::from(r & 1 == 1) * 0.1
                }
            };
            let v: Vec<f32> = (0..n).map(make).collect();
            let mut sorted = v.clone();
            sorted.sort_unstable_by(f32::total_cmp);
            let ranks = [0, (n - 1) / 2, n / 2, n - 1, n / 100];
            assert_eq!(total(&v, ranks).map(f32::to_bits), ranks.map(|k| sorted[k].to_bits()), "{n}");
            sorted.sort_by(|a, b| crate::cmp_nan_last(a, b));
            let same = |a: f32, b: f32| a == b || (a.is_nan() && b.is_nan());
            assert!(nan_last(&v, ranks).iter().zip(ranks).all(|(a, k)| same(*a, sorted[k])), "{n}");
        }
        assert_eq!(total(&vec![0.25; 2 * LONG], [0, LONG]), [0.25; 2]);
    }
}
