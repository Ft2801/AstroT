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
// -----------------------------------------------------------------------------

const SQRT_DBL_EPSILON: f64 = 1.490_116_119_384_765_6e-8;
/// `GSL_DBL_MIN`.
const DBL_MIN: f64 = f64::MIN_POSITIVE;
/// `GSL_DBL_EPSILON`.
const DBL_EPSILON: f64 = f64::EPSILON;
/// nielsen.c `LM_ONE_THIRD`.
const LM_ONE_THIRD: f64 = 0.333_333_333_333_333;

/// `GSL_MAX(a, b)`: `a > b ? a : b`.
fn gsl_max(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}

// ------------------------------------------------------------------------- CBLAS

/// `cblas_dnrm2` (scaled sum of squares) over `n` elements with stride `inc`.
pub fn dnrm2(x: &[f64], n: usize, inc: usize) -> f64 {
    if n == 0 {
        return 0.0;
    }
    if n == 1 {
        return x[0].abs();
    }
    let mut scale = 0.0f64;
    let mut ssq = 1.0f64;
    let mut ix = 0usize;
    for _ in 0..n {
        let v = x[ix];
        if v != 0.0 {
            let ax = v.abs();
            if scale < ax {
                ssq = 1.0 + ssq * (scale / ax) * (scale / ax);
                scale = ax;
            } else {
                ssq += (ax / scale) * (ax / scale);
            }
        }
        ix += inc;
    }
    scale * ssq.sqrt()
}

/// Column `j` of a row-major `rows` x `cols` matrix as an element range (start, stride).
fn col_nrm2(a: &[f64], cols: usize, row0: usize, rows: usize, j: usize) -> f64 {
    if rows == 0 {
        return 0.0;
    }
    dnrm2(&a[row0 * cols + j..], rows, cols)
}

/// `gsl_blas_dgemv(CblasTrans, 1.0, J, f, 0.0, g)`: `g = J^T f`, accumulated row by row like
/// the reference CBLAS row-major transposed kernel.
fn gemv_trans(j: &[f64], n: usize, p: usize, f: &[f64], g: &mut [f64]) {
    g.iter_mut().take(p).for_each(|v| *v = 0.0);
    for (r, &fr) in f.iter().enumerate().take(n) {
        let temp = 1.0 * fr;
        if temp != 0.0 {
            let row = &j[r * p..(r + 1) * p];
            crate::parx::each_mut_enum(&mut g[..p], |i, g_at| {
                (*g_at) += temp * row[i];
            });
        }
    }
}

/// `gsl_blas_dgemv(CblasNoTrans, alpha, J, x, 0.0, y)`.
fn gemv_notrans(alpha: f64, j: &[f64], n: usize, p: usize, x: &[f64], y: &mut [f64]) {
    y.iter_mut().take(n).for_each(|v| *v = 0.0);
    if alpha == 0.0 {
        return;
    }
    crate::parx::each_mut_enum(&mut y[..n], |i, y_at| {
        let mut temp = 0.0f64;
        let row = &j[i * p..(i + 1) * p];
        for k in 0..p {
            temp += x[k] * row[k];
        }
        (*y_at) += alpha * temp;
    });
}

// ------------------------------------------------------------------------- linalg

/// `gsl_linalg_householder_transform` on the column `col` of `a` (row-major, `cols` wide)
/// from row `row0` (`m` elements). Returns tau.
fn householder_transform(a: &mut [f64], cols: usize, row0: usize, m: usize, col: usize) -> f64 {
    if m == 1 {
        return 0.0;
    }
    let base = row0 * cols + col;
    let xnorm = dnrm2(&a[base + cols..], m - 1, cols);
    if xnorm == 0.0 {
        return 0.0;
    }
    let alpha = a[base];
    let sign = if alpha >= 0.0 { 1.0 } else { -1.0 };
    let beta = -sign * alpha.hypot(xnorm);
    let tau = (beta - alpha) / beta;
    let s = alpha - beta;
    if s.abs() > DBL_MIN {
        let k = 1.0 / s;
        for i in 1..m {
            a[base + i * cols] *= k;
        }
        a[base] = beta;
    } else {
        let k1 = DBL_EPSILON / s;
        for i in 1..m {
            a[base + i * cols] *= k1;
        }
        let k2 = 1.0 / DBL_EPSILON;
        for i in 1..m {
            a[base + i * cols] *= k2;
        }
        a[base] = beta;
    }
    tau
}

