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

//! Singular value decomposition (`linalg/svd.c`, `svdstep.c`, `bidiag.c`) and column
//! balancing (`linalg/balance.c`), non-BLAS paths.

use crate::cblas::{dasum, daxpy, dnrm2, dscal};
use crate::householder::{col_copy, hm, hm1, left, right, row_copy, transform_col, transform_row};
use crate::{Block, DBL_EPSILON, GslError, Matrix, SQRT_DBL_MAX, SQRT_DBL_MIN};

/// `gsl_linalg_givens`: rotation taking `(a, b)` to `(|v|, 0)`, returns `(c, s)`.
pub fn givens(a: f64, b: f64) -> (f64, f64) {
    if b == 0.0 {
        (1.0, 0.0)
    } else if b.abs() > a.abs() {
        let t = -a / b;
        let s1 = 1.0 / (1.0 + t * t).sqrt();
        (s1 * t, s1)
    } else {
        let t = -b / a;
        let c1 = 1.0 / (1.0 + t * t).sqrt();
        (c1, c1 * t)
    }
}

/// `gsl_linalg_balance_columns`: scales every column by a power of two so its 1-norm is in
/// `[0.5, 1]`; returns the factors in `d`.
pub fn balance_columns(a: &mut Matrix, d: &mut [f64]) {
    d.iter_mut().for_each(|v| *v = 1.0);
    let cols = a.cols;
    for j in 0..cols {
        let mut s = dasum(&a.data, j, a.rows, cols);
        let mut f = 1.0f64;
        if s == 0.0 || !s.is_finite() {
            d[j] = f;
            continue;
        }
        while s > 1.0 {
            s /= 2.0;
            f *= 2.0;
        }
        while s < 0.5 {
            s *= 2.0;
            f /= 2.0;
        }
        d[j] = f;
        if f != 1.0 {
            dscal(1.0 / f, &mut a.data, j, a.rows, cols);
        }
    }
}

/// Rotation of columns `off + p` and `off + q` of `m` by `(c, s)` (the SVD sweeps' loops).
fn rotate_cols(m: &mut Matrix, off: usize, p: usize, q: usize, c: f64, s: f64) {
    let cols = m.cols;
    for i in 0..m.rows {
        let ip = i * cols + off + p;
        let iq = i * cols + off + q;
        let (up, uq) = (m.data[ip], m.data[iq]);
        m.data[ip] = c * up - s * uq;
        m.data[iq] = s * up + c * uq;
    }
}

/// `chop_small_elements`.
fn chop_small_elements(d: &[f64], f: &mut [f64]) {
    let n = d.len();
    let mut d_i = d[0];
    for i in 0..n - 1 {
        let f_i = f[i];
        let d_ip1 = d[i + 1];
        if f_i.abs() < DBL_EPSILON * (d_i.abs() + d_ip1.abs()) {
            f[i] = 0.0;
        }
        d_i = d_ip1;
    }
}

/// `trailing_eigenvalue` (the default branch, `GOLUB_VAN_LOAN_8_3_2` undefined).
fn trailing_eigenvalue(d: &[f64], f: &[f64]) -> f64 {
    let n = d.len();
    let da = d[n - 2];
    let db = d[n - 1];
    let fa = if n > 2 { f[n - 3] } else { 0.0 };
    let fb = f[n - 2];
    let ta = da * da + fa * fa;
    let tb = db * db + fb * fb;
    let tab = da * fb;
    let dt = (ta - tb) / 2.0;
    let s = ta + tb;
    let (da2, db2) = (da * da, db * db);
    let (fa2, fb2) = (fa * fa, fb * fb);
    let p = (da2 * db2) + (fa2 * db2) + (fa2 * fb2);
    let dd = dt.hypot(tab);
    let r1 = s / 2.0 + dd;
    if dt >= 0.0 { if r1 > 0.0 { p / r1 } else { 0.0 } } else { r1 }
}

/// Binary exponent of `frexp` (`x = m 2^e`, `0.5 <= |m| < 1`).
fn frexp_exp(x: f64) -> i32 {
    if x == 0.0 || !x.is_finite() {
        return 0;
    }
    let e = ((x.to_bits() >> 52) & 0x7ff) as i32;
    if e == 0 {
        let y = x * f64::from_bits(((54 + 1023) as u64) << 52);
        return ((y.to_bits() >> 52) & 0x7ff) as i32 - 1022 - 54;
    }
    e - 1022
}

/// `ldexp(1.0, k)` for the normal range.
fn pow2(k: i32) -> f64 {
    let k = k.clamp(-1022, 1023);
    f64::from_bits(((k + 1023) as u64) << 52)
}

