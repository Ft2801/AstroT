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
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

//! glibc 2.36 double-precision `asinh`, `acosh` and `atanh` (fdlibm code in
//! `sysdeps/ieee754/dbl-64/s_asinh.c`, `e_acosh.c`, `e_atanh.c`).
//!
//! Rust's `f64::asinh`, `acosh` and `atanh` use their own formulas; these transcriptions call
//! the C library `log`, `log1p` and `sqrt` exactly where glibc does. Provenance:
//! Sun Microsystems fdlibm (freely distributable notice) and the GNU C Library
//! (LGPL-2.1-or-later), both compatible with GPL-3.0-or-later.

/// `ln2 = 6.93147180559945286227e-01` (0x3FE62E42 FEFA39EF).
const LN2: f64 = std::f64::consts::LN_2;
const HUGE: f64 = 1.0e300;

fn high_word(x: f64) -> i32 {
    (x.to_bits() >> 32) as u32 as i32
}

/// `__asinh`.
pub fn asinh(x: f64) -> f64 {
    let hx = high_word(x);
    let ix = hx & 0x7fff_ffff;
    if ix < 0x3e30_0000 && HUGE + x > 1.0 {
        // |x| < 2^-28
        return x;
    }
    let w = if ix > 0x41b0_0000 {
        // |x| > 2^28
        if ix >= 0x7ff0_0000 {
            return x + x;
        }
        x.abs().ln() + LN2
    } else {
        let xa = x.abs();
        if ix > 0x4000_0000 {
            (2.0 * xa + 1.0 / ((xa * xa + 1.0).sqrt() + xa)).ln()
        } else {
            let t = xa * xa;
            (xa + t / (1.0 + (1.0 + t).sqrt())).ln_1p()
        }
    };
    w.copysign(x)
}

/// `__ieee754_acosh`. The `(x - x) / (x - x)` of the C code is kept: it yields the default
/// NaN of the FPU (sign bit set), which a NaN constant would not reproduce.
#[allow(clippy::eq_op)]
pub fn acosh(x: f64) -> f64 {
    let hx = x.to_bits() as i64;
    if hx > 0x4000_0000_0000_0000 {
        if hx >= 0x41b0_0000_0000_0000 {
            if hx >= 0x7ff0_0000_0000_0000 {
                return x + x;
            }
            return x.ln() + LN2;
        }
        let t = x * x;
        (2.0 * x - 1.0 / (x + (t - 1.0).sqrt())).ln()
    } else if hx > 0x3ff0_0000_0000_0000 {
        let t = x - 1.0;
        (t + (2.0 * t + t * t).sqrt()).ln_1p()
    } else if hx == 0x3ff0_0000_0000_0000 {
        0.0
    } else {
        (x - x) / (x - x)
    }
}

/// `__ieee754_atanh`.
#[allow(clippy::eq_op)]
pub fn atanh(x: f64) -> f64 {
    let xa = x.abs();
    let t = if xa < 0.5 {
        if xa < f64::from_bits(0x3e30_0000_0000_0000) {
            return x;
        }
        let t = xa + xa;
        0.5 * (t + t * xa / (1.0 - xa)).ln_1p()
    } else if xa < 1.0 {
        0.5 * ((xa + xa) / (1.0 - xa)).ln_1p()
    } else {
        if xa > 1.0 {
            return (x - x) / (x - x);
        }
        return x / 0.0;
    };
    t.copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_values() {
        assert_eq!(asinh(0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(asinh(-0.0).to_bits(), (-0.0f64).to_bits());
        assert!(asinh(f64::NAN).is_nan());
        assert_eq!(asinh(f64::INFINITY), f64::INFINITY);
        assert_eq!(acosh(1.0), 0.0);
        assert!(acosh(0.5).is_nan());
        assert_eq!(atanh(1.0), f64::INFINITY);
        assert_eq!(atanh(-1.0), f64::NEG_INFINITY);
        assert!(atanh(1.5).is_nan());
    }

    #[test]
    fn close_to_the_mathematical_values() {
        for &x in &[1e-9, 0.1, 0.7, 1.5, 3.0, 100.0, 1e10] {
            let a = asinh(x);
            assert!((a.sinh() - x).abs() <= 1e-12 * x.max(1.0), "{x}");
            let c = acosh(1.0 + x);
            assert!((c.cosh() - (1.0 + x)).abs() <= 1e-9 * (1.0 + x), "{x}");
        }
        for &x in &[1e-9, 0.1, 0.49, 0.5, 0.9, 0.999] {
            assert!((atanh(x).tanh() - x).abs() < 1e-12, "{x}");
        }
    }
}