/// `gsl_linalg_householder_hm(tau, v, A)` without BLAS (GSL is built without `USE_BLAS`):
/// `v` is column `vcol` of `a` from row `row0`; `A` is the block rows `row0..row0+m`, columns
/// `c0..cols`.
fn householder_hm(tau: f64, a: &mut [f64], cols: usize, row0: usize, m: usize, vcol: usize, c0: usize) {
    if tau == 0.0 {
        return;
    }
    for j in c0..cols {
        let mut wj = a[row0 * cols + j];
        for i in 1..m {
            wj += a[(row0 + i) * cols + j] * a[(row0 + i) * cols + vcol];
        }
        let a0j = a[row0 * cols + j];
        a[row0 * cols + j] = a0j - tau * wj;
        for i in 1..m {
            let aij = a[(row0 + i) * cols + j];
            let vi = a[(row0 + i) * cols + vcol];
            a[(row0 + i) * cols + j] = aij - tau * vi * wj;
        }
    }
}

/// `gsl_linalg_QRPT_decomp`: Householder QR with column pivoting, in place. Returns tau and
/// the permutation (`perm[j]` = original column of column `j`).
fn qrpt_decomp(a: &mut [f64], m: usize, n: usize) -> (Vec<f64>, Vec<usize>) {
    let mut perm: Vec<usize> = (0..n).collect();
    let mut norm: Vec<f64> = crate::parx::collect_range(n, |i| col_nrm2(a, n, 0, m, i));
    let kmin = m.min(n);
    let mut tau = vec![0.0f64; kmin];
    for i in 0..kmin {
        let mut max_norm = norm[i];
        let mut kmax = i;
        for (j, &x) in norm.iter().enumerate().skip(i + 1) {
            if x > max_norm {
                max_norm = x;
                kmax = j;
            }
        }
        if kmax != i {
            for r in 0..m {
                a.swap(r * n + i, r * n + kmax);
            }
            perm.swap(i, kmax);
            norm.swap(i, kmax);
        }
        let tau_i = householder_transform(a, n, i, m - i, i);
        tau[i] = tau_i;
        if i + 1 < n {
            householder_hm(tau_i, a, n, i, m - i, i, i + 1);
        }
        if i + 1 < m {
            for j in (i + 1)..n {
                let x = norm[j];
                if x > 0.0 {
                    let temp = a[i * n + j] / x;
                    let mut y = if temp.abs() >= 1.0 { 0.0 } else { x * (1.0 - temp * temp).sqrt() };
                    if (y / x).abs() < 20.0f64.sqrt() * SQRT_DBL_EPSILON {
                        y = col_nrm2(a, n, i + 1, m - (i + 1), j);
                    }
                    norm[j] = y;
                }
            }
        }
    }
    (tau, perm)
}

/// `gsl_linalg_QR_QTvec`: `v = Q^T v` with `gsl_linalg_householder_hv` (`ddot`, `daxpy`).
fn qr_qtvec(qr: &[f64], m: usize, n: usize, tau: &[f64], v: &mut [f64]) {
    for i in 0..m.min(n) {
        let ti = tau[i];
        if ti == 0.0 {
            continue;
        }
        let w0 = v[i];
        let mut d1 = 0.0f64;
        for k in 1..(m - i) {
            d1 += qr[(i + k) * n + i] * v[i + k];
        }
        let d = w0 + d1;
        v[i] = w0 - ti * d;
        let alpha = -ti * d;
        if alpha != 0.0 {
            for k in 1..(m - i) {
                v[i + k] += alpha * qr[(i + k) * n + i];
            }
        }
    }
}