/// `create_schur`.
fn create_schur(mut d0: f64, mut f0: f64, mut d1: f64) -> (f64, f64) {
    let mut apq = 2.0 * d0 * f0;
    if d0 == 0.0 || f0 == 0.0 {
        return (1.0, 0.0);
    }
    let out = |v: f64| v.abs() < SQRT_DBL_MIN || v.abs() > SQRT_DBL_MAX;
    if out(d0) || out(f0) || out(d1) {
        let scale = pow2(-(frexp_exp(d0) + frexp_exp(f0)) / 4);
        d0 *= scale;
        f0 *= scale;
        d1 *= scale;
        apq = 2.0 * d0 * f0;
    }
    if apq != 0.0 {
        let tau = (f0 * f0 + (d1 + d0) * (d1 - d0)) / apq;
        let t = if tau >= 0.0 { 1.0 / (tau + 1.0f64.hypot(tau)) } else { -1.0 / (-tau + 1.0f64.hypot(tau)) };
        let c = 1.0 / 1.0f64.hypot(t);
        (c, t * c)
    } else {
        (1.0, 0.0)
    }
}

/// `svd2`: 2x2 block. `u` and `v` are the full matrices, the block starts at column `off`.
fn svd2(d: &mut [f64], f: &mut [f64], u: &mut Matrix, v: &mut Matrix, off: usize) {
    let (d0, f0, d1) = (d[0], f[0], d[1]);
    if d0 == 0.0 {
        let (c, s) = givens(f0, d1);
        d[0] = c * f0 - s * d1;
        f[0] = s * f0 + c * d1;
        d[1] = 0.0;
        rotate_cols(u, off, 0, 1, c, s);
        v.swap_columns(off, off + 1);
    } else if d1 == 0.0 {
        let (c, s) = givens(d0, f0);
        d[0] = d0 * c - f0 * s;
        f[0] = 0.0;
        rotate_cols(v, off, 0, 1, c, s);
    } else {
        let (c, s) = create_schur(d0, f0, d1);
        let mut a11 = c * d0 - s * f0;
        let mut a21 = -s * d1;
        let mut a12 = s * d0 + c * f0;
        let mut a22 = c * d1;
        rotate_cols(v, off, 0, 1, c, s);
        if a11.hypot(a21) < a12.hypot(a22) {
            std::mem::swap(&mut a11, &mut a12);
            std::mem::swap(&mut a21, &mut a22);
            v.swap_columns(off, off + 1);
        }
        let (c, s) = givens(a11, a21);
        d[0] = c * a11 - s * a21;
        f[0] = c * a12 - s * a22;
        d[1] = s * a12 + c * a22;
        rotate_cols(u, off, 0, 1, c, s);
    }
}

/// `chase_out_intermediate_zero`.
fn chase_out_intermediate_zero(d: &mut [f64], f: &mut [f64], u: &mut Matrix, off: usize, k0: usize) {
    let n = d.len();
    let mut x = f[k0];
    let mut y = d[k0 + 1];
    for k in k0..n - 1 {
        let (c, s) = givens(y, -x);
        let cols = u.cols;
        for i in 0..u.rows {
            let ip = i * cols + off + k0;
            let iq = i * cols + off + k + 1;
            let (up, uq) = (u.data[ip], u.data[iq]);
            u.data[ip] = c * up - s * uq;
            u.data[iq] = s * up + c * uq;
        }
        d[k + 1] = s * x + c * y;
        if k == k0 {
            f[k] = c * x - s * y;
        }
        if k + 2 < n {
            let z = f[k + 1];
            f[k + 1] = c * z;
            x = -s * z;
            y = d[k + 2];
        }
    }
}

/// `chase_out_trailing_zero`.
fn chase_out_trailing_zero(d: &mut [f64], f: &mut [f64], v: &mut Matrix, off: usize) {
    let n = d.len();
    let mut x = d[n - 2];
    let mut y = f[n - 2];
    for k in (0..n - 1).rev() {
        let (c, s) = givens(x, y);
        let cols = v.cols;
        for i in 0..v.rows {
            let ip = i * cols + off + k;
            let iq = i * cols + off + n - 1;
            let (vp, vq) = (v.data[ip], v.data[iq]);
            v.data[ip] = c * vp - s * vq;
            v.data[iq] = s * vp + c * vq;
        }
        d[k] = c * x - s * y;
        if k == n - 2 {
            f[k] = s * x + c * y;
        }
        if k > 0 {
            let z = f[k - 1];
            f[k - 1] = c * z;
            x = d[k - 1];
            y = s * z;
        }
    }
}

