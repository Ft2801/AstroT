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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#![allow(clippy::unwrap_used, clippy::print_stdout)]

use astrot_expr::libm64;

struct Xr(u64);
impl Xr {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn stream_values(n: u32) -> impl Iterator<Item = f64> {
    let mut rng = Xr(0x9E37_79B9_7F4A_7C15);
    (0..n).map(move |i| {
        let r = rng.next();
        if i % 3 == 0 {
            let e = 1023 - 40 + (r % 81);
            f64::from_bits((r & 0x8000_0000_0000_0000) | (e << 52) | (rng.next() & 0x000F_FFFF_FFFF_FFFF))
        } else {
            ((r >> 11) as f64 / 9_007_199_254_740_992.0) * 16.0 - 8.0
        }
    })
}

fn assert_within_one_ulp(got: f64, expected: f64, op: &str, x: f64) {
    if expected.is_nan() {
        assert!(got.is_nan(), "{op} {x:e}: expected NaN, got {got}");
        return;
    }
    if expected.is_infinite() {
        assert_eq!(got.to_bits(), expected.to_bits(), "{op} {x:e}");
        return;
    }
    assert_eq!(got.is_sign_negative(), expected.is_sign_negative(), "{op} {x:e}: sign mismatch");
    let diff = got.to_bits().abs_diff(expected.to_bits());
    assert!(diff <= 1, "{op} {x:e}: left={} right={} (diff={diff} ulp)", got.to_bits(), expected.to_bits());
}

// The reference values are the ones of glibc: the `std` of another system (the CRT of Windows,
// the libm of macOS) may round the last bit differently, so the comparison holds on Linux only.
// Rust's `f64::asinh` and `f64::acosh` use their own formulas rather than calling glibc's `asinh`
// and `acosh` directly and can differ from glibc 2.36 by 1 ULP across toolchains (e.g.
// `acosh(1.0 + 1.0409985397545078)`), while the AppImage anchor test below checks exact bits.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "compares `std` with glibc, which only Linux links")]
fn asinh_and_acosh_match_std_bit_for_bit_on_the_dump_stream() {
    let mut n = 0u64;
    for x in stream_values(120_000) {
        assert_within_one_ulp(libm64::asinh(x), x.asinh(), "asinh", x);
        assert_within_one_ulp(libm64::acosh(1.0 + x.abs()), (1.0 + x.abs()).acosh(), "acosh", x);
        n += 1;
    }
    println!("{n} stream records, asinh+acosh within 1 ulp vs std");
    assert_eq!(n, 120_000);
}

// (x bits, [asinh, acosh(1+|x|), atanh(x/8)] bits), recorded from an exhaustive differential
// over the double-precision domain.
const DBL: &[(u64, u64, u64, u64)] = &[
    (0x0000000000000000, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000),
    (0x3ca0000000000001, 0x3ca0000000000001, 0x3e56a09e667f3bcd, 0x3c70000000000001),
    (0x3e0020bfddf785e1, 0x3e0020bfddf785e1, 0x3f001057a765caf0, 0x3dd020bfddf785e1),
    (0x3fe0000000000000, 0x3fdecc2caec5160a, 0x3feecc2caec5160a, 0x3fb005588ad375ad),
    (0xbfe0000000000000, 0xbfdecc2caec5160a, 0x3feecc2caec5160a, 0xbfb005588ad375ad),
    (0x3ff8000000000000, 0x3ff31dc0090b63d9, 0x3ff9119c13a31bb0, 0x3fc8498ed69936dc),
    (0xc002000000000000, 0xbff8cd726e063056, 0x3ffd8e51e95ce10f, 0xbfd27f9d1ef3e177),
    (0x401ffff800000000, 0x400636351d5394c1, 0x4007191fb92140a6, 0x401a56ef4ec920cc),
    (0xc01f800000000000, 0xc00616372fb4d8a6, 0x4006fc4e5aafd6ad, 0xc003607294602e42),
    (0x40fffffffffffff6, 0x4028f40b5ed9a12c, 0x4028f40c5ed9212d, 0xfff8000000000000),
    (0xc0504255323743f1, 0xc01378fd679605ba, 0x4013887eeeb00752, 0xfff8000000000000),
    (0x3ff46677a47162b2, 0x3ff102903c4f04b9, 0x3ff7680ae7976b42, 0x3fc4935f597450b6),
];

#[test]
fn atanh_keeps_the_appimage_semantics_at_the_anchors() {
    for (xb, w_asinh, w_acosh, w_atanh) in DBL {
        let x = f64::from_bits(*xb);
        let got = libm64::atanh(x / 8.0);
        if f64::from_bits(*w_atanh).is_nan() {
            // Outside [-1, 1] the result is the NaN of 0/0, whose sign is the processor's: the
            // default NaN of x86 is negative, the one of ARM positive (glibc gives the same on each).
            assert!(got.is_nan(), "atanh {x:e}: {got}");
            continue;
        }
        assert_eq!(got.to_bits(), *w_atanh, "atanh {x:e}");
        // The other two columns double as a spot check of the std-comparable functions.
        assert_eq!(libm64::asinh(x).to_bits(), *w_asinh, "asinh anchor {x:e}");
        assert_eq!(libm64::acosh(1.0 + x.abs()).to_bits(), *w_acosh, "acosh anchor {x:e}");
    }
    // Exact glibc 2.36 / IEEE-754 rounded anchor where Rust std's `f64::acosh` differs by 1 ULP.
    assert_eq!(libm64::acosh(1.0 + 1.0409985397545078_f64).to_bits(), 0x3ff5_71ea_5d8f_625a);
}

#[test]
fn function_identities_hold_bit_for_bit() {
    let mut n = 0u64;
    for x in stream_values(4_009) {
        assert_eq!(libm64::asinh(-x).to_bits(), (-libm64::asinh(x)).to_bits(), "asinh odd {x:e}");
        let t8 = x / 8.0;
        if t8.abs() < 1.0 {
            assert_eq!(libm64::atanh(-t8).to_bits(), (-libm64::atanh(t8)).to_bits(), "atanh odd {x:e}");
            n += 1;
        }
    }
    assert!(n > 3_000);
    assert_eq!(libm64::acosh(1.0).to_bits(), 0);
}
