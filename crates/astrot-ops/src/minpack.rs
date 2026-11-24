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
// This file is derived from MINPACK (lmdif, lmpar, qrfac, qrsolv, enorm, fdjac2),
// Argonne National Laboratory, J. J. More, B. S. Garbow and K. E. Hillstrom
// (1980), as distributed with SciPy (https://github.com/scipy/scipy, the
// MINPACK licence). Translated to Rust by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! `scipy.optimize.leastsq` without a Jacobian: the Levenberg-Marquardt of MINPACK `lmdif` with
//! its forward difference Jacobian. The matrices keep the column major layout and the one based
//! loops of the Fortran, so every operation is the one of the reference in its order.

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

/// `dpmpar(1)`, the machine precision.
const EPSMCH: f64 = f64::EPSILON;
/// `dpmpar(2)`, the smallest magnitude.
const DWARF: f64 = f64::MIN_POSITIVE;

/// `enorm`: the Euclidean norm with the scaling of small and large components.
pub fn enorm(x: &[f64]) -> f64 {
    let (rdwarf, rgiant) = (3.834e-20f64, 1.304e19f64);
    let (mut s1, mut s2, mut s3, mut x1max, mut x3max) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let agiant = rgiant / x.len() as f64;
    for &v in x {
        let xabs = v.abs();
        if xabs > rdwarf && xabs < agiant {
            s2 += xabs * xabs;
        } else if xabs <= rdwarf {
            if xabs > x3max {
                let r = x3max / xabs;
                s3 = 1.0 + s3 * (r * r);
                x3max = xabs;
            } else if xabs != 0.0 {
                let r = xabs / x3max;
                s3 += r * r;
            }
        } else if xabs > x1max {
            let r = x1max / xabs;
            s1 = 1.0 + s1 * (r * r);
            x1max = xabs;
        } else {
            let r = xabs / x1max;
            s1 += r * r;
        }
    }
    if s1 != 0.0 {
        x1max * (s1 + (s2 / x1max) / x1max).sqrt()
    } else if s2 != 0.0 {
        if s2 >= x3max { (s2 * (1.0 + (x3max / s2) * (x3max * s3))).sqrt() } else { (x3max * ((s2 / x3max) + (x3max * s3))).sqrt() }
    } else {
        x3max * s3.sqrt()
    }
}

/// A column major `m` x `n` matrix with one based accessors.
struct Mat {
    m: usize,
    d: Vec<f64>,
}

impl Mat {
    fn new(m: usize, n: usize) -> Self {
        Self { m, d: vec![0.0; m * n] }
    }
    #[inline]
    fn at(&self, i: usize, j: usize) -> f64 {
        self.d[(j - 1) * self.m + (i - 1)]
    }
    #[inline]
    fn set(&mut self, i: usize, j: usize, v: f64) {
        self.d[(j - 1) * self.m + (i - 1)] = v;
    }
    /// Column `j` from row `i` down.
    fn col(&self, j: usize, i: usize) -> &[f64] {
        &self.d[(j - 1) * self.m + (i - 1)..j * self.m]
    }
}

