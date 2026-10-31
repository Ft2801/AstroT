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
// This file is derived from or incorporates code from the GNU Scientific
// Library (hosted at https://www.gnu.org/software/gsl/), which is licensed
// under GPL-3.0-or-later.
// Original copyright (C) 1996-2020 Gerard Jungman, Brian Gough and contributors.
// -----------------------------------------------------------------------------

//! Akima spline interpolation with exact piecewise-cubic integration
//! (`interpolation/akima.c` and `interpolation/integ_eval.h` of GSL 2.7.1).
//!
//! the engine builds every spectrophotometric curve with `gsl_interp_akima`: it resamples the
//! database sensor and filter responses onto the 343 Gaia XP wavelengths, integrates the response
//! against the CIE observer and integrates the white reference against the response. The
//! coefficients, the binary search for the interval and the integral evaluation follow GSL
//! operation for operation, including the non periodic end slopes
//! `m[-2] = 3 m[0] - 2 m[1]`, `m[-1] = 2 m[0] - m[1]`, `m[n-1] = 2 m[n-2] - m[n-3]`,
//! `m[n] = 3 m[n-2] - 2 m[n-3]`, and the flat branch `NE == 0`.

use crate::GslError;

/// `gsl_interp_type.min_size` of `gsl_interp_akima`.
pub const AKIMA_MIN_SIZE: usize = 5;

/// An Akima interpolant over strictly increasing abscissae.
#[derive(Clone, Debug)]
pub struct AkimaSpline {
    x: Vec<f64>,
    y: Vec<f64>,
    b: Vec<f64>,
    c: Vec<f64>,
    d: Vec<f64>,
}

/// `gsl_interp_bsearch`: the largest `index` in `[lo, hi - 1]` with `x_array[index] <= x`;
/// `x` below the first abscissa gives `lo`, `x` at or above the last gives `hi - 1`.
fn bsearch(x_array: &[f64], x: f64, index_lo: usize, index_hi: usize) -> usize {
    let mut ilo = index_lo;
    let mut ihi = index_hi;
    while ihi > ilo + 1 {
        let i = (ihi + ilo) / 2;
        if x_array[i] > x {
            ihi = i;
        } else {
            ilo = i;
        }
    }
    ilo
}

/// `integ_eval`: the integral of `ai + bi r + ci r^2 + di r^3` from `a` to `b` on one interval.
fn integ_eval(ai: f64, bi: f64, ci: f64, di: f64, xi: f64, a: f64, b: f64) -> f64 {
    let r1 = a - xi;
    let r2 = b - xi;
    let r12 = r1 + r2;
    let bterm = 0.5 * bi * r12;
    let cterm = (1.0 / 3.0) * ci * (r1 * r1 + r2 * r2 + r1 * r2);
    let dterm = 0.25 * di * r12 * (r1 * r1 + r2 * r2);
    (b - a) * (ai + bterm + cterm + dterm)
}

