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

//! The exponentials of the weights of a filter, in loops that work out several samples side by side:
//! no call and no branch, within two units of the last place of the exact value.

/// `e^x` for `x` from 0 down; 0 under the smallest normal number.
#[inline(always)]
pub fn exp32(x: f32) -> f32 {
    // 1.5 * 2^23: added to a number, it leaves the nearest whole one in the low bits
    const WHOLE: f32 = 12_582_912.0;
    let turns = x.max(-87.0) * std::f32::consts::LOG2_E + WHOLE;
    let n = turns - WHOLE;
    let r = (x.max(-87.0) - n * (355.0 / 512.0)) + n * 2.121_944_4e-4;
    let mut p = 1.987_569_1e-4f32;
    for c in [1.398_199_9e-3, 8.333_452e-3, 4.166_579_6e-2, 0.166_666_65, 0.5, 1.0, 1.0] {
        p = p * r + c;
    }
    let scale = f32::from_bits((turns.to_bits().wrapping_sub(WHOLE.to_bits()).wrapping_add(127)) << 23);
    if x < -87.0 { 0.0 } else { p * scale }
}

/// [`exp32`] in double precision, to about 1e-11 of the value: more than a sum kept in single
/// precision can show.
#[inline(always)]
pub fn exp64(x: f64) -> f64 {
    // 1.5 * 2^52
    const WHOLE: f64 = 6_755_399_441_055_744.0;
    let turns = x.max(-708.0) * std::f64::consts::LOG2_E + WHOLE;
    let n = turns - WHOLE;
    let r = (x.max(-708.0) - n * 0.693_145_751_953_125) - n * 1.428_606_820_309_417_2e-6;
    let mut p = 1.0 / 362_880.0;
    for c in [1.0 / 40_320.0, 1.0 / 5_040.0, 1.0 / 720.0, 1.0 / 120.0, 1.0 / 24.0, 1.0 / 6.0, 0.5, 1.0, 1.0] {
        p = p * r + c;
    }
    let scale = f64::from_bits((turns.to_bits().wrapping_sub(WHOLE.to_bits()).wrapping_add(1023)) << 52);
    if x < -708.0 { 0.0 } else { p * scale }
}

/// The natural logarithm of a normal number over zero, to a few units of the last place, in a form
/// that is worked out on many samples side by side.
#[inline(always)]
pub fn ln64(x: f64) -> f64 {
    // the bits of sqrt(1/2): the mantissa is brought between it and sqrt(2)
    const HALF_ROOT: u64 = 0x3FE6_A09E_667F_3BCD;
    // 2^52 + 2^51, and the same with 1023 added to the exponent it carries
    const WHOLE: f64 = 6_755_399_441_055_744.0;
    let shifted = x.to_bits().wrapping_sub(HALF_ROOT);
    // the exponent as a whole number, made a float through its bits
    let power = f64::from_bits((shifted >> 52).wrapping_add(2048) & 0xFFF | WHOLE.to_bits()) - (WHOLE + 2048.0);
    let m = f64::from_bits((shifted & 0x000F_FFFF_FFFF_FFFF).wrapping_add(HALF_ROOT));
    let s = (m - 1.0) / (m + 1.0);
    let q = s * s;
    let mut p = 1.0 / 23.0;
    for c in [1.0 / 21.0, 1.0 / 19.0, 1.0 / 17.0, 1.0 / 15.0, 1.0 / 13.0, 1.0 / 11.0, 1.0 / 9.0, 1.0 / 7.0, 0.2, 1.0 / 3.0] {
        p = p * q + c;
    }
    power * std::f64::consts::LN_2 + (2.0 * s + 2.0 * s * q * p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exponentials_are_close_to_the_exact_ones() {
        for i in 0..200_000 {
            let x = -f64::from(i) * 87.0 / 200_000.0;
            let (got, want) = (exp32(x as f32), f64::from(x as f32).exp());
            assert!((f64::from(got) - want).abs() <= 2.0 * f64::from(f32::EPSILON) * want, "{x}: {got} {want}");
            let x = -f64::from(i) * 708.0 / 200_000.0;
            assert!((exp64(x) - x.exp()).abs() <= 3e-11 * x.exp(), "{x}: {} {}", exp64(x), x.exp());
        }
        assert_eq!((exp32(0.0), exp64(0.0)), (1.0, 1.0));
        assert_eq!((exp32(-1e9), exp64(-1e9), exp32(f32::NEG_INFINITY), exp64(f64::NEG_INFINITY)), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn the_logarithm_is_the_exact_one_to_the_last_places() {
        for i in 1..300_000u32 {
            for x in [f64::from(i), f64::from(i) * 1e-5, 1.0 / f64::from(i)] {
                assert!((ln64(x) - x.ln()).abs() <= 4.0 * f64::EPSILON * x.ln().abs().max(1e-3), "{x}: {} {}", ln64(x), x.ln());
            }
        }
        assert_eq!(ln64(1.0), 0.0);
    }
}