/// `qrfac` with column pivoting.
fn qrfac(m: usize, n: usize, a: &mut Mat, ipvt: &mut [usize], rdiag: &mut [f64], acnorm: &mut [f64], wa: &mut [f64]) {
    for j in 1..=n {
        acnorm[j] = enorm(a.col(j, 1));
        rdiag[j] = acnorm[j];
        wa[j] = rdiag[j];
        ipvt[j] = j;
    }
    let minmn = m.min(n);
    for j in 1..=minmn {
        let mut kmax = j;
        for k in j..=n {
            if rdiag[k] > rdiag[kmax] {
                kmax = k;
            }
        }
        if kmax != j {
            for i in 1..=m {
                let temp = a.at(i, j);
                a.set(i, j, a.at(i, kmax));
                a.set(i, kmax, temp);
            }
            rdiag[kmax] = rdiag[j];
            wa[kmax] = wa[j];
            ipvt.swap(j, kmax);
        }
        let mut ajnorm = enorm(a.col(j, j));
        if ajnorm != 0.0 {
            if a.at(j, j) < 0.0 {
                ajnorm = -ajnorm;
            }
            for i in j..=m {
                a.set(i, j, a.at(i, j) / ajnorm);
            }
            a.set(j, j, a.at(j, j) + 1.0);
            for k in j + 1..=n {
                let mut sum = 0.0;
                for i in j..=m {
                    sum += a.at(i, j) * a.at(i, k);
                }
                let temp = sum / a.at(j, j);
                for i in j..=m {
                    a.set(i, k, a.at(i, k) - temp * a.at(i, j));
                }
                if rdiag[k] != 0.0 {
                    let temp = a.at(j, k) / rdiag[k];
                    rdiag[k] *= (0.0f64).max(1.0 - temp * temp).sqrt();
                    let r = rdiag[k] / wa[k];
                    if 0.05 * (r * r) <= EPSMCH {
                        rdiag[k] = if j < m { enorm(a.col(k, j + 1)) } else { 0.0 };
                        wa[k] = rdiag[k];
                    }
                }
            }
        }
        rdiag[j] = -ajnorm;
    }
}

/// `qrsolv`.
fn qrsolv(n: usize, r: &mut Mat, ipvt: &[usize], diag: &[f64], qtb: &[f64], x: &mut [f64], sdiag: &mut [f64], wa: &mut [f64]) {
    for j in 1..=n {
        for i in j..=n {
            r.set(i, j, r.at(j, i));
        }
        x[j] = r.at(j, j);
        wa[j] = qtb[j];
    }
    for j in 1..=n {
        let l = ipvt[j];
        if diag[l] != 0.0 {
            for k in j..=n {
                sdiag[k] = 0.0;
            }
            sdiag[j] = diag[l];
            let mut qtbpj = 0.0;
            for k in j..=n {
                if sdiag[k] == 0.0 {
                    continue;
                }
                let (cos, sin);
                if r.at(k, k).abs() < sdiag[k].abs() {
                    let cotan = r.at(k, k) / sdiag[k];
                    sin = 0.5 / (0.25 + 0.25 * (cotan * cotan)).sqrt();
                    cos = sin * cotan;
                } else {
                    let tan = sdiag[k] / r.at(k, k);
                    cos = 0.5 / (0.25 + 0.25 * (tan * tan)).sqrt();
                    sin = cos * tan;
                }
                r.set(k, k, cos * r.at(k, k) + sin * sdiag[k]);
                let temp = cos * wa[k] + sin * qtbpj;
                qtbpj = -sin * wa[k] + cos * qtbpj;
                wa[k] = temp;
                for i in k + 1..=n {
                    let temp = cos * r.at(i, k) + sin * sdiag[i];
                    sdiag[i] = -sin * r.at(i, k) + cos * sdiag[i];
                    r.set(i, k, temp);
                }
            }
        }
        sdiag[j] = r.at(j, j);
        r.set(j, j, x[j]);
    }
    let mut nsing = n;
    for j in 1..=n {
        if sdiag[j] == 0.0 && nsing == n {
            nsing = j - 1;
        }
        if nsing < n {
            wa[j] = 0.0;
        }
    }
    for k in 1..=nsing {
        let j = nsing - k + 1;
        let mut sum = 0.0;
        for i in j + 1..=nsing {
            sum += r.at(i, j) * wa[i];
        }
        wa[j] = (wa[j] - sum) / sdiag[j];
    }
    for j in 1..=n {
        x[ipvt[j]] = wa[j];
    }
}