impl AkimaSpline {
    /// `gsl_interp_alloc` + `gsl_interp_init` with `gsl_interp_akima`.
    pub fn new(x: &[f64], y: &[f64]) -> Result<Self, GslError> {
        let size = x.len();
        if size != y.len() || size < AKIMA_MIN_SIZE {
            return Err(GslError::BadLength);
        }
        if x.windows(2).any(|w| w[0] >= w[1] || w[0].is_nan() || w[1].is_nan()) {
            return Err(GslError::NotIncreasing);
        }
        // `state->_m` is addressed from an offset of 2 so that `m[-2]` and `m[-1]` exist.
        let off = 2usize;
        let mut m = vec![0.0f64; size + 4];
        let mut b = vec![0.0f64; size];
        let mut c = vec![0.0f64; size];
        let mut d = vec![0.0f64; size];
        for i in 0..=size - 2 {
            m[off + i] = (y[i + 1] - y[i]) / (x[i + 1] - x[i]);
        }
        // Non periodic boundary conditions.
        m[off - 2] = 3.0 * m[off] - 2.0 * m[off + 1];
        m[off - 1] = 2.0 * m[off] - m[off + 1];
        m[off + size - 1] = 2.0 * m[off + size - 2] - m[off + size - 3];
        m[off + size] = 3.0 * m[off + size - 2] - 2.0 * m[off + size - 3];
        // `akima_calc`.
        for i in 0..size - 1 {
            let ne = (m[off + i + 1] - m[off + i]).abs() + (m[off + i - 1] - m[off + i - 2]).abs();
            if ne == 0.0 {
                b[i] = m[off + i];
                c[i] = 0.0;
                d[i] = 0.0;
            } else {
                let h_i = x[i + 1] - x[i];
                let ne_next = (m[off + i + 2] - m[off + i + 1]).abs() + (m[off + i] - m[off + i - 1]).abs();
                let alpha_i = (m[off + i - 1] - m[off + i - 2]).abs() / ne;
                let t_l_ip1 = if ne_next == 0.0 {
                    m[off + i]
                } else {
                    let alpha_ip1 = (m[off + i] - m[off + i - 1]).abs() / ne_next;
                    (1.0 - alpha_ip1) * m[off + i] + alpha_ip1 * m[off + i + 1]
                };
                b[i] = (1.0 - alpha_i) * m[off + i - 1] + alpha_i * m[off + i];
                c[i] = (3.0 * m[off + i] - 2.0 * b[i] - t_l_ip1) / h_i;
                d[i] = (b[i] + t_l_ip1 - 2.0 * m[off + i]) / (h_i * h_i);
            }
        }
        Ok(Self { x: x.to_vec(), y: y.to_vec(), b, c, d })
    }

    /// The abscissae of the samples.
    pub fn x(&self) -> &[f64] {
        &self.x
    }

    /// The ordinates of the samples.
    pub fn y(&self) -> &[f64] {
        &self.y
    }

    /// `gsl_interp_eval`: outside the range the end interval is extrapolated with its cubic,
    /// as GSL does, because the search index is clamped.
    pub fn eval(&self, x: f64) -> f64 {
        let index = bsearch(&self.x, x, 0, self.x.len() - 1);
        let delx = x - self.x[index];
        self.y[index] + delx * (self.b[index] + delx * (self.c[index] + self.d[index] * delx))
    }

    /// `gsl_interp_eval_deriv`.
    pub fn eval_deriv(&self, x: f64) -> f64 {
        let index = bsearch(&self.x, x, 0, self.x.len() - 1);
        let delx = x - self.x[index];
        self.b[index] + delx * (2.0 * self.c[index] + 3.0 * self.d[index] * delx)
    }

