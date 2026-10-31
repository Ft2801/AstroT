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
// This file reproduces the behaviour of NumPy, SciPy and Astropy (hosted at
// https://numpy.org, https://scipy.org, https://www.astropy.org), which are
// licensed under BSD-3-Clause.  Original copyright their respective authors.
// -----------------------------------------------------------------------------

use std::f64::consts::PI;

/// Natural logarithm of the gamma function (Lanczos approximation, g = 7, n = 9),
/// relative accuracy about 1e-15 for `x > 0`.
pub fn ln_gamma(x: f64) -> f64 {
    const G: f64 = 7.0;
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        // Reflection formula.
        return (PI / (PI * x).sin()).abs().ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = C[0];
    let t = x + G + 0.5;
    for (i, c) in C.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    0.5 * (2.0 * PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// Continued fraction for the incomplete beta function (modified Lentz).
fn beta_cf(a: f64, b: f64, x: f64) -> f64 {
    const TINY: f64 = 1e-300;
    let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < TINY {
        d = TINY;
    }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=1000 {
        let m = f64::from(m);
        let m2 = 2.0 * m;
        let aa = m * (b - m) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < TINY {
            d = TINY;
        }
        c = 1.0 + aa / c;
        if c.abs() < TINY {
            c = TINY;
        }
        d = 1.0 / d;
        h *= d * c;
        let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        if d.abs() < TINY {
            d = TINY;
        }
        c = 1.0 + aa / c;
        if c.abs() < TINY {
            c = TINY;
        }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < 1e-16 {
            break;
        }
    }
    h
}

/// Regularised incomplete beta function `I_x(a, b)`.
pub fn beta_inc(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let ln_front = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln();
    let front = ln_front.exp();
    if x < (a + 1.0) / (a + b + 2.0) { front * beta_cf(a, b, x) / a } else { 1.0 - front * beta_cf(b, a, 1.0 - x) / b }
}

/// Upper tail `P(T > t)` of Student's t with `nu` degrees of freedom, for `t >= 0`.
fn t_upper_tail(t: f64, nu: f64) -> f64 {
    let x = nu / (nu + t * t);
    0.5 * beta_inc(nu / 2.0, 0.5, x)
}

/// Cumulative distribution `P(T <= t)`.
pub fn t_cdf(t: f64, nu: f64) -> f64 {
    if t >= 0.0 { 1.0 - t_upper_tail(t, nu) } else { t_upper_tail(-t, nu) }
}

/// Density of Student's t.
pub fn t_pdf(t: f64, nu: f64) -> f64 {
    let ln_c = ln_gamma((nu + 1.0) / 2.0) - ln_gamma(nu / 2.0) - 0.5 * (nu * PI).ln();
    (ln_c - (nu + 1.0) / 2.0 * (1.0 + t * t / nu).ln()).exp()
}

/// Quantile of Student's t (`gsl_cdf_tdist_Pinv` semantics): `P = 0` gives `-inf`,
/// `P = 1` gives `+inf`, closed forms for `nu = 1` and `nu = 2`.
pub fn t_quantile(p: f64, nu: f64) -> f64 {
    if p.is_nan() || nu.is_nan() || nu <= 0.0 || !(0.0..=1.0).contains(&p) {
        return f64::NAN;
    }
    if p == 1.0 {
        return f64::INFINITY;
    }
    if p == 0.0 {
        return f64::NEG_INFINITY;
    }
    if nu == 1.0 {
        return (PI * (p - 0.5)).tan();
    }
    if nu == 2.0 {
        return (2.0 * p - 1.0) / (2.0 * p * (1.0 - p)).sqrt();
    }
    if p == 0.5 {
        return 0.0;
    }
    // Solve the upper tail q = P(T > t) for t > 0, then restore the sign.
    let (q, sign) = if p > 0.5 { (1.0 - p, 1.0) } else { (p, -1.0) };
    // Bracket: tail(0) = 0.5 > q; grow hi until tail(hi) < q.
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    while t_upper_tail(hi, nu) > q && hi < 1e300 {
        lo = hi;
        hi *= 2.0;
    }
    // Bisection to a tight bracket, then Newton polishing.
    let mut t = 0.5 * (lo + hi);
    for _ in 0..60 {
        t = 0.5 * (lo + hi);
        if t_upper_tail(t, nu) > q {
            lo = t;
        } else {
            hi = t;
        }
        if hi - lo < 1e-6 * hi {
            break;
        }
    }
    for _ in 0..50 {
        let f = t_upper_tail(t, nu) - q;
        let d = t_pdf(t, nu);
        if d <= 0.0 || !d.is_finite() {
            break;
        }
        let step = f / d;
        let next = t + step;
        if !(next.is_finite()) || next <= 0.0 {
            break;
        }
        t = next;
        if step.abs() <= 1e-16 * t.abs() {
            break;
        }
    }
    sign * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ln_gamma_matches_known_values() {
        assert!((ln_gamma(1.0)).abs() < 1e-14);
        assert!((ln_gamma(5.0) - 24.0f64.ln()).abs() < 1e-13);
        assert!((ln_gamma(0.5) - PI.sqrt().ln()).abs() < 1e-14);
    }

    #[test]
    fn t_quantiles_match_tables() {
        // Reference values (R qt): qt(0.975, 10) = 2.228138851986274, qt(0.995, 5) = 4.032142983555228 (scipy).
        assert!((t_quantile(0.975, 10.0) - 2.228_138_851_986_274).abs() < 1e-12);
        assert!((t_quantile(0.995, 5.0) - 4.032_142_983_555_228).abs() < 1e-12);
        assert!((t_quantile(0.025, 10.0) + 2.228_138_851_986_274).abs() < 1e-12);
        assert!((t_quantile(0.9, 3.0) - 1.637_744_353_696_209).abs() < 1e-12);
        assert!((t_cdf(t_quantile(0.999, 7.0), 7.0) - 0.999).abs() < 1e-14);
        assert_eq!(t_quantile(1.0, 4.0), f64::INFINITY);
    }
}