/// `lmpar`.
fn lmpar(
    n: usize,
    r: &mut Mat,
    ipvt: &[usize],
    diag: &[f64],
    qtb: &[f64],
    delta: f64,
    par: &mut f64,
    x: &mut [f64],
    sdiag: &mut [f64],
    wa1: &mut [f64],
    wa2: &mut [f64],
) {
    let mut nsing = n;
    for j in 1..=n {
        wa1[j] = qtb[j];
        if r.at(j, j) == 0.0 && nsing == n {
            nsing = j - 1;
        }
        if nsing < n {
            wa1[j] = 0.0;
        }
    }
    for k in 1..=nsing {
        let j = nsing - k + 1;
        wa1[j] /= r.at(j, j);
        let temp = wa1[j];
        for i in 1..j {
            wa1[i] -= r.at(i, j) * temp;
        }
    }
    for j in 1..=n {
        x[ipvt[j]] = wa1[j];
    }
    let mut iter = 0;
    for j in 1..=n {
        wa2[j] = diag[j] * x[j];
    }
    let mut dxnorm = enorm(&wa2[1..=n]);
    let mut fp = dxnorm - delta;
    if fp <= 0.1 * delta {
        *par = 0.0;
        return;
    }
    let mut parl = 0.0;
    if nsing >= n {
        for j in 1..=n {
            let l = ipvt[j];
            wa1[j] = diag[l] * (wa2[l] / dxnorm);
        }
        for j in 1..=n {
            let mut sum = 0.0;
            for i in 1..j {
                sum += r.at(i, j) * wa1[i];
            }
            wa1[j] = (wa1[j] - sum) / r.at(j, j);
        }
        let temp = enorm(&wa1[1..=n]);
        parl = ((fp / delta) / temp) / temp;
    }
    for j in 1..=n {
        let mut sum = 0.0;
        for i in 1..=j {
            sum += r.at(i, j) * qtb[i];
        }
        wa1[j] = sum / diag[ipvt[j]];
    }
    let gnorm = enorm(&wa1[1..=n]);
    let mut paru = gnorm / delta;
    if paru == 0.0 {
        paru = DWARF / delta.min(0.1);
    }
    *par = par.max(parl);
    *par = par.min(paru);
    if *par == 0.0 {
        *par = gnorm / dxnorm;
    }
    loop {
        iter += 1;
        if *par == 0.0 {
            *par = DWARF.max(0.001 * paru);
        }
        let temp = par.sqrt();
        for j in 1..=n {
            wa1[j] = temp * diag[j];
        }
        let wa1c = wa1.to_vec();
        qrsolv(n, r, ipvt, &wa1c, qtb, x, sdiag, wa2);
        for j in 1..=n {
            wa2[j] = diag[j] * x[j];
        }
        dxnorm = enorm(&wa2[1..=n]);
        let temp = fp;
        fp = dxnorm - delta;
        if fp.abs() <= 0.1 * delta || (parl == 0.0 && fp <= temp && temp < 0.0) || iter == 10 {
            break;
        }
        for j in 1..=n {
            let l = ipvt[j];
            wa1[j] = diag[l] * (wa2[l] / dxnorm);
        }
        for j in 1..=n {
            wa1[j] /= sdiag[j];
            let temp = wa1[j];
            for i in j + 1..=n {
                wa1[i] -= r.at(i, j) * temp;
            }
        }
        let temp = enorm(&wa1[1..=n]);
        let parc = ((fp / delta) / temp) / temp;
        if fp > 0.0 {
            parl = parl.max(*par);
        }
        if fp < 0.0 {
            paru = paru.min(*par);
        }
        *par = parl.max(*par + parc);
    }
    if iter == 0 {
        *par = 0.0;
    }
}

/// `leastsq(func, x0)` with the defaults of SciPy (ftol = xtol = 1.49012e-8, gtol = 0, maxfev =
/// 200 (n + 1), epsfcn = the machine precision, factor = 100, the scaling from the Jacobian):
/// `func(x, out)` writes the `m` residuals. Returns the solution and the `info` of `lmdif`.
pub fn leastsq(func: impl FnMut(&[f64], &mut [f64]), x0: &[f64], m: usize) -> (Vec<f64>, i32) {
    let (x, info, _, _) = lm_core(func, x0, m, &Control::leastsq(x0.len()));
    (x, info)
}

