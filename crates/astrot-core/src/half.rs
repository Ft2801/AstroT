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
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

pub fn f32_to_f16_bits(v: f32) -> u16 {
    let x = v.to_bits();
    let sign = (x >> 16) & 0x8000;
    let exp = ((x >> 23) & 0xff) as i32;
    let mant = x & 0x007f_ffff;
    if exp == 0xff {
        // Infinity or NaN.
        return (sign | if mant != 0 { 0x7e00 } else { 0x7c00 }) as u16;
    }
    let e = exp - 127 + 15; // rebased exponent in the half domain
    if e >= 0x1f {
        // Magnitude above the half range: 65520 -> inf.
        u16::try_from(sign | 0x7c00).unwrap_or(0x7c00)
    } else if e <= 0 {
        // Subnormal half or zero. e < -10 flushes even the smallest subnormal.
        if e < -10 {
            return u16::try_from(sign).unwrap_or(0);
        }
        let m = mant | 0x0080_0000; // restore the hidden bit
        let shift = u32::try_from(14 - e).unwrap_or(24); // 14..=24
        let half = m >> shift;
        let rem = m & ((1u32 << shift) - 1);
        let halfway = 1u32 << (shift - 1);
        let up = rem > halfway || (rem == halfway && (half & 1) == 1);
        u16::try_from(sign | (half + u32::from(up))).unwrap_or(0x8000)
    } else {
        // Normal half: drop 13 mantissa bits and round to nearest even.
        let half = sign | (u32::try_from(e).unwrap_or(0) << 10) | (mant >> 13);
        let rem = mant & 0x1fff;
        let up = rem > 0x1000 || (rem == 0x1000 && (half & 1) == 1);
        u16::try_from(half + u32::from(up)).unwrap_or(0xffff)
    }
}

/// Convert the bit pattern of a half to the exact `f32` value it encodes.
pub fn f16_bits_to_f32(b: u16) -> f32 {
    let sign = u32::from((b >> 15) & 1);
    let exp = i32::from((b >> 10) & 0x1f);
    let mant = i32::from(b & 0x03ff);
    let mag = if exp == 0 {
        // Subnormal: mant * 2^-24 (exact in f32 for every 10-bit mantissa).
        if mant == 0 { 0.0 } else { mant as f32 * 2f32.powi(-24) }
    } else if exp == 0x1f {
        if mant == 0 { f32::INFINITY } else { f32::NAN }
    } else {
        // Normal: (1024 + mant) * 2^(exp-25); both factors are exact.
        (1024 + mant) as f32 * 2f32.powi(exp - 25)
    };
    if sign == 1 { -mag } else { mag }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_patterns() {
        assert_eq!(f32_to_f16_bits(0.0), 0x0000);
        assert_eq!(f32_to_f16_bits(-0.0), 0x8000);
        assert_eq!(f32_to_f16_bits(1.0), 0x3c00);
        assert_eq!(f32_to_f16_bits(-2.0), 0xc000);
        assert_eq!(f32_to_f16_bits(65504.0), 0x7bff); // max finite
        assert_eq!(f32_to_f16_bits(65520.0), 0x7c00); // rounds past max -> inf
        assert_eq!(f32_to_f16_bits(f32::INFINITY), 0x7c00);
        assert_eq!(f32_to_f16_bits(f32::NEG_INFINITY), 0xfc00);
        assert_eq!(f32_to_f16_bits(6.103_515_6e-5), 0x0400); // min normal
        assert_eq!(f32_to_f16_bits(5.960_464_5e-8), 0x0001); // min subnormal
        assert_eq!(f32_to_f16_bits(2.9e-8), 0x0000); // below half ulp -> zero
        assert_eq!(f32_to_f16_bits(3e-8), 0x0001); // above half ulp -> min subnormal
        assert_eq!(f32_to_f16_bits(8.9e-8) & 0x8000, 0); // subnormal round up
        assert!(f16_bits_to_f32(0x7e01).is_nan());
        assert_eq!(f16_bits_to_f32(0x7c00), f32::INFINITY);
        assert_eq!(f16_bits_to_f32(0xfc00), f32::NEG_INFINITY);
        assert_eq!(f16_bits_to_f32(0x8000), 0.0);
        assert_eq!(f16_bits_to_f32(0x8000).to_bits(), 0x8000_0000); // -0.0
    }

    #[test]
    fn exhaustive_round_trip_of_every_half_bit_pattern() {
        // Every finite half must survive f16 -> f32 -> f16 bit-exactly, since
        // every half is exactly representable as an f32.
        for bits in 0u32..=0xffff {
            let b = u16::try_from(bits).unwrap_or(0);
            let v = f16_bits_to_f32(b);
            if v.is_nan() {
                assert!(f32_to_f16_bits(v) & 0x7c00 == 0x7c00);
            } else {
                assert_eq!(f32_to_f16_bits(v), b, "pattern {b:#06x}");
            }
        }
    }

    #[test]
    fn round_to_nearest_even_on_halfway_values() {
        // Half an ulp of the half mantissa (2^-11 at 1.0) ties at even.
        assert_eq!(f32_to_f16_bits(1.0 + 2f32.powi(-11)), 0x3c00); // tie -> even
        assert_eq!(f32_to_f16_bits(1.0 + 2f32.powi(-10)), 0x3c01); // +1 ulp exact
        assert_eq!(f32_to_f16_bits(1.0 + 3.0 * 2f32.powi(-11)), 0x3c02); // tie on odd -> up
        // Just over the tie (still exactly representable in f32) rounds up.
        assert_eq!(f32_to_f16_bits(1.0 + 2f32.powi(-11) + 2f32.powi(-23)), 0x3c01);
    }
}
