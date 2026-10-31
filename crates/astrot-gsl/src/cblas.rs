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

//! GSL reference CBLAS (`libgslcblas`), row-major paths, double precision.
//!
//! Strided vectors are `(slice, start, n, inc)`; matrices are [`Matrix`] blocks with the
//! parent's row stride as `lda`.

use crate::{Block, Matrix};

/// `cblas_dnrm2` (`source_nrm2_r.h`): scaled sum of squares.
pub fn dnrm2(x: &[f64], start: usize, n: usize, inc: usize) -> f64 {
    if n == 0 || inc == 0 {
        return 0.0;
    }
    if n == 1 {
        return x[start].abs();
    }
    let mut scale = 0.0f64;
    let mut ssq = 1.0f64;
    let mut ix = start;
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

/// `cblas_dasum`: sum of absolute values.
pub fn dasum(x: &[f64], start: usize, n: usize, inc: usize) -> f64 {
    let mut r = 0.0f64;
    if inc == 0 {
        return 0.0;
    }
    let mut ix = start;
    for _ in 0..n {
        r += x[ix].abs();
        ix += inc;
    }
    r
}

/// `cblas_ddot`.
pub fn ddot(x: &[f64], xs: usize, incx: usize, y: &[f64], ys: usize, incy: usize, n: usize) -> f64 {
    let mut r = 0.0f64;
    let (mut ix, mut iy) = (xs, ys);
    for _ in 0..n {
        r += x[ix] * y[iy];
        ix += incx;
        iy += incy;
    }
    r
}

/// `cblas_dscal`.
pub fn dscal(alpha: f64, x: &mut [f64], start: usize, n: usize, inc: usize) {
    if inc == 0 {
        return;
    }
    let mut ix = start;
    for _ in 0..n {
        x[ix] *= alpha;
        ix += inc;
    }
}

/// `cblas_daxpy` with unit strides: `y += alpha x` (no-op when `alpha == 0`).
pub fn daxpy(alpha: f64, x: &[f64], y: &mut [f64]) {
    if alpha == 0.0 {
        return;
    }
    for (yi, &xi) in y.iter_mut().zip(x) {
        *yi += alpha * xi;
    }
}

/// `cblas_idamax`: first index of the largest absolute value.
pub fn idamax(x: &[f64], start: usize, n: usize, inc: usize) -> usize {
    let mut max = 0.0f64;
    let mut result = 0usize;
    if inc == 0 {
        return 0;
    }
    let mut ix = start;
    for i in 0..n {
        let a = x[ix].abs();
        if a > max {
            max = a;
            result = i;
        }
        ix += inc;
    }
    result
}

/// Shared `beta` handling of `cblas_dgemv`. Returns false when nothing more is to be done.
fn gemv_prologue(alpha: f64, beta: f64, m: usize, n: usize, y: &mut [f64]) -> bool {
    if m == 0 || n == 0 {
        return false;
    }
    if alpha == 0.0 && beta == 1.0 {
        return false;
    }
    if beta == 0.0 {
        y.iter_mut().for_each(|v| *v = 0.0);
    } else if beta != 1.0 {
        y.iter_mut().for_each(|v| *v *= beta);
    }
    alpha != 0.0
}

/// `cblas_dgemv(RowMajor, NoTrans)` on block `b` of `a`: `y = alpha A x + beta y`
/// (`y` has `b.m` elements, `x` has `b.n`).
pub fn dgemv_notrans(alpha: f64, a: &Matrix, b: Block, x: &[f64], beta: f64, y: &mut [f64]) {
    if !gemv_prologue(alpha, beta, b.m, b.n, &mut y[..b.m]) {
        return;
    }
    let lda = a.cols;
    for (i, yi) in y.iter_mut().enumerate().take(b.m) {
        let mut temp = 0.0f64;
        let row = (b.r0 + i) * lda + b.c0;
        for (j, &xj) in x.iter().enumerate().take(b.n) {
            temp += xj * a.data[row + j];
        }
        *yi += alpha * temp;
    }
}

/// `cblas_dgemv(RowMajor, Trans)` on block `b` of `a`: `y = alpha A^T x + beta y`
/// (`y` has `b.n` elements, `x` has `b.m`).
pub fn dgemv_trans(alpha: f64, a: &Matrix, b: Block, x: &[f64], beta: f64, y: &mut [f64]) {
    if !gemv_prologue(alpha, beta, b.m, b.n, &mut y[..b.n]) {
        return;
    }
    let lda = a.cols;
    for (j, &xj) in x.iter().enumerate().take(b.m) {
        let temp = alpha * xj;
        if temp != 0.0 {
            let row = (b.r0 + j) * lda + b.c0;
            for (i, yi) in y.iter_mut().enumerate().take(b.n) {
                *yi += temp * a.data[row + i];
            }
        }
    }
}

/// `cblas_dger(RowMajor)`: `A += alpha x y^T` on block `b` (`x` has `b.m`, `y` has `b.n`).
pub fn dger(alpha: f64, x: &[f64], y: &[f64], a: &mut Matrix, b: Block) {
    let lda = a.cols;
    for (i, &xi) in x.iter().enumerate().take(b.m) {
        let tmp = alpha * xi;
        let row = (b.r0 + i) * lda + b.c0;
        for (j, &yj) in y.iter().enumerate().take(b.n) {
            a.data[row + j] += yj * tmp;
        }
    }
}

/// `cblas_dtrsv(RowMajor, Lower, NoTrans, Unit)`: forward substitution, `x := L^-1 x`.
pub fn dtrsv_lower_unit(a: &Matrix, x: &mut [f64]) {
    let n = a.rows;
    let lda = a.cols;
    for i in 1..n {
        let mut tmp = x[i];
        for j in 0..i {
            tmp -= a.data[lda * i + j] * x[j];
        }
        x[i] = tmp;
    }
}

/// `cblas_dtrsv(RowMajor, Upper, NoTrans, NonUnit)`: back substitution, `x := U^-1 x`.
pub fn dtrsv_upper_nonunit(a: &Matrix, x: &mut [f64]) {
    let n = a.rows;
    if n == 0 {
        return;
    }
    let lda = a.cols;
    x[n - 1] /= a.data[lda * (n - 1) + (n - 1)];
    for i in (0..n - 1).rev() {
        let mut tmp = x[i];
        for j in i + 1..n {
            tmp -= a.data[lda * i + j] * x[j];
        }
        x[i] = tmp / a.data[lda * i + i];
    }
}

/// `cblas_dtrsm(RowMajor, Left, Lower, NoTrans, Unit)` with `alpha = 1`, the triangle in
/// block `ta` and the right-hand sides in block `tb` of the same matrix (disjoint blocks).
pub fn dtrsm_left_lower_unit(a: &mut Matrix, ta: Block, tb: Block) {
    let lda = a.cols;
    let (n1, n2) = (tb.m, tb.n);
    for i in 0..n1 {
        for k in i + 1..n1 {
            let aki = a.data[(ta.r0 + k) * lda + ta.c0 + i];
            for j in 0..n2 {
                let bij = a.data[(tb.r0 + i) * lda + tb.c0 + j];
                a.data[(tb.r0 + k) * lda + tb.c0 + j] -= aki * bij;
            }
        }
    }
}

/// `cblas_dgemm(RowMajor, NoTrans, NoTrans)` with `beta = 1`: `C += alpha F G` for blocks of
/// the same matrix (`F` is `c.m x k`, `G` is `k x c.n`; `C` disjoint from both).
pub fn dgemm_nn_acc(alpha: f64, a: &mut Matrix, f: Block, g: Block, c: Block) {
    if alpha == 0.0 {
        return;
    }
    let lda = a.cols;
    let k_dim = f.n;
    for k in 0..k_dim {
        for i in 0..c.m {
            let temp = alpha * a.data[(f.r0 + i) * lda + f.c0 + k];
            if temp != 0.0 {
                for j in 0..c.n {
                    let gkj = a.data[(g.r0 + k) * lda + g.c0 + j];
                    a.data[(c.r0 + i) * lda + c.c0 + j] += temp * gkj;
                }
            }
        }
    }
}

/// `cblas_dswap` of two rows of a block.
pub fn swap_rows(a: &mut Matrix, b: Block, r1: usize, r2: usize) {
    if r1 == r2 {
        return;
    }
    let lda = a.cols;
    for j in 0..b.n {
        a.data.swap((b.r0 + r1) * lda + b.c0 + j, (b.r0 + r2) * lda + b.c0 + j);
    }
}