/// `least_squares(func, x0, method='lm', max_nfev=...)` with the defaults of SciPy 1.18 (ftol =
/// xtol = gtol = 1e-8, the scaling from the Jacobian, the 2-point Jacobian of
/// `approx_derivative`): the solution, its residuals and the Jacobian there (row major).
pub fn least_squares_lm(mut func: impl FnMut(&[f64], &mut [f64]), x0: &[f64], m: usize, max_nfev: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let n = x0.len();
    let control = Control { ftol: 1e-8, xtol: 1e-8, gtol: 1e-8, maxfev: max_nfev, numdiff: true };
    let (x, _, _, _) = lm_core(&mut func, x0, m, &control);
    let mut f0 = vec![0.0; m];
    func(&x, &mut f0);
    let mut jac = vec![0.0; m * n];
    let mut at = x.clone();
    let mut f1 = vec![0.0; m];
    for j in 0..n {
        let h = numdiff_step(x[j]);
        at[j] = x[j] + h;
        func(&at, &mut f1);
        at[j] = x[j];
        let dx = (x[j] + h) - x[j];
        for i in 0..m {
            jac[i * n + j] = (f1[i] - f0[i]) / dx;
        }
    }
    (x, f0, jac)
}

/// `_compute_absolute_step` of the 2-point scheme.
fn numdiff_step(x: f64) -> f64 {
    let sign = if x >= 0.0 { 1.0 } else { -1.0 };
    EPSMCH.sqrt() * sign * x.abs().max(1.0)
}

/// The stopping rules of a fit, and which forward difference its Jacobian takes.
struct Control {
    ftol: f64,
    xtol: f64,
    gtol: f64,
    maxfev: usize,
    /// The differences of `approx_derivative` (whose calls `lmder` does not count) instead of
    /// those of `fdjac2`.
    numdiff: bool,
}

impl Control {
    fn leastsq(n: usize) -> Self {
        Self { ftol: 1.49012e-8, xtol: 1.49012e-8, gtol: 0.0, maxfev: 200 * (n + 1), numdiff: false }
    }
}

/// [`leastsq`] with the `cov_x` of `scipy.optimize.leastsq(full_output=True)`: the inverse of the
/// triangle R of the last QR factorisation (`dtrtri`, upper, non-unit), its rows put back in the
/// order of the columns (`invR[perm] = invR`), times its transpose. `None` when the fit did not
/// converge (info outside 1..4) or R is singular, as SciPy returns.
pub fn leastsq_cov(func: impl FnMut(&[f64], &mut [f64]), x0: &[f64], m: usize) -> (Vec<f64>, i32, Option<Vec<Vec<f64>>>) {
    let n = x0.len();
    let (x, info, fjac, ipvt) = lm_core(func, x0, m, &Control::leastsq(n));
    if !(1..=4).contains(&info) || ipvt.len() != n + 1 {
        return (x, info, None);
    }
    // `dtrti2` of OpenBLAS: unfused, column by column (`trmv` by columns, then the scale).
    let mut a = vec![vec![0.0f64; n]; n];
    for i in 0..n {
        for j in i..n {
            a[i][j] = fjac.at(i + 1, j + 1);
        }
    }
    for j in 0..n {
        if a[j][j] == 0.0 {
            return (x, info, None);
        }
        a[j][j] = 1.0 / a[j][j];
        let ajj = -a[j][j];
        let mut col: Vec<f64> = (0..j).map(|i| a[i][j]).collect();
        for i in 0..j {
            let xi = col[i];
            for k in 0..i {
                col[k] += xi * a[k][i];
            }
            col[i] *= a[i][i];
        }
        for (i, v) in col.into_iter().enumerate() {
            a[i][j] = v * ajj;
        }
    }
    let mut inv = vec![vec![0.0f64; n]; n];
    for (i, row) in a.into_iter().enumerate() {
        inv[ipvt[i + 1] - 1] = row;
    }
    // `invR @ invR.T`: the dgemm of OpenBLAS, fused multiply-adds along k from zero.
    let cov = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| {
                    let mut s = 0.0f64;
                    for k in 0..n {
                        s = inv[i][k].mul_add(inv[j][k], s);
                    }
                    s
                })
                .collect()
        })
        .collect();
    (x, info, Some(cov))
}