/// MINPACK `qrsolv` as in GSL `multifit_nlinear/qrsolv.c`: solves
/// `[R; lambda D P] z = [qtb; 0]` with Givens rotations. `r` holds R in its upper triangle
/// (`n` x `n` leading block of the `m` x `n` QR matrix, diagonal restored on exit).
#[allow(clippy::too_many_arguments)]
fn qrsolv(
    r: &mut [f64],
    ncols: usize,
    perm: &[usize],
    lambda: f64,
    diag: &[f64],
    qtb: &[f64],
    s: &mut [f64],
    x: &mut [f64],
    work: &mut [f64],
) {
    let n = ncols;
    let ri = |i: usize, j: usize| i * ncols + j;
    let si = |i: usize, j: usize| i * n + j;
    for j in 0..n {
        let rjj = r[ri(j, j)];
        let qtbj = qtb[j];
        for i in (j + 1)..n {
            s[si(i, j)] = r[ri(j, i)];
        }
        x[j] = rjj;
        work[j] = qtbj;
    }
    for j in 0..n {
        let pj = perm[j];
        let diagpj = lambda * diag[pj];
        if diagpj == 0.0 {
            continue;
        }
        s[si(j, j)] = diagpj;
        for k in (j + 1)..n {
            s[si(k, k)] = 0.0;
        }
        let mut qtbpj = 0.0f64;
        for k in j..n {
            let wk = work[k];
            let rkk = r[ri(k, k)];
            let skk = s[si(k, k)];
            if skk == 0.0 {
                continue;
            }
            let (sine, cosine);
            if rkk.abs() < skk.abs() {
                let cotangent = rkk / skk;
                sine = 0.5 / (0.25 + 0.25 * cotangent * cotangent).sqrt();
                cosine = sine * cotangent;
            } else {
                let tangent = skk / rkk;
                cosine = 0.5 / (0.25 + 0.25 * tangent * tangent).sqrt();
                sine = cosine * tangent;
            }
            let new_rkk = cosine * rkk + sine * skk;
            let new_wk = cosine * wk + sine * qtbpj;
            qtbpj = -sine * wk + cosine * qtbpj;
            r[ri(k, k)] = new_rkk;
            s[si(k, k)] = new_rkk;
            work[k] = new_wk;
            for i in (k + 1)..n {
                let sik = s[si(i, k)];
                let sii = s[si(i, i)];
                let new_sik = cosine * sik + sine * sii;
                let new_sii = -sine * sik + cosine * sii;
                s[si(i, k)] = new_sik;
                s[si(i, i)] = new_sii;
            }
        }
        r[ri(j, j)] = x[j];
    }
    let mut nsing = n;
    for j in 0..n {
        if s[si(j, j)] == 0.0 {
            nsing = j;
            break;
        }
    }
    for w in work.iter_mut().take(n).skip(nsing) {
        *w = 0.0;
    }
    for k in 0..nsing {
        let mut sum = 0.0f64;
        let j = (nsing - 1) - k;
        for i in (j + 1)..nsing {
            sum += s[si(i, j)] * work[i];
        }
        let wj = work[j];
        let sjj = s[si(j, j)];
        work[j] = (wj - sum) / sjj;
    }
    for j in 0..n {
        x[perm[j]] = work[j];
    }
}

// ------------------------------------------------------------------------- driver

/// A least-squares problem for [`driver`]: residuals and analytic Jacobian (row-major
/// `n` x `p`).
pub trait Problem {
    fn f(&mut self, x: &[f64], f: &mut [f64]);
    fn df(&mut self, x: &[f64], j: &mut [f64]);
}

/// Outcome of [`driver`] (`gsl_multifit_nlinear_driver`).
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    /// Final parameters (`w->x`).
    pub x: Vec<f64>,
    /// `GSL_SUCCESS` (true) or not (GSL_EMAXITER and friends).
    pub success: bool,
    /// The `info` flag (1 small step, 2 small gradient, 27 = GSL_ENOPROG on the first
    /// iteration, 0 otherwise).
    pub info: i32,
    /// Iterations performed.
    pub iterations: usize,
}

struct Trust<'a, P: Problem> {
    prob: &'a mut P,
    n: usize,
    p: usize,
    x: Vec<f64>,
    f: Vec<f64>,
    j: Vec<f64>,
    g: Vec<f64>,
    dx: Vec<f64>,
    diag: Vec<f64>,
    delta: f64,
    mu: f64,
    nu: i64,
    x_trial: Vec<f64>,
    f_trial: Vec<f64>,
    workn: Vec<f64>,
    vel: Vec<f64>,
    // qr solver state
    qr: Vec<f64>,
    tau: Vec<f64>,
    perm: Vec<usize>,
    t: Vec<f64>,
    qtf: Vec<f64>,
}

const GSL_ENOPROG: i32 = 27;