    /// `gsl_interp_eval_integ`: `None` when `a > b` or `[a, b]` leaves the sample range
    /// (`GSL_EDOM`); `0.0` for `a == b`.
    pub fn integ(&self, a: f64, b: f64) -> Option<f64> {
        let size = self.x.len();
        if a > b || a < self.x[0] || b > self.x[size - 1] {
            return None;
        }
        if a == b {
            return Some(0.0);
        }
        let index_a = bsearch(&self.x, a, 0, size - 1);
        let index_b = bsearch(&self.x, b, 0, size - 1);
        let mut result = 0.0f64;
        for i in index_a..=index_b {
            let x_hi = self.x[i + 1];
            let x_lo = self.x[i];
            let y_lo = self.y[i];
            let dx = x_hi - x_lo;
            if dx != 0.0 {
                if i == index_a || i == index_b {
                    let x1 = if i == index_a { a } else { x_lo };
                    let x2 = if i == index_b { b } else { x_hi };
                    result += integ_eval(y_lo, self.b[i], self.c[i], self.d[i], x_lo, x1, x2);
                } else {
                    result += dx * (y_lo + dx * (0.5 * self.b[i] + dx * (self.c[i] / 3.0 + 0.25 * self.d[i] * dx)));
                }
            } else {
                return None;
            }
        }
        Some(result)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ramp(n: usize) -> (Vec<f64>, Vec<f64>) {
        let x: Vec<f64> = (0..n).map(|i| i as f64 * 0.5).collect();
        let y: Vec<f64> = (0..n).map(|i| (i as f64 * 0.5).sin() + 0.2 * i as f64).collect();
        (x, y)
    }

    #[test]
    fn rejects_short_and_unsorted_input() {
        assert_eq!(AkimaSpline::new(&[0.0, 1.0, 2.0, 3.0], &[0.0, 1.0, 2.0, 3.0]).unwrap_err(), GslError::BadLength);
        let x = [0.0, 1.0, 1.0, 3.0, 4.0];
        let y = [0.0, 1.0, 2.0, 3.0, 4.0];
        assert_eq!(AkimaSpline::new(&x, &y).unwrap_err(), GslError::NotIncreasing);
    }

    #[test]
    fn reproduces_a_quadratic_exactly() {
        // Akima slopes and end slopes are exact for a quadratic, so the cubic pieces are too.
        let n = 9;
        let x: Vec<f64> = (0..n).map(|i| i as f64).collect();
        let y: Vec<f64> = x.iter().map(|v| 2.0 * v * v - 3.0 * v + 1.0).collect();
        let spline = AkimaSpline::new(&x, &y).unwrap();
        for i in 0..40 {
            let at = i as f64 * 0.25;
            let want = 2.0 * at * at - 3.0 * at + 1.0;
            assert!((spline.eval(at) - want).abs() < 1e-11, "eval at {at}");
            assert!((spline.eval_deriv(at) - (4.0 * at - 3.0)).abs() < 1e-10, "deriv at {at}");
        }
        // Integral of the exact quadratic over [0.5, 6.25].
        let want = 2.0 / 3.0 * (6.25f64.powi(3) - 0.5f64.powi(3)) - 1.5 * (6.25f64.powi(2) - 0.5f64.powi(2)) + 5.75;
        let got = spline.integ(0.5, 6.25).unwrap();
        assert!((got - want).abs() < 1e-9, "{got} vs {want}");
    }

    #[test]
    fn integrates_a_linear_ramp_and_splits_intervals() {
        let x = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0];
        let y = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0];
        let spline = AkimaSpline::new(&x, &y).unwrap();
        for i in 0..10 {
            assert!((spline.eval(i as f64 * 0.5) - 2.0 * i as f64 * 0.5).abs() < 1e-12);
        }
        let whole = spline.integ(0.0, 5.0).unwrap();
        assert!((whole - 25.0).abs() < 1e-12);
        for cut in 1..10 {
            let at = cut as f64 * 0.5;
            let split = spline.integ(0.0, at).unwrap() + spline.integ(at, 5.0).unwrap();
            assert!((split - whole).abs() < 1e-11, "cut at {at}: {split} vs {whole}");
        }
    }

    #[test]
    fn integration_domain_follows_gsl() {
        let (x, y) = ramp(12);
        let spline = AkimaSpline::new(&x, &y).unwrap();
        assert!(spline.integ(1.0, 0.5).is_none());
        assert!(spline.integ(-1.0, 1.0).is_none());
        assert!(spline.integ(0.0, 100.0).is_none());
        assert_eq!(spline.integ(1.0, 1.0), Some(0.0));
    }

    struct Curve {
        name: String,
        x: Vec<f64>,
        y: Vec<f64>,
        q: Vec<f64>,
        v: Vec<f64>,
        integrals: Vec<(f64, f64, f64)>,
    }

    /// The evidence file holds the values of GSL 2.7.1 itself over eight curves of the spectral
    /// database: the curve resampled onto the 343 Gaia XP wavelengths and three integrals of the
    /// resampled spectrum. The harness that records it is not part of the repository, so this
    /// differential only runs where the harness provides the file.
    #[ignore = "the curve-database evidence is produced by the harness, not committed"]
    #[test]
    fn matches_gsl_on_database_curves() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/spcc_curve_reference.txt");
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut curves: Vec<Curve> = Vec::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("CURVE") => {
                    let name = parts.next().unwrap_or_default().to_string();
                    curves.push(Curve { name, x: Vec::new(), y: Vec::new(), q: Vec::new(), v: Vec::new(), integrals: Vec::new() });
                }
                Some("X") => curves.last_mut().unwrap().x = parts.map(|v| v.parse().unwrap()).collect(),
                Some("Y") => curves.last_mut().unwrap().y = parts.map(|v| v.parse().unwrap()).collect(),
                Some("Q") => curves.last_mut().unwrap().q = parts.map(|v| v.parse().unwrap()).collect(),
                Some("V") => curves.last_mut().unwrap().v = parts.map(|v| v.parse().unwrap()).collect(),
                Some("INTEG") => {
                    let a = parts.next().unwrap().parse().unwrap();
                    let b = parts.next().unwrap().parse().unwrap();
                    let integral = parts.next().unwrap().parse().unwrap();
                    curves.last_mut().unwrap().integrals.push((a, b, integral));
                }
                _ => {}
            }
        }
        assert_eq!(curves.len(), 8, "the evidence file must hold the eight database curves");
        for curve in &curves {
            assert_eq!(curve.x.len(), curve.y.len(), "{}", curve.name);
            assert_eq!(curve.q.len(), 343, "{}", curve.name);
            assert_eq!(curve.v.len(), 343, "{}", curve.name);
            let spline = AkimaSpline::new(&curve.x, &curve.y).unwrap();
            for (at, want) in curve.q.iter().zip(&curve.v) {
                let got = if *at < curve.x[0] || *at > curve.x[curve.x.len() - 1] { 0.0 } else { spline.eval(*at).max(0.0) };
                assert!((got - want).abs() <= 1e-12 * want.abs().max(1.0), "{} at {at}: {got} vs {want}", curve.name);
            }
            let resampled = AkimaSpline::new(&curve.q, &curve.v).unwrap();
            for (a, b, want) in &curve.integrals {
                let got = resampled.integ(*a, *b).unwrap();
                assert!((got - want).abs() <= 1e-12 * want.abs().max(1.0), "{} integral {a}..{b}: {got} vs {want}", curve.name);
            }
        }
    }

    /// The reference file: the knots and the values the engine of the
    /// spline gives on them.
    const REFERENCE: &str = include_str!("../tests/data/akima_spcc_reference.txt");

    fn numbers(line: &str) -> Vec<f64> {
        line.split_whitespace().skip(1).map(|w| w.parse::<f64>().expect("a number")).collect()
    }

    #[test]
    fn matches_the_gsl_reference_samples() {
        let mut x = Vec::new();
        let mut y = Vec::new();
        let mut evals = Vec::new();
        let mut integrals = Vec::new();
        for line in REFERENCE.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let values = numbers(line);
            match line.split_whitespace().next() {
                Some("knots_x") => x = values,
                Some("knots_y") => y = values,
                Some("eval") => evals.push((values[0], values[1])),
                Some("integ") => integrals.push((values[0], values[1], values[2])),
                other => panic!("unknown row {other:?}"),
            }
        }
        assert_eq!(x.len(), y.len());
        assert!(!evals.is_empty() && !integrals.is_empty(), "the reference file is complete");
        let spline = AkimaSpline::new(&x, &y).unwrap();
        for (at, want) in evals {
            let got = spline.eval(at);
            assert!((got - want).abs() <= 1e-15 * want.abs().max(1.0), "eval at {at}: {got} vs {want}");
        }
        for (a, b, want) in integrals {
            let got = spline.integ(a, b).unwrap();
            assert!((got - want).abs() < 1e-12, "integral {a}..{b}: {got} vs {want}");
        }
    }
}
