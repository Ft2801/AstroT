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

//! LU decomposition with partial pivoting (`linalg/lu.c`, GSL 2.7 recursive Level 3 variant)
//! and the triangular solves of `gsl_linalg_LU_solve`.

use crate::cblas::{dgemm_nn_acc, dger, dscal, dtrsm_left_lower_unit, dtrsv_lower_unit, dtrsv_upper_nonunit, idamax, swap_rows};
use crate::{Block, DBL_MIN, GslError, Matrix};

/// `CROSSOVER_LU`.
const CROSSOVER_LU: usize = 24;

/// `GSL_LINALG_SPLIT`.
fn split(n: usize) -> usize {
    if n >= 16 { ((n + 8) / 16) * 8 } else { n / 2 }
}

/// A factorised matrix: `P A = L U` (`L` unit lower, `U` upper, both stored in `lu`).
#[derive(Debug, Clone)]
pub struct Lu {
    pub lu: Matrix,
    /// `gsl_permutation`: `perm[i]` is the original row of row `i`.
    pub perm: Vec<usize>,
    pub signum: i32,
}

/// `LU_decomp_L2`: unblocked right-looking factorisation of block `b`.
fn decomp_l2(a: &mut Matrix, b: Block, ipiv: &mut [usize]) {
    let (m, n) = (b.m, b.n);
    let min = m.min(n);
    let lda = a.cols;
    for j in 0..min {
        let j_pivot = j + idamax(&a.data, (b.r0 + j) * lda + b.c0 + j, m - j, lda);
        ipiv[j] = j_pivot;
        if j_pivot != j {
            swap_rows(a, b, j, j_pivot);
        }
        if j + 1 < m {
            let ajj = a.data[(b.r0 + j) * lda + b.c0 + j];
            if ajj.abs() >= DBL_MIN {
                dscal(1.0 / ajj, &mut a.data, (b.r0 + j + 1) * lda + b.c0 + j, m - j - 1, lda);
            } else {
                for i in 1..m - j {
                    a.data[(b.r0 + j + i) * lda + b.c0 + j] /= ajj;
                }
            }
        }
        if j + 1 < min {
            let v1: Vec<f64> = (0..m - j - 1).map(|i| a.data[(b.r0 + j + 1 + i) * lda + b.c0 + j]).collect();
            let start = (b.r0 + j) * lda + b.c0 + j + 1;
            let v2: Vec<f64> = a.data[start..start + n - j - 1].to_vec();
            dger(-1.0, &v1, &v2, a, b.sub(j + 1, j + 1, m - j - 1, n - j - 1));
        }
    }
}

/// `apply_pivots`: row swaps `i <-> ipiv[i]` within block `b`.
fn apply_pivots(a: &mut Matrix, b: Block, ipiv: &[usize]) {
    for (i, &pi) in ipiv.iter().enumerate() {
        if i != pi {
            swap_rows(a, b, i, pi);
        }
    }
}

/// `LU_decomp_L3`: recursive factorisation (ReLAPACK DGETRF), Level 2 below 25 columns.
fn decomp_l3(a: &mut Matrix, b: Block, ipiv: &mut [usize]) {
    let (m, n) = (b.m, b.n);
    if n <= CROSSOVER_LU {
        decomp_l2(a, b, ipiv);
        return;
    }
    let n1 = split(n);
    let n2 = n - n1;
    let m2 = m - n1;
    let a11 = b.sub(0, 0, n1, n1);
    let a12 = b.sub(0, n1, n1, n2);
    let a21 = b.sub(n1, 0, m2, n1);
    let a22 = b.sub(n1, n1, m2, n2);
    let al = b.sub(0, 0, m, n1);
    let ar = b.sub(0, n1, m, n2);
    let (ip1, ip2) = ipiv.split_at_mut(n1);
    decomp_l3(a, al, ip1);
    apply_pivots(a, ar, ip1);
    dtrsm_left_lower_unit(a, a11, a12);
    dgemm_nn_acc(-1.0, a, a21, a12, a22);
    decomp_l3(a, a22, ip2);
    apply_pivots(a, a21, ip2);
    for p in ip2.iter_mut() {
        *p += n1;
    }
}

/// `gsl_linalg_LU_decomp` of a square matrix.
pub fn decomp(mut a: Matrix) -> Lu {
    let (m, n) = (a.rows, a.cols);
    let min = m.min(n);
    let mut ipiv = vec![0usize; min];
    decomp_l3(&mut a, Block::new(0, 0, m, min), &mut ipiv);
    let mut perm: Vec<usize> = (0..m).collect();
    let mut signum = 1;
    for (i, &pivi) in ipiv.iter().enumerate() {
        if perm[pivi] != perm[i] {
            perm.swap(pivi, i);
            signum = -signum;
        }
    }
    Lu { lu: a, perm, signum }
}

/// `gsl_linalg_LU_solve`: `x` with `A x = b` (fails on a zero pivot, like GSL's `singular`).
pub fn solve(lu: &Lu, b: &[f64]) -> Result<Vec<f64>, GslError> {
    let n = lu.lu.rows;
    if lu.lu.cols != n || b.len() != n || lu.perm.len() != n {
        return Err(GslError::BadLength);
    }
    if (0..n).any(|i| lu.lu.get(i, i) == 0.0) {
        return Err(GslError::Singular);
    }
    // gsl_permute_vector: x'[i] = x[perm[i]]
    let mut x: Vec<f64> = lu.perm.iter().map(|&p| b[p]).collect();
    dtrsv_lower_unit(&lu.lu, &mut x);
    dtrsv_upper_nonunit(&lu.lu, &mut x);
    Ok(x)
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn split_matches_the_gsl_macro() {
        for n in 0..300usize {
            let gsl = if n >= 16 { ((n + 8) / 16) * 8 } else { n / 2 };
            assert_eq!(split(n), gsl, "n = {n}");
        }
    }
}