impl<P: Problem> Trust<'_, P> {
    /// `trust_init`.
    fn init(&mut self) {
        self.prob.f(&self.x, &mut self.f);
        self.prob.df(&self.x, &mut self.j);
        gemv_trans(&self.j, self.n, self.p, &self.f, &mut self.g);
        // init_diag_more
        self.diag.iter_mut().for_each(|d| *d = 0.0);
        self.update_diag_more();
        // trust_scaled_norm
        let mut e2 = 0.0f64;
        for i in 0..self.p {
            let u = self.diag[i] * self.x[i];
            e2 += u * u;
        }
        let dx_norm = e2.sqrt();
        self.delta = 0.3 * gsl_max(1.0, dx_norm);
        // nielsen_init
        let mut max = -1.0f64;
        for jc in 0..self.p {
            let norm = col_nrm2(&self.j, self.p, 0, self.n, jc) / self.diag[jc];
            max = gsl_max(max, norm);
        }
        self.mu = 1.0e-3 * max * max;
        self.nu = 2;
        self.vel.iter_mut().for_each(|v| *v = 0.0);
    }

    fn update_diag_more(&mut self) {
        for jc in 0..self.p {
            let mut norm = col_nrm2(&self.j, self.p, 0, self.n, jc);
            if norm == 0.0 {
                norm = 1.0;
            }
            self.diag[jc] = gsl_max(self.diag[jc], norm);
        }
    }

    /// `lm_step` with the QR solver (`qr_presolve` + `qr_solve`); the step is `vel` (no
    /// geodesic acceleration: `dx = 1.0 * vel + 0.5 * 0`).
    fn lm_step(&mut self) {
        let (n, p) = (self.n, self.p);
        let sqrt_mu = self.mu.sqrt();
        self.qtf.copy_from_slice(&self.f);
        qr_qtvec(&self.qr, n, p, &self.tau, &mut self.qtf);
        let mut work = vec![0.0f64; n];
        qrsolv(&mut self.qr, p, &self.perm, sqrt_mu, &self.diag, &self.qtf, &mut self.t, &mut self.vel, &mut work);
        crate::parx::each_mut(&mut (self.vel)[..], |v| {
            *v *= -1.0;
        });
        for i in 0..p {
            self.dx[i] = 1.0 * self.vel[i] + 0.5 * 0.0;
        }
    }

    /// `trust_calc_rho` with `lm_preduction`.
    fn calc_rho(&mut self) -> f64 {
        let normf = dnrm2(&self.f, self.n, 1);
        let normf_trial = dnrm2(&self.f_trial, self.n, 1);
        if normf_trial >= normf {
            return -1.0;
        }
        let u = normf_trial / normf;
        let actual_reduction = 1.0 - u * u;
        // lm_preduction
        let mut e2 = 0.0f64;
        for i in 0..self.p {
            let v = self.diag[i] * self.vel[i];
            e2 += v * v;
        }
        let norm_dp = e2.sqrt();
        gemv_notrans(1.0, &self.j, self.n, self.p, &self.vel, &mut self.workn);
        let norm_jp = dnrm2(&self.workn, self.n, 1);
        let u2 = norm_jp / normf;
        let v2 = norm_dp / normf;
        let pred = u2 * u2 + 2.0 * self.mu * v2 * v2;
        if pred > 0.0 { actual_reduction / pred } else { -1.0 }
    }

    /// `trust_iterate`. Returns `GSL_ENOPROG` after 16 rejected steps, 0 otherwise.
    fn iterate(&mut self) -> i32 {
        // lm_preloop -> qr_init
        self.qr.copy_from_slice(&self.j);
        let (tau, perm) = qrpt_decomp(&mut self.qr, self.n, self.p);
        self.tau = tau;
        self.perm = perm;
        let mut bad_steps = 0;
        loop {
            self.lm_step();
            for i in 0..self.p {
                self.x_trial[i] = self.x[i] + self.dx[i];
            }
            self.prob.f(&self.x_trial, &mut self.f_trial);
            let rho = self.calc_rho();
            // trust_eval_step rejects `rho <= 0` only: a NaN ratio is accepted, as in GSL.
            let foundstep = rho.is_nan() || rho > 0.0;
            if rho > 0.75 {
                self.delta *= 3.0;
            } else if rho < 0.25 {
                self.delta /= 2.0;
            }
            if foundstep {
                self.prob.df(&self.x_trial, &mut self.j);
                self.x.copy_from_slice(&self.x_trial);
                self.f.copy_from_slice(&self.f_trial);
                gemv_trans(&self.j, self.n, self.p, &self.f, &mut self.g);
                self.update_diag_more();
                // nielsen_accept
                self.nu = 2;
                let mut b = 2.0 * rho - 1.0;
                b = 1.0 - b * b * b;
                self.mu *= gsl_max(LM_ONE_THIRD, b);
                return 0;
            }
            // nielsen_reject
            self.mu *= self.nu as f64;
            self.nu <<= 1;
            bad_steps += 1;
            if bad_steps > 15 {
                return GSL_ENOPROG;
            }
        }
    }

    /// `gsl_multifit_nlinear_test`: 1 (small step), 2 (small gradient) or 0 (continue).
    fn test(&self, xtol: f64, gtol: f64) -> i32 {
        let epsabs = xtol * xtol;
        let mut ok = true;
        for i in 0..self.p {
            let tolerance = epsabs + xtol * self.x[i].abs();
            let pass = self.dx[i].abs() < tolerance;
            if !pass {
                ok = false;
                break;
            }
        }
        if ok {
            return 1;
        }
        let mut gnorm = 0.0f64;
        for i in 0..self.p {
            let xi = gsl_max(self.x[i], 1.0);
            let tmp = (xi * self.g[i]).abs();
            if tmp > gnorm {
                gnorm = tmp;
            }
        }
        let fnorm = dnrm2(&self.f, self.n, 1);
        let phi = 0.5 * fnorm * fnorm;
        if gnorm <= gtol * gsl_max(phi, 1.0) {
            return 2;
        }
        0
    }
}

