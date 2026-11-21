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
// This file is derived from FITPACK by P. Dierckx (curfit, fpcurf, fpbspl,
// fpgivs, fprota, fpback, splev), as distributed with SciPy
// (https://github.com/scipy/scipy, BSD-3-Clause). Translated to Rust by
// Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The least squares spline with given knots of FITPACK (`curfit` with `iopt = -1`, the
//! `LSQUnivariateSpline` of SciPy) and its evaluation (`splev`, extrapolating with the end
//! polynomials). The arrays keep the one based indices of the Fortran, so every operation is the
//! one of the reference in its order.

/// A B-spline: the knots, the coefficients and the degree.
#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    pub t: Vec<f64>,
    pub c: Vec<f64>,
    pub k: usize,
}

/// `fpbspl`: the `k + 1` non-zero B-splines at `x`, `t(l) <= x < t(l + 1)` (one based).
fn fpbspl(t: &[f64], k: usize, x: f64, l: usize) -> [f64; 21] {
    let tt = |i: usize| t[i - 1];
    let mut h = [0.0f64; 21];
    let mut hh = [0.0f64; 20];
    h[1] = 1.0;
    for j in 1..=k {
        hh[1..=j].copy_from_slice(&h[1..=j]);
        h[1] = 0.0;
        for i in 1..=j {
            let li = l + i;
            let lj = li - j;
            if tt(li) == tt(lj) {
                h[i + 1] = 0.0;
                continue;
            }
            let f = hh[i] / (tt(li) - tt(lj));
            h[i] += f * (tt(li) - x);
            h[i + 1] = f * (x - tt(lj));
        }
    }
    h
}

/// `fpgivs`: the Givens rotation that annihilates `piv` against `ww`.
fn fpgivs(piv: f64, ww: &mut f64) -> (f64, f64) {
    let store = piv.abs();
    let mut dd = 0.0;
    if store >= *ww {
        let r = *ww / piv;
        dd = store * (1.0 + r * r).sqrt();
    }
    if store < *ww {
        let r = piv / *ww;
        dd = *ww * (1.0 + r * r).sqrt();
    }
    let cos = *ww / dd;
    let sin = piv / dd;
    *ww = dd;
    (cos, sin)
}

/// `fprota`: the rotation applied to the pair `(a, b)`.
fn fprota(cos: f64, sin: f64, a: &mut f64, b: &mut f64) {
    let (stor1, stor2) = (*a, *b);
    *b = cos * stor2 + sin * stor1;
    *a = cos * stor1 - sin * stor2;
}

