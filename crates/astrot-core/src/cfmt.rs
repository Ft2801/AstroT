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

pub fn fmt_g(v: f64) -> String {
    g_with_exponent(v, 6, PRINTF_EXPONENT)
}

/// The digits of the exponent of `printf`: at least three in the runtime of the reference on Windows.
const PRINTF_EXPONENT: usize = if cfg!(windows) { 3 } else { 2 };

/// `%.{p}g` with two digits in the exponent, as the FITS cards write it.
pub fn fmt_g_prec(v: f64, p: usize) -> String {
    g_with_exponent(v, p, 2)
}

fn g_with_exponent(v: f64, p: usize, digits: usize) -> String {
    let p = p.max(1);
    if v.is_nan() {
        return if v.is_sign_negative() { "-nan".into() } else { "nan".into() };
    }
    if v.is_infinite() {
        return if v < 0.0 { "-inf".into() } else { "inf".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let e_repr = format!("{:.*e}", p - 1, v);
    let (mant, exp) = match e_repr.split_once('e') {
        Some(x) => x,
        None => return e_repr,
    };
    let x: i32 = exp.parse().unwrap_or(0);
    if x < -4 || x >= p as i32 {
        let m = strip_zeros(mant);
        let sign = if x < 0 { '-' } else { '+' };
        format!("{m}e{sign}{:0digits$}", x.unsigned_abs())
    } else {
        let decimals = (p as i32 - 1 - x).max(0) as usize;
        strip_zeros(&format!("{v:.decimals$}"))
    }
}

/// Format like C `%.{p}e` in the log and the sequence files.
pub fn fmt_e(v: f64, p: usize) -> String {
    e_with_exponent(v, p, PRINTF_EXPONENT)
}

/// `%.{p}e` with two digits in the exponent, as the FITS cards write it.
pub fn fmt_e_card(v: f64, p: usize) -> String {
    e_with_exponent(v, p, 2)
}

fn e_with_exponent(v: f64, p: usize, digits: usize) -> String {
    if !v.is_finite() {
        return fmt_g(v);
    }
    let r = format!("{v:.p$e}");
    match r.split_once('e') {
        Some((m, e)) => {
            let x: i32 = e.parse().unwrap_or(0);
            format!("{m}e{}{:0digits$}", if x < 0 { '-' } else { '+' }, x.unsigned_abs())
        }
        None => r,
    }
}

fn strip_zeros(s: &str) -> String {
    if !s.contains('.') {
        return s.to_string();
    }
    let t = s.trim_end_matches('0');
    t.strip_suffix('.').unwrap_or(t).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_glibc_g() {
        let cases: &[(f64, &str)] = &[
            (0.195119, "0.195119"),
            (0.0469824, "0.0469824"),
            (-999999.0, "-999999"),
            (1.0, "1"),
            (768.0, "768"),
            (0.95, "0.95"),
            (1234567.0, if cfg!(windows) { "1.23457e+006" } else { "1.23457e+06" }),
            (0.0000123456, if cfg!(windows) { "1.23456e-005" } else { "1.23456e-05" }),
            (0.0001, "0.0001"),
            (100000.0, "100000"),
            (999999.5, if cfg!(windows) { "1e+006" } else { "1e+06" }),
            (-0.5, "-0.5"),
            (2.0f64.sqrt(), "1.41421"),
            (0.0, "0"),
        ];
        for (v, want) in cases {
            assert_eq!(fmt_g(*v), *want, "{v}");
        }
        assert_eq!(fmt_g(f64::INFINITY), "inf");
        assert_eq!(fmt_e_card(0.01807, 3), "1.807e-02");
        assert_eq!(fmt_e_card(12345.0, 2), "1.23e+04");
        assert_eq!(fmt_g(f64::NAN), "nan");
    }
}
