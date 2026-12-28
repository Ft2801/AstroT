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
// This file reproduces the behaviour of NumPy (hosted at
// https://github.com/numpy/numpy), which is licensed under BSD-3-Clause.
// Original copyright (C) 2005-2025 NumPy Developers.
// -----------------------------------------------------------------------------

//! The single precision maths NumPy uses on Windows (AVX2 build) where it does not call the C
//! runtime: `np.exp`, `np.sin`, `np.cos` of float32 arrays, and the runtime's own `asinhf`.

use crate::fops::fma;

/// `x * 2^q` for an integer `q` (`ldexp`), the scaling of the vector exponential.
fn ldexp32(x: f32, q: i32) -> f32 {
    if (-126..=127).contains(&q) {
        x * f32::from_bits(((q + 127) as u32) << 23)
    } else {
        let half = q / 2;
        ldexp32(ldexp32(x, half), q - half)
    }
}

/// `x ** y` of a Python float or a NumPy float64 scalar: the C runtime `pow`, which the scalar
/// paths call even for `y = 2`. The exponent goes through `black_box` so that LLVM cannot turn
/// the call into `x * x`: the runtime result can differ from the product by one ulp.
#[inline]
pub fn scalar_pow(x: f64, y: f64) -> f64 {
    x.powf(std::hint::black_box(y))
}

/// `np.exp` of a single precision array on AVX2 (`simd_exp_FLOAT`): the Cody-Waite reduction by
/// ln 2, the rational approximation of degree 5 / 2 with fused multiply-adds, the scaling.
// The coefficients are NumPy's, kept digit for digit.
#[allow(clippy::excessive_precision)]
pub fn exp_f32(x: f32) -> f32 {
    if x.is_nan() {
        return x;
    }
    if x > 88.722_84 {
        return f32::INFINITY;
    }
    if x < -103.972_08 {
        return 0.0;
    }
    const LOG2E: f32 = std::f32::consts::LOG2_E;
    let quad = (x * LOG2E).round_ties_even();
    let mut r = fma(quad, -6.931_457_5e-1, x);
    r = fma(quad, -1.428_606_8e-6, r);
    r = fma(quad, 0.0, r);
    let p = [
        9.999_999_999_980_870_924_916e-01f32,
        7.257_664_613_233_124e-01,
        2.473_615_434_895_520_8e-01,
        5.114_512_081_637_298e-02,
        6.757_896_990_527_504_6e-03,
        5.082_762_527_590_693_7e-04,
    ];
    let mut num = fma(p[5], r, p[4]);
    for c in [p[3], p[2], p[1], p[0]] {
        num = fma(num, r, c);
    }
    let den = fma(fma(2.159_509_375_685_829_8e-02, r, -2.742_335_390_411_667_5e-01), r, 1.0);
    ldexp32(num / den, quad as i32)
}

/// `np.cos` (`cos = true`) or `np.sin` of a single precision value on AVX2 (`simd_sincos_f32`):
/// the Cody-Waite reduction by pi / 2 in three parts and the polynomials of the quadrant. The
/// values outside the Cody-Waite range go to the scalar library, as NumPy sends them.
pub fn sincos_f32(x: f32, cos: bool) -> f32 {
    if x.is_nan() {
        return f32::NAN;
    }
    let max = if cos { 71_476.06 } else { 117_435.99 };
    if x.abs() > max {
        return if cos { x.cos() } else { x.sin() };
    }
    let hex = |bits: u32| f32::from_bits(bits);
    let two_over_pi = hex(0x3F22_F983);
    let magic = hex(0x4B40_0000);
    let quad = (x * two_over_pi + magic) - magic;
    let mut r = fma(quad, hex(0xBFC9_0FD8), x);
    r = fma(quad, hex(0xB4A8_885A), r);
    r = fma(quad, hex(0xA7C2_34C4), r);
    let r2 = r * r;
    let mut c = fma(hex(0x37CC_730B), r2, hex(0xBAB6_036E));
    c = fma(c, r2, hex(0x3D2A_AA9E));
    c = fma(c, r2, -0.5);
    c = fma(c, r2, 1.0);
    let mut s = fma(hex(0x363E_9DDE), r2, hex(0xB950_35DD));
    s = fma(s, r2, hex(0x3C08_88CD));
    s = fma(s, r2, hex(0xBE2A_AAAB));
    s = fma(s, r2, 0.0);
    s = fma(s, r, r);
    let iq = quad.round_ties_even() as i32 + i32::from(cos);
    let v = if iq & 1 == 0 { s } else { c };
    if iq & 2 == 2 { 0.0 - v } else { v }
}

/// `np.abs` of a complex64 sample: the SIMD kernel of NumPy, `larger * sqrt(fma(q, q, 1))` with
/// `q = smaller / larger`; an infinite part gives infinity, a NaN part NaN, zero gives zero.
#[inline]
pub fn cabsf(re: f32, im: f32) -> f32 {
    let (re, im) = (re.abs(), im.abs());
    if re == f32::INFINITY || im == f32::INFINITY {
        return f32::INFINITY;
    }
    if re.is_nan() || im.is_nan() {
        return f32::NAN;
    }
    let (larger, smaller) = (re.max(im), re.min(im));
    let q = if larger == 0.0 { 0.0 } else { smaller / larger };
    fma(q, q, 1.0).sqrt() * larger
}

/// The `asinhf` of the Microsoft C runtime NumPy calls on Windows:
/// `log1pf(x + x^2 / (1 + sqrt(1 + x^2)))` in single precision, `logf(x) + ln 2` above 2^26,
/// the sign put back (both measured against `ucrtbase.dll`).
pub fn asinhf_ucrt(x: f32) -> f32 {
    let a = x.abs();
    let v = if a > 67_108_864.0 {
        a.ln() + std::f32::consts::LN_2
    } else {
        let a2 = a * a;
        (a + a2 / (1.0 + (1.0 + a2).sqrt())).ln_1p()
    };
    if x.is_sign_negative() { -v } else { v }
}
