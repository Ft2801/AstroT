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

//! The single precision maths of the C runtime the engine is built with on this platform: the
//! Windows build calls the Universal C Runtime, the Linux one glibc. Rust's own `f32` functions
//! call the same runtime (`powf`, `expf`, `logf`, `log1pf`), except `asinh`, which Rust computes
//! itself: here it is the runtime's formula (UCRT on Windows, the glibc port elsewhere).

/// `powf` of the C runtime. The base goes through `black_box` so that the compiler never turns
/// `powf(2, y)` into `exp2f(y)` (LLVM does it with a constant base, the C compilers of the
/// references do not), which differs in the last place for some exponents.
#[inline]
pub fn powf(x: f32, y: f32) -> f32 {
    std::hint::black_box(x).powf(y)
}

/// `pow` of the C runtime in double precision, with the base kept opaque as in [`powf`]
/// (`pow(2, y)` stays a `pow` call instead of becoming `exp2(y)`).
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    std::hint::black_box(x).powf(y)
}

/// `expf` of the C runtime.
#[inline]
pub fn expf(x: f32) -> f32 {
    x.exp()
}

/// `logf` of the C runtime.
#[inline]
pub fn logf(x: f32) -> f32 {
    x.ln()
}

/// `cbrtf` of the C runtime.
#[inline]
pub fn cbrtf(x: f32) -> f32 {
    x.cbrt()
}

/// `atan2f` of the C runtime.
#[inline]
pub fn atan2f(y: f32, x: f32) -> f32 {
    y.atan2(x)
}

/// `log1pf` of the C runtime.
#[inline]
pub fn log1pf(x: f32) -> f32 {
    x.ln_1p()
}

/// `asinhf` of the Universal C Runtime: `log1pf(|x| + x^2 / (1 + sqrt(1 + x^2)))` in single
/// precision, `logf(|x|) + ln 2` above 2^26, the sign put back (measured against ucrtbase.dll).
#[cfg(windows)]
#[inline]
pub fn asinhf(x: f32) -> f32 {
    let a = x.abs();
    let v = if a > 67_108_864.0 {
        a.ln() + std::f32::consts::LN_2
    } else {
        let a2 = a * a;
        (a + a2 / (1.0 + (1.0 + a2).sqrt())).ln_1p()
    };
    if x.is_sign_negative() { -v } else { v }
}

/// `asinhf` of glibc.
#[cfg(not(windows))]
#[inline]
pub fn asinhf(x: f32) -> f32 {
    crate::glibc::asinhf(x)
}