/// `qrstep`: one implicit-shift QR sweep on the bidiagonal block.
fn qrstep(d: &mut [f64], f: &mut [f64], u: &mut Matrix, v: &mut Matrix, off: usize) {
    let n = d.len();
    if n == 1 {
        return;
    }
    if n == 2 {
        svd2(d, f, u, v, off);
        return;
    }
    for i in 0..n - 1 {
        if d[i] == 0.0 {
            chase_out_intermediate_zero(d, f, u, off, i);
            return;
        }
    }
    if d[n - 1] == 0.0 {
        chase_out_trailing_zero(d, f, v, off);
        return;
    }
    let (d0, f0, d1) = (d[0], f[0], d[1]);
    let mu = trailing_eigenvalue(d, f);
    let mut y = d0 * d0 - mu;
    let mut z = d0 * f0;
    let mut bk = 0.0f64;
    let mut ap = d0;
    let mut bp = f0;
    let mut aq = d1;
    let mut ak;
    let mut zk;
    for k in 0..n - 1 {
        let (c, s) = givens(y, z);
        rotate_cols(v, off, k, k + 1, c, s);
        {
            let bk1 = c * bk - s * z;
            let ap1 = c * ap - s * bp;
            let bp1 = s * ap + c * bp;
            let zp1 = -s * aq;
            let aq1 = c * aq;
            if k > 0 {
                f[k - 1] = bk1;
            }
            ak = ap1;
            bk = bp1;
            zk = zp1;
            ap = aq1;
            bp = if k < n - 2 { f[k + 1] } else { 0.0 };
            y = ak;
            z = zk;
        }
        let (c, s) = givens(y, z);
        rotate_cols(u, off, k, k + 1, c, s);
        {
            let ak1 = c * ak - s * zk;
            let bk1 = c * bk - s * ap;
            let zk1 = -s * bp;
            let ap1 = s * bk + c * ap;
            let bp1 = c * bp;
            d[k] = ak1;
            bk = bk1;
            zk = zk1;
            ap = ap1;
            bp = bp1;
            aq = if k < n - 2 { d[k + 2] } else { 0.0 };
            y = bk;
            z = zk;
        }
    }
    f[n - 2] = bk;
    d[n - 1] = ap;
}

/// `gsl_linalg_bidiag_decomp` (GSL 2.7: `householder_left` / `householder_right` with
/// Level 2 BLAS).
fn bidiag_decomp(a: &mut Matrix, tau_u: &mut [f64], tau_v: &mut [f64]) {
    let (m, n) = (a.rows, a.cols);
    let mut tmp = vec![0.0f64; m];
    for j in 0..n {
        let tau_j = transform_col(a, j, j, m - j);
        if j + 1 < n {
            let mut v = col_copy(a, j, j, m - j);
            v[0] = 1.0;
            let mut work = vec![0.0f64; n - j - 1];
            left(tau_j, &v, a, Block::new(j, j + 1, m - j, n - j - 1), &mut work);
        }
        tau_u[j] = tau_j;
        if j + 1 < n {
            let tau_r = transform_row(a, j, j + 1, n - j - 1);
            if j + 1 < m {
                let v = row_copy(a, j, j + 1, n - j - 1);
                right(tau_r, &v, a, Block::new(j + 1, j + 1, m - j - 1, n - j - 1), &mut tmp[..m - j - 1]);
            }
            tau_v[j] = tau_r;
        }
    }
}

/// `gsl_linalg_bidiag_unpack2`: `U` overwrites `A`, the diagonal and superdiagonal go to
/// `tau_u` and `tau_v`.
fn bidiag_unpack2(a: &mut Matrix, tau_u: &mut [f64], tau_v: &mut [f64], v: &mut Matrix) {
    let (m, n) = (a.rows, a.cols);
    *v = Matrix::identity(n);
    for i in (0..n - 1).rev() {
        let h = row_copy(a, i, i + 1, n - (i + 1));
        let ti = tau_v[i];
        hm(ti, &h, v, Block::new(i + 1, i + 1, n - (i + 1), n - (i + 1)));
    }
    for (i, t) in tau_v.iter_mut().enumerate().take(n - 1) {
        *t = a.get(i, i + 1);
    }
    for j in (0..n).rev() {
        let tj = tau_u[j];
        let ajj = a.get(j, j);
        tau_u[j] = ajj;
        hm1(tj, a, Block::new(j, j, m - j, n - j));
    }
}

