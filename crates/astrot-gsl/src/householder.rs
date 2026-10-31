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

//! Householder reflections (`linalg/householder.c`, built without `USE_BLAS`).
//!
//! Householder vectors are passed as copies (`v[0]` is implicitly 1 where GSL says so); in GSL
//! they alias a row or column of the matrix outside the transformed block, so reading a copy
//! is equivalent.

use crate::cblas::{dgemv_notrans, dgemv_trans, dger, dnrm2, dscal};
use crate::{Block, DBL_EPSILON, DBL_MIN, Matrix};

/// `gsl_linalg_householder_transform` on the strided vector `(x, start, n, inc)`: replaces it
/// with the Householder vector and returns tau.
pub fn transform(x: &mut [f64], start: usize, n: usize, inc: usize) -> f64 {
    if n == 1 {
        return 0.0;
    }
    let xnorm = dnrm2(x, start + inc, n - 1, inc);
    if xnorm == 0.0 {
        return 0.0;
    }
    let alpha = x[start];
    let sign = if alpha >= 0.0 { 1.0 } else { -1.0 };
    let beta = -sign * alpha.hypot(xnorm);
    let tau = (beta - alpha) / beta;
    let s = alpha - beta;
    if s.abs() > DBL_MIN {
        dscal(1.0 / s, x, start + inc, n - 1, inc);
    } else {
        dscal(DBL_EPSILON / s, x, start + inc, n - 1, inc);
        dscal(1.0 / DBL_EPSILON, x, start + inc, n - 1, inc);
    }
    x[start] = beta;
    tau
}

/// `householder_transform` on column `col` of `a`, rows `r0..r0 + n`.
pub fn transform_col(a: &mut Matrix, col: usize, r0: usize, n: usize) -> f64 {
    let cols = a.cols;
    transform(&mut a.data, r0 * cols + col, n, cols)
}

/// `householder_transform` on row `row` of `a`, columns `c0..c0 + n`.
pub fn transform_row(a: &mut Matrix, row: usize, c0: usize, n: usize) -> f64 {
    let cols = a.cols;
    transform(&mut a.data, row * cols + c0, n, 1)
}

/// Copy of `n` elements of column `col` of `a` from row `r0`.
pub fn col_copy(a: &Matrix, col: usize, r0: usize, n: usize) -> Vec<f64> {
    (0..n).map(|i| a.get(r0 + i, col)).collect()
}

/// Copy of `n` elements of row `row` of `a` from column `c0`.
pub fn row_copy(a: &Matrix, row: usize, c0: usize, n: usize) -> Vec<f64> {
    a.data[row * a.cols + c0..row * a.cols + c0 + n].to_vec()
}

/// `gsl_linalg_householder_hm`: `A = (I - tau v v^T) A` on block `b` (`v[0]` taken as 1).
pub fn hm(tau: f64, v: &[f64], a: &mut Matrix, b: Block) {
    if tau == 0.0 {
        return;
    }
    let lda = a.cols;
    for j in 0..b.n {
        let c = b.c0 + j;
        let mut wj = a.data[b.r0 * lda + c];
        for (i, &vi) in v.iter().enumerate().take(b.m).skip(1) {
            wj += a.data[(b.r0 + i) * lda + c] * vi;
        }
        let a0j = a.data[b.r0 * lda + c];
        a.data[b.r0 * lda + c] = a0j - tau * wj;
        for (i, &vi) in v.iter().enumerate().take(b.m).skip(1) {
            let aij = a.data[(b.r0 + i) * lda + c];
            a.data[(b.r0 + i) * lda + c] = aij - tau * vi * wj;
        }
    }
}

/// `gsl_linalg_householder_hm1`: accumulates the transformation stored in the first column of
/// block `b` into an identity-initialised block.
pub fn hm1(tau: f64, a: &mut Matrix, b: Block) {
    let lda = a.cols;
    let at = |i: usize, j: usize| (b.r0 + i) * lda + b.c0 + j;
    if tau == 0.0 {
        a.data[at(0, 0)] = 1.0;
        for j in 1..b.n {
            a.data[at(0, j)] = 0.0;
        }
        for i in 1..b.m {
            a.data[at(i, 0)] = 0.0;
        }
        return;
    }
    for j in 1..b.n {
        let mut wj = 0.0f64;
        for i in 1..b.m {
            let vi = a.data[at(i, 0)];
            wj += a.data[at(i, j)] * vi;
        }
        a.data[at(0, j)] = -tau * wj;
        for i in 1..b.m {
            let vi = a.data[at(i, 0)];
            let aij = a.data[at(i, j)];
            a.data[at(i, j)] = aij - tau * vi * wj;
        }
    }
    for i in 1..b.m {
        let vi = a.data[at(i, 0)];
        a.data[at(i, 0)] = -tau * vi;
    }
    a.data[at(0, 0)] = 1.0 - tau;
}

/// `gsl_linalg_householder_left`: `A = (I - tau v v^T) A` with `work := A^T v` (`v[0]` as
/// stored, the caller sets it to 1).
pub fn left(tau: f64, v: &[f64], a: &mut Matrix, b: Block, work: &mut [f64]) {
    if tau == 0.0 {
        return;
    }
    dgemv_trans(1.0, a, b, v, 0.0, work);
    dger(-tau, v, &work[..b.n], a, b);
}

/// `gsl_linalg_householder_right`: `A = A (I - tau v v^T)` with `work := A v` (`v[0]` is
/// replaced by 1 for the computation).
pub fn right(tau: f64, v: &[f64], a: &mut Matrix, b: Block, work: &mut [f64]) {
    if tau == 0.0 {
        return;
    }
    let mut v1 = v.to_vec();
    v1[0] = 1.0;
    dgemv_notrans(1.0, a, b, &v1, 0.0, work);
    dger(-tau, &work[..b.m], &v1, a, b);
}
