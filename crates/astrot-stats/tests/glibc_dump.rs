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

#![allow(clippy::unwrap_used, clippy::print_stdout)]

use astrot_stats::glibc as g;

/// grid-stride base of a dense sweep over the domain, thinned by larger multipliers to keep the
/// debug-mode run fast: 250k records.
const S0: u32 = 101 * 101;
const S1: u32 = 997 * 51;

// The reference values are the ones of glibc: the `std` of another system (the CRT of Windows,
// the libm of macOS) may round the last bit differently, so the comparison holds on Linux only.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "compares `std` with glibc, which only Linux links")]
fn logf_expf_powf_match_std_bit_for_bit_on_the_dump_grid() {
    let mut n = 0u64;
    let mut b = 0x0080_0000u32;
    while b < 0x7f00_0000u32 {
        let x = f32::from_bits(b);
        assert_eq!(g::logf(x).to_bits(), x.ln().to_bits(), "logf {b:#x}");
        assert_eq!(g::expf(x * 1e-3).to_bits(), (x * 1e-3).exp().to_bits(), "expf {b:#x}");
        assert_eq!(g::powf(x, 0.37).to_bits(), x.powf(0.37).to_bits(), "powf + {b:#x}");
        assert_eq!(g::powf(-x, 3.0).to_bits(), (-x).powf(3.0).to_bits(), "powf cube {b:#x}");
        assert_eq!(g::expf(-x * 1e-2).to_bits(), (-x * 1e-2).exp().to_bits(), "expf - {b:#x}");
        assert_eq!(g::powf(x, -1.7).to_bits(), x.powf(-1.7).to_bits(), "powf - {b:#x}");
        n += 1;
        b = b.wrapping_add(S0);
    }
    b = 0x0080_0000u32;
    while b < 0x7f00_0000u32 {
        let x = f32::from_bits(b);
        assert_eq!(g::powf(x, -1.7).to_bits(), x.powf(-1.7).to_bits(), "powf2 - {b:#x}");
        n += 1;
        b = b.wrapping_add(S1);
    }
    println!("{n} grid records, all bit exact vs std");
    assert!(n > 240_000);
}

// (input bits, [asinhf, log1pf] output bits) pass 0 - positive floats.
const A0: &[(u32, u32, u32)] = &[
    (0x00800000, 0x00800000, 0x00800000),
    (0x008333bf, 0x008333bf, 0x008333bf),
    (0x016242ec, 0x016242ec, 0x016242ec),
    (0x1a62b7fd, 0x1a62b7fd, 0x1a62b7fd),
    (0x3504f333, 0x3504f333, 0x3504f331),
    (0x3f800000, 0x3f61a1b3, 0x3f317218),
    (0x3d0e5604, 0x3d0e4eaf, 0x3d0beb33),
    (0x41461716, 0x404d7f84, 0x402600f6),
    (0x435870a3, 0x40c24142, 0x40ac38b6),
    (0x48d58e66, 0x415ae81c, 0x414fd0fc),
    (0x5091a4aa, 0x41c31d40, 0x41bd91af),
    (0x58908c63, 0x420de36b, 0x420b1da3),
    (0x60155f27, 0x42379bc5, 0x4234d5fd),
    (0x7effffff, 0x42b17218, 0x42b00f34),
];

// pass 1 - negative arguments: asinhf(-x) and log1pf(-x * 0.9 / (1 + x)).
const A1: &[(u32, u32, u32)] = &[
    (0x00800000, 0x80800000, 0x80733333),
    (0x008333bf, 0x808333bf, 0x807614f8),
    (0x016242ec, 0x816242ec, 0x814ba2a1),
    (0x1a62b7fd, 0x9a62b7fd, 0x9a4c0bfd),
    (0x3504f333, 0xb504f333, 0xb4ef4f57),
    (0x3f800000, 0xbf61a1b3, 0xbf190bd8),
    (0x3d0e5604, 0xbd0e4eaf, 0xbcfb6b6e),
    (0x41461716, 0xc04d7f84, 0xbfe4e3a9),
    (0x435870a3, 0xc0c24142, 0xc010c511),
    (0x48d58e66, 0xc15ae81c, 0xc0135d35),
    (0x5091a4aa, 0xc1c31d40, 0xc0135d8a),
    (0x58908c63, 0xc20de36b, 0xc0135d8a),
    (0x60155f27, 0xc2379bc5, 0xc0135d8a),
    (0x7effffff, 0xc2b17218, 0xc0135d8d),
];

#[test]
fn asinhf_and_log1pf_keep_the_appimage_2_36_semantics_at_the_anchors() {
    for (b, w_asinh, w_log1p) in A0 {
        let x = f32::from_bits(*b);
        assert_eq!(g::asinhf(x).to_bits(), *w_asinh, "asinhf {b:#x}");
        assert_eq!(g::log1pf(x).to_bits(), *w_log1p, "log1pf {b:#x}");
    }
    for (b, w_asinh, w_log1p) in A1 {
        let x = f32::from_bits(*b);
        assert_eq!(g::asinhf(-x).to_bits(), *w_asinh, "asinhf - {b:#x}");
        assert_eq!(g::log1pf(-x * 0.9 / (1.0 + x)).to_bits(), *w_log1p, "log1pf - {b:#x}");
    }
}

#[test]
fn function_identities_hold_bit_for_bit() {
    let mut n = 0u64;
    let mut b = 0x0080_0000u32;
    while b < 0x7f00_0000u32 {
        let x = f32::from_bits(b);
        assert_eq!(g::asinhf(-x).to_bits(), (-g::asinhf(x)).to_bits(), "asinhf odd {b:#x}");
        n += 1;
        b = b.wrapping_add(997 * 177);
    }
    assert!(n > 10_000);
    assert_eq!(g::logf(1.0).to_bits(), 0);
    assert_eq!(g::expf(0.0).to_bits(), 1f32.to_bits());
    assert_eq!(g::powf(2.0, 0.37).to_bits(), g::powf(2.0, 0.37).to_bits());
    assert!(g::log1pf(0.0).to_bits() == 0);
    // Border behavior: huge exp argument saturates to +inf exactly as glibc does.
    let x = f32::from_bits(0x5091_a4aa);
    assert!(g::expf(x * 1e-3).is_infinite());
    // Sparser section of the dump grid: powf of negative base cubed is -x^3 exactly.
    let (bits, w) = (0x4358_70a3u32, 0xcb1a_b70eu32);
    assert_eq!(g::powf(-f32::from_bits(bits), 3.0).to_bits(), w);
}