/// `gsl_multifit_nlinear_alloc(gsl_multifit_nlinear_trust, default parameters with
/// trs_lm)` + `init` + `driver(maxiter, xtol, gtol, ftol)`. `n` residuals, `x0.len()`
/// parameters (`n >= p` required, as GSL).
pub fn driver<P: Problem>(prob: &mut P, x0: &[f64], n: usize, maxiter: usize, xtol: f64, gtol: f64) -> Option<Fit> {
    let p = x0.len();
    if n < p || p == 0 {
        return None;
    }
    let mut t = Trust {
        prob,
        n,
        p,
        x: x0.to_vec(),
        f: vec![0.0; n],
        j: vec![0.0; n * p],
        g: vec![0.0; p],
        dx: vec![0.0; p],
        diag: vec![0.0; p],
        delta: 0.0,
        mu: 0.0,
        nu: 2,
        x_trial: vec![0.0; p],
        f_trial: vec![0.0; n],
        workn: vec![0.0; n],
        vel: vec![0.0; p],
        qr: vec![0.0; n * p],
        tau: vec![0.0; p],
        perm: (0..p).collect(),
        t: vec![0.0; p * p],
        qtf: vec![0.0; n],
    };
    t.init();
    let mut iter = 0usize;
    let mut info;
    loop {
        let status = t.iterate();
        if status == GSL_ENOPROG && iter == 0 {
            return Some(Fit { x: t.x, success: false, info: GSL_ENOPROG, iterations: 1 });
        }
        iter += 1;
        info = t.test(xtol, gtol);
        if info != 0 || iter >= maxiter {
            break;
        }
    }
    let success = info != 0;
    Some(Fit { x: t.x, success, info, iterations: iter })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dnrm2_matches_the_scaled_algorithm() {
        assert_eq!(dnrm2(&[3.0, 4.0], 2, 1), 5.0);
        assert_eq!(dnrm2(&[-7.0], 1, 1), 7.0);
        assert_eq!(dnrm2(&[0.0, 0.0, 0.0], 3, 1), 0.0);
        // stride
        assert_eq!(dnrm2(&[3.0, 9.0, 4.0, 9.0], 2, 2), 5.0);
    }

    #[test]
    fn qrpt_reconstructs_r_norms() {
        // 3x2 matrix; after QRPT the first diagonal element has the largest column norm.
        let mut a = vec![1.0, 10.0, 2.0, 0.0, 2.0, 1.0];
        let (_tau, perm) = qrpt_decomp(&mut a, 3, 2);
        assert_eq!(perm, vec![1, 0]);
        let norm_c1 = (100.0f64 + 0.0 + 1.0).sqrt();
        assert!((a[0].abs() - norm_c1).abs() < 1e-12);
    }

    struct Exp {
        t: Vec<f64>,
        y: Vec<f64>,
    }

    impl Problem for Exp {
        fn f(&mut self, x: &[f64], f: &mut [f64]) {
            for ((fi, &ti), &yi) in f.iter_mut().zip(&self.t).zip(&self.y) {
                *fi = x[0] * (-x[1] * ti).exp() + x[2] - yi;
            }
        }
        fn df(&mut self, x: &[f64], j: &mut [f64]) {
            for i in 0..self.t.len() {
                let e = (-x[1] * self.t[i]).exp();
                j[i * 3] = e;
                j[i * 3 + 1] = -self.t[i] * x[0] * e;
                j[i * 3 + 2] = 1.0;
            }
        }
    }

    #[test]
    fn levenberg_marquardt_fits_an_exponential() {
        let t: Vec<f64> = (0..40).map(|i| i as f64 * 0.1).collect();
        let y: Vec<f64> = t.iter().map(|&v| 5.0 * (-1.5 * v).exp() + 1.0).collect();
        let mut p = Exp { t, y };
        let fit = driver(&mut p, &[1.0, 1.0, 0.0], 40, 200, 1e-8, 1e-8).unwrap();
        assert!(fit.success);
        assert!((fit.x[0] - 5.0).abs() < 1e-6 && (fit.x[1] - 1.5).abs() < 1e-6 && (fit.x[2] - 1.0).abs() < 1e-6, "{:?}", fit.x);
    }
}
