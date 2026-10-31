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

use std::f64::consts::PI;

fn y0_of(b: u32) -> f64 {
    f64::from(-(f32::from_bits(b) + 3.0)) * PI * 0.25
}

const TRIG: &[(u32, u64, u64)] = &[
    (0x00000000, 0xbfe6a09e667f3bcd, 0xbfe6a09e667f3bcc),
    (0x004a2b6d, 0xbfe6a09e667f3bcd, 0xbfe6a09e667f3bcc),
    (0x03245f23, 0xbfe6a09e667f3bcd, 0xbfe6a09e667f3bcc),
    (0x10b9280c, 0xbfe6a09e667f3bcd, 0xbfe6a09e667f3bcc),
    (0x1d03966f, 0xbfe6a09e667f3bcd, 0xbfe6a09e667f3bcc),
    (0x2ffffffb, 0xbfe6a09e667f3bcd, 0xbfe6a09e667f3bcc),
    (0x30000000, 0xbfe6a09e667f3bcd, 0xbfe6a09e667f3bcc),
    (0x3510dbd9, 0xbfe6a09dd8532136, 0xbfe6a09ef4ab52e6),
    (0x3c09999a, 0xbfe67a48a61445d3, 0xbfe6c6b3a1950592),
    (0x3f7fbe77, 0xbf49bbeb4b46e159, 0xbfefffff5a7084c1),
    (0x47e00000, 0xbfe6a09e667ff2d1, 0xbfe6a09e667e84c8),
    (0x50367dad, 0x3ea66117363f3910, 0x3feffffffffff82d),
    (0x58d67cad, 0x3faa9c828062bfcf, 0x3feff4ed6cd27805),
    (0x60155f27, 0xbfef40ec2b6b5723, 0x3fcb7c0645af9259),
    (0x6dd62876, 0xbfc27cfd8be2cc4b, 0x3fefaa18864dea02),
    (0x7f7fffc9, 0x3feba886dd6b2c21, 0x3fe01812c3dd0f3d),
];

// The Lanczos4 weights (`cvresize`, `warp`) take their sine and cosine from `libm`, which gives
// the bits glibc recorded on every system, where the `std` of Windows or macOS may not.
#[test]
fn sin_cos_match_the_recorded_appimage_grid_points_bit_for_bit() {
    let mut n = 0u64;
    for (b, w_sin, w_cos) in TRIG {
        let y0 = y0_of(*b);
        assert_eq!(libm::sin(y0).to_bits(), *w_sin, "sin b={b:#x}");
        assert_eq!(libm::cos(y0).to_bits(), *w_cos, "cos b={b:#x}");
        n += 1;
    }
    assert_eq!(n, 16);
}

#[test]
fn sin_cos_satisfy_the_fundamental_identity_on_the_dense_grid() {
    let mut n = 0u64;
    let mut b = 0u32;
    // sweep the same staggered grid shape as the dump, thinned for debug mode.
    while b < 0x3f80_0000u32 {
        let stride = if b < 0x3000_0000u32 { 7919u32 * 13 } else { 101u32 * 101 };
        let y0 = y0_of(b);
        let (s, c) = y0.sin_cos();
        let mag = s * s + c * c;
        assert!((1.0 - mag).abs() <= f64::EPSILON * 4.0, "b={b:#x} sin^2+cos^2 = {mag}");
        n += 1;
        b = b.wrapping_add(stride);
    }
    println!("{n} grid records, identity holds");
    assert!(n > 10_000);
}