/// The body of `lmdif` and `lmder`, factor = 100 and the scaling from the Jacobian: the solution, the info code, the final
/// Jacobian factorisation (R in its upper triangle) and the pivots (one based).
fn lm_core(mut func: impl FnMut(&[f64], &mut [f64]), x0: &[f64], m: usize, control: &Control) -> (Vec<f64>, i32, Mat, Vec<usize>) {
    let n = x0.len();
    let &Control { ftol, xtol, gtol, maxfev, numdiff } = control;
    let factor = 100.0f64;
    let epsfcn = EPSMCH;
    // One based work arrays.
    let mut x = vec![0.0f64; n + 1];
    x[1..].copy_from_slice(x0);
    let mut fvec = vec![0.0f64; m + 1];
    let mut diag = vec![0.0f64; n + 1];
    let mut qtf = vec![0.0f64; n + 1];
    let (mut wa1, mut wa2, mut wa3) = (vec![0.0f64; n + 1], vec![0.0f64; n + 1], vec![0.0f64; n + 1]);
    let mut wa4 = vec![0.0f64; m + 1];
    let mut ipvt = vec![0usize; n + 1];
    let mut fjac = Mat::new(m, n);
    let call = |func: &mut dyn FnMut(&[f64], &mut [f64]), x: &[f64], out: &mut [f64]| func(&x[1..], &mut out[1..]);
    if n == 0 || m < n {
        return (x0.to_vec(), 0, Mat::new(0, 0), Vec::new());
    }
    let mut info = 0;
    call(&mut func, &x, &mut fvec);
    let mut nfev = 1;
    let mut fnorm = enorm(&fvec[1..]);
    let mut par = 0.0f64;
    let mut iter = 1;
    let (mut delta, mut xnorm) = (0.0f64, 0.0f64);
    'outer: loop {
        // `fdjac2`
        let eps = epsfcn.max(EPSMCH).sqrt();
        for j in 1..=n {
            let temp = x[j];
            let mut h = if numdiff { numdiff_step(temp) } else { eps * temp.abs() };
            if h == 0.0 {
                h = eps;
            }
            x[j] = temp + h;
            if numdiff {
                h = x[j] - temp;
            }
            call(&mut func, &x, &mut wa4);
            x[j] = temp;
            for i in 1..=m {
                fjac.set(i, j, (wa4[i] - fvec[i]) / h);
            }
        }
        if !numdiff {
            nfev += n;
        }
        qrfac(m, n, &mut fjac, &mut ipvt, &mut wa1, &mut wa2, &mut wa3);
        if iter == 1 {
            for j in 1..=n {
                diag[j] = wa2[j];
                if wa2[j] == 0.0 {
                    diag[j] = 1.0;
                }
            }
            for j in 1..=n {
                wa3[j] = diag[j] * x[j];
            }
            xnorm = enorm(&wa3[1..=n]);
            delta = factor * xnorm;
            if delta == 0.0 {
                delta = factor;
            }
        }
        wa4[1..=m].copy_from_slice(&fvec[1..=m]);
        for j in 1..=n {
            if fjac.at(j, j) != 0.0 {
                let mut sum = 0.0;
                for i in j..=m {
                    sum += fjac.at(i, j) * wa4[i];
                }
                let temp = -sum / fjac.at(j, j);
                for i in j..=m {
                    wa4[i] += fjac.at(i, j) * temp;
                }
            }
            fjac.set(j, j, wa1[j]);
            qtf[j] = wa4[j];
        }
        let mut gnorm = 0.0f64;
        if fnorm != 0.0 {
            for j in 1..=n {
                let l = ipvt[j];
                if wa2[l] != 0.0 {
                    let mut sum = 0.0;
                    for i in 1..=j {
                        sum += fjac.at(i, j) * (qtf[i] / fnorm);
                    }
                    gnorm = gnorm.max((sum / wa2[l]).abs());
                }
            }
        }
        if gnorm <= gtol {
            info = 4;
        }
        if info != 0 {
            break;
        }
        for j in 1..=n {
            diag[j] = diag[j].max(wa2[j]);
        }
        loop {
            lmpar(n, &mut fjac, &ipvt, &diag, &qtf, delta, &mut par, &mut wa1, &mut wa2, &mut wa3, &mut wa4);
            for j in 1..=n {
                wa1[j] = -wa1[j];
                wa2[j] = x[j] + wa1[j];
                wa3[j] = diag[j] * wa1[j];
            }
            let pnorm = enorm(&wa3[1..=n]);
            if iter == 1 {
                delta = delta.min(pnorm);
            }
            call(&mut func, &wa2, &mut wa4);
            nfev += 1;
            let fnorm1 = enorm(&wa4[1..=m]);
            let mut actred = -1.0;
            if 0.1 * fnorm1 < fnorm {
                let r = fnorm1 / fnorm;
                actred = 1.0 - r * r;
            }
            for j in 1..=n {
                wa3[j] = 0.0;
                let temp = wa1[ipvt[j]];
                for i in 1..=j {
                    wa3[i] += fjac.at(i, j) * temp;
                }
            }
            let temp1 = enorm(&wa3[1..=n]) / fnorm;
            let temp2 = (par.sqrt() * pnorm) / fnorm;
            let prered = temp1 * temp1 + temp2 * temp2 / 0.5;
            let dirder = -(temp1 * temp1 + temp2 * temp2);
            let mut ratio = 0.0;
            if prered != 0.0 {
                ratio = actred / prered;
            }
            if ratio <= 0.25 {
                let mut temp = if actred >= 0.0 { 0.5 } else { 0.5 * dirder / (dirder + 0.5 * actred) };
                if 0.1 * fnorm1 >= fnorm || temp < 0.1 {
                    temp = 0.1;
                }
                delta = temp * delta.min(pnorm / 0.1);
                par /= temp;
            } else if par == 0.0 || ratio >= 0.75 {
                delta = pnorm / 0.5;
                par *= 0.5;
            }
            if ratio >= 0.0001 {
                for j in 1..=n {
                    x[j] = wa2[j];
                    wa2[j] = diag[j] * x[j];
                }
                fvec[1..=m].copy_from_slice(&wa4[1..=m]);
                xnorm = enorm(&wa2[1..=n]);
                fnorm = fnorm1;
                iter += 1;
            }
            if actred.abs() <= ftol && prered <= ftol && 0.5 * ratio <= 1.0 {
                info = 1;
            }
            if delta <= xtol * xnorm {
                info = 2;
            }
            if actred.abs() <= ftol && prered <= ftol && 0.5 * ratio <= 1.0 && info == 2 {
                info = 3;
            }
            if info != 0 {
                break 'outer;
            }
            if nfev >= maxfev {
                info = 5;
            }
            if actred.abs() <= EPSMCH && prered <= EPSMCH && 0.5 * ratio <= 1.0 {
                info = 6;
            }
            if delta <= EPSMCH * xnorm {
                info = 7;
            }
            if gnorm <= EPSMCH {
                info = 8;
            }
            if info != 0 {
                break 'outer;
            }
            if ratio >= 0.0001 {
                break;
            }
        }
    }
    (x[1..].to_vec(), info, fjac, ipvt)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight line through exact points is found to the precision of the stopping test.
    #[test]
    fn leastsq_fits_a_line() {
        let xs: Vec<f64> = (0..20).map(f64::from).collect();
        let ys: Vec<f64> = xs.iter().map(|x| 2.5 * x - 1.0).collect();
        let (p, info) =
            leastsq(|c, out| out.iter_mut().zip(&xs).zip(&ys).for_each(|((o, x), y)| *o = c[0] + c[1] * x - y), &[0.0, 1.0], 20);
        assert!((1..=4).contains(&info), "{info}");
        assert!((p[0] + 1.0).abs() < 1e-8 && (p[1] - 2.5).abs() < 1e-8, "{p:?}");
    }
}