/// `gsl_linalg_SV_decomp` (Golub-Reinsch): `A = U S V^T`, `U` overwrites `A`.
pub fn sv_decomp(a: &mut Matrix, v: &mut Matrix, s: &mut [f64]) -> Result<(), GslError> {
    let (m, n) = (a.rows, a.cols);
    if m < n || v.rows != n || v.cols != n || s.len() != n {
        return Err(GslError::BadLength);
    }
    if n == 1 {
        let norm = dnrm2(&a.data, 0, m, a.cols);
        s[0] = norm;
        v.set(0, 0, 1.0);
        if norm != 0.0 {
            let cols = a.cols;
            dscal(1.0 / norm, &mut a.data, 0, m, cols);
        }
        return Ok(());
    }
    let k = m.min(n);
    let mut f = vec![0.0f64; k - 1];
    bidiag_decomp(a, s, &mut f);
    bidiag_unpack2(a, s, &mut f, v);
    chop_small_elements(s, &mut f);
    let mut b = n - 1;
    let mut iter = 0usize;
    while b > 0 {
        let fbm1 = f[b - 1];
        if fbm1 == 0.0 || fbm1.is_nan() {
            b -= 1;
            continue;
        }
        let mut lo = b - 1;
        while lo > 0 {
            let fam1 = f[lo - 1];
            if fam1 == 0.0 || fam1.is_nan() {
                break;
            }
            lo -= 1;
        }
        iter += 1;
        if iter > 100 * n {
            return Err(GslError::MaxIter);
        }
        let n_block = b - lo + 1;
        let mut norm = 0.0f64;
        for &si in &s[lo..lo + n_block] {
            if si.abs() > norm {
                norm = si.abs();
            }
        }
        for &fi in &f[lo..lo + n_block - 1] {
            if fi.abs() > norm {
                norm = fi.abs();
            }
        }
        let mut scale = 1.0f64;
        let mut rescale = false;
        if norm > SQRT_DBL_MAX {
            scale = norm / SQRT_DBL_MAX;
            rescale = true;
        } else if norm < SQRT_DBL_MIN && norm > 0.0 {
            scale = norm / SQRT_DBL_MIN;
            rescale = true;
        }
        if rescale {
            s[lo..lo + n_block].iter_mut().for_each(|x| *x *= 1.0 / scale);
            f[lo..lo + n_block - 1].iter_mut().for_each(|x| *x *= 1.0 / scale);
        }
        qrstep(&mut s[lo..lo + n_block], &mut f[lo..lo + n_block - 1], a, v, lo);
        chop_small_elements(&s[lo..lo + n_block], &mut f[lo..lo + n_block - 1]);
        if rescale {
            s[lo..lo + n_block].iter_mut().for_each(|x| *x *= scale);
            f[lo..lo + n_block - 1].iter_mut().for_each(|x| *x *= scale);
        }
    }
    for j in 0..k {
        if s[j] < 0.0 {
            for i in 0..n {
                let vij = v.get(i, j);
                v.set(i, j, -vij);
            }
            s[j] = -s[j];
        }
    }
    for i in 0..k {
        let mut s_max = s[i];
        let mut i_max = i;
        for (j, &sj) in s.iter().enumerate().take(k).skip(i + 1) {
            if sj > s_max {
                s_max = sj;
                i_max = j;
            }
        }
        if i_max != i {
            s.swap(i, i_max);
            a.swap_columns(i, i_max);
            v.swap_columns(i, i_max);
        }
    }
    Ok(())
}

/// `gsl_linalg_SV_decomp_mod`: QR first (`M >> N`), then Golub-Reinsch on `R`. `U`
/// overwrites `A` (`M x N`); `x` is the `N x N` workspace.
pub fn sv_decomp_mod(a: &mut Matrix, x: &mut Matrix, v: &mut Matrix, s: &mut [f64]) -> Result<(), GslError> {
    let (m, n) = (a.rows, a.cols);
    if m < n || v.rows != n || v.cols != n || s.len() != n || x.rows != n || x.cols != n {
        return Err(GslError::BadLength);
    }
    if n == 1 {
        let norm = dnrm2(&a.data, 0, m, a.cols);
        s[0] = norm;
        v.set(0, 0, 1.0);
        if norm != 0.0 {
            let cols = a.cols;
            dscal(1.0 / norm, &mut a.data, 0, m, cols);
        }
        return Ok(());
    }
    for i in 0..n {
        let tau_i = transform_col(a, i, i, m - i);
        if i + 1 < n {
            let vcol = col_copy(a, i, i, m - i);
            hm(tau_i, &vcol, a, Block::new(i, i + 1, m - i, n - (i + 1)));
        }
        s[i] = tau_i;
    }
    for i in 0..n {
        for j in 0..i {
            x.set(i, j, 0.0);
        }
        x.set(i, i, a.get(i, i));
        for j in i + 1..n {
            x.set(i, j, a.get(i, j));
        }
    }
    for j in (0..n).rev() {
        let tj = s[j];
        hm1(tj, a, Block::new(j, j, m - j, n - j));
    }
    sv_decomp(x, v, s)?;
    let mut sum = vec![0.0f64; n];
    for i in 0..m {
        sum.iter_mut().for_each(|v| *v = 0.0);
        for j in 0..n {
            let lij = a.get(i, j);
            daxpy(lij, &x.data[j * n..(j + 1) * n], &mut sum);
        }
        a.data[i * n..(i + 1) * n].copy_from_slice(&sum);
    }
    Ok(())
}