/// `LSQUnivariateSpline(x, y, interior, k)` with unit weights: the knots are `k + 1` copies of
/// `x[0]`, the interior knots, `k + 1` copies of `x[m - 1]`; the coefficients come from the
/// Givens triangulation of `fpcurf` and the back substitution of `fpback`.
pub fn lsq_spline(x: &[f64], y: &[f64], interior: &[f64], k: usize) -> Option<Spline> {
    let m = x.len();
    if m == 0 || y.len() != m {
        return None;
    }
    let (xb, xe) = (x[0], x[m - 1]);
    let mut t = Vec::with_capacity(interior.len() + 2 * (k + 1));
    t.extend(std::iter::repeat_n(xb, k + 1));
    t.extend_from_slice(interior);
    t.extend(std::iter::repeat_n(xe, k + 1));
    let n = t.len();
    let k1 = k + 1;
    if n < 2 * k1 {
        return None;
    }
    let nk1 = n - k1;
    // a(nk1, k1) and z(nk1), one based.
    let mut a = vec![[0.0f64; 21]; nk1 + 1];
    let mut z = vec![0.0f64; nk1 + 1];
    let tt = |i: usize| t[i - 1];
    let mut l = k1;
    for it in 0..m {
        let xi = x[it];
        let mut yi = y[it];
        while !(xi < tt(l + 1) || l == nk1) {
            l += 1;
        }
        let mut h = fpbspl(&t, k, xi, l);
        let mut j = l - k1;
        for i in 1..=k1 {
            j += 1;
            let piv = h[i];
            if piv == 0.0 {
                continue;
            }
            let (cos, sin) = fpgivs(piv, &mut a[j][1]);
            fprota(cos, sin, &mut yi, &mut z[j]);
            if i == k1 {
                break;
            }
            let mut i2 = 1;
            for i1 in i + 1..=k1 {
                i2 += 1;
                let (mut hv, mut av) = (h[i1], a[j][i2]);
                fprota(cos, sin, &mut hv, &mut av);
                h[i1] = hv;
                a[j][i2] = av;
            }
        }
    }
    // `fpback`: the upper triangular band system of bandwidth k1.
    let mut c = vec![0.0f64; nk1 + 1];
    if a[nk1][1] == 0.0 {
        return None;
    }
    c[nk1] = z[nk1] / a[nk1][1];
    let mut i = nk1 - 1;
    if i > 0 {
        for j in 2..=nk1 {
            let mut store = z[i];
            let i1 = if j < k1 { j - 1 } else { k1 - 1 };
            let mut mm = i;
            for ll in 1..=i1 {
                mm += 1;
                store -= c[mm] * a[i][ll + 1];
            }
            c[i] = store / a[i][1];
            i -= 1;
        }
    }
    // The coefficient array of SciPy has the length of the knots, zero after nk1.
    let mut coef = c[1..].to_vec();
    coef.resize(n, 0.0);
    Some(Spline { t, c: coef, k })
}

impl Spline {
    /// `splev(x, (t, c, k), ext=0)` for one abscissa: the polynomial of the interval holding
    /// it, the end ones outside the knots.
    pub fn eval(&self, x: f64) -> f64 {
        let (t, k) = (&self.t, self.k);
        let k1 = k + 1;
        let nk1 = t.len() - k1;
        let tt = |i: usize| t[i - 1];
        let mut l = k1;
        while !(x < tt(l + 1) || l == nk1) {
            l += 1;
        }
        let h = fpbspl(t, k, x, l);
        let mut sp = 0.0f64;
        let mut ll = l - k1;
        for hj in h.iter().skip(1).take(k1) {
            ll += 1;
            sp += self.c[ll - 1] * hj;
        }
        sp
    }
}

/// `np.arange(start, stop, step)` of doubles: `ceil((stop - start) / step)` values, the first two
/// `start` and `start + step`, every other `start + i * delta` with `delta` their difference.
pub fn np_arange(start: f64, stop: f64, step: f64) -> Vec<f64> {
    let len = ((stop - start) / step).ceil();
    if len.is_nan() || len <= 0.0 {
        return Vec::new();
    }
    let len = len as usize;
    let mut v = Vec::with_capacity(len);
    v.push(start);
    if len > 1 {
        v.push(start + step);
    }
    let delta = if len > 1 { v[1] - v[0] } else { 0.0 };
    for i in 2..len {
        v.push(start + i as f64 * delta);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cubic is reproduced exactly by a cubic spline on any knots, inside and outside them.
    #[test]
    fn a_cubic_is_its_own_least_squares_spline() {
        let x: Vec<f64> = (0..40).map(|i| f64::from(i) * 0.37 + 0.1).collect();
        let f = |v: f64| 0.5 + 1.5 * v - 0.25 * v * v + 0.01 * v * v * v;
        let y: Vec<f64> = x.iter().map(|&v| f(v)).collect();
        let s = lsq_spline(&x, &y, &x[2..x.len() - 2], 3).expect("the spline");
        for v in [0.1, 1.234, 7.0, 14.5] {
            assert!((s.eval(v) - f(v)).abs() < 1e-9, "{v}: {} vs {}", s.eval(v), f(v));
        }
        assert_eq!(np_arange(1.0, 1.35, 0.1).len(), 4);
    }
}
