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
//
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

#![allow(clippy::needless_range_loop)]
// The unit tests may assert directly, and compare full precision reference values written out
// in full: a test that cannot fail loudly is not a test.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::excessive_precision,
        clippy::approx_constant
    )
)]

pub mod akima;
pub mod cblas;
pub mod householder;
pub mod lu;
pub mod multifit;
pub mod svd;

/// `GSL_DBL_EPSILON`.
pub const DBL_EPSILON: f64 = 2.220_446_049_250_313e-16;
/// `GSL_DBL_MIN`.
pub const DBL_MIN: f64 = 2.225_073_858_507_201_4e-308;
/// `GSL_SQRT_DBL_MIN`.
pub const SQRT_DBL_MIN: f64 = 1.491_668_146_240_041_3e-154;
/// `GSL_SQRT_DBL_MAX`.
pub const SQRT_DBL_MAX: f64 = 1.340_780_792_994_259_6e154;

/// Errors reported by the GSL routines (`GSL_ERROR` codes used by the ported functions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GslError {
    /// `GSL_EBADLEN`: inconsistent dimensions.
    BadLength,
    /// `GSL_EMAXITER`: the SVD did not converge in `100 N` sweeps.
    MaxIter,
    /// `GSL_EDOM`: singular matrix in `LU_solve`.
    Singular,
    /// `GSL_EINVAL`: the abscissae of an interpolation are not strictly increasing.
    NotIncreasing,
}

impl std::fmt::Display for GslError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            GslError::BadLength => "matrix size mismatch",
            GslError::MaxIter => "SVD decomposition failed to converge",
            GslError::Singular => "matrix is singular",
            GslError::NotIncreasing => "interpolation abscissae are not strictly increasing",
        })
    }
}

impl std::error::Error for GslError {}

/// Dense row-major matrix (`gsl_matrix` with `tda == size2`).
#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    pub rows: usize,
    pub cols: usize,
    pub data: Vec<f64>,
}

impl Matrix {
    /// `gsl_matrix_calloc`.
    pub fn zeros(rows: usize, cols: usize) -> Self {
        Matrix { rows, cols, data: vec![0.0; rows * cols] }
    }

    /// `gsl_matrix_set_identity` on a new matrix.
    pub fn identity(n: usize) -> Self {
        let mut m = Matrix::zeros(n, n);
        for i in 0..n {
            m.data[i * n + i] = 1.0;
        }
        m
    }

    #[inline]
    pub fn get(&self, i: usize, j: usize) -> f64 {
        self.data[i * self.cols + j]
    }

    #[inline]
    pub fn set(&mut self, i: usize, j: usize, v: f64) {
        self.data[i * self.cols + j] = v;
    }

    /// `gsl_matrix_swap_columns`.
    pub fn swap_columns(&mut self, a: usize, b: usize) {
        if a == b {
            return;
        }
        for i in 0..self.rows {
            self.data.swap(i * self.cols + a, i * self.cols + b);
        }
    }
}

/// A rectangular block of a [`Matrix`] (`gsl_matrix_submatrix`): first row and column, size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub r0: usize,
    pub c0: usize,
    pub m: usize,
    pub n: usize,
}

impl Block {
    pub const fn new(r0: usize, c0: usize, m: usize, n: usize) -> Self {
        Block { r0, c0, m, n }
    }

    /// Whole matrix.
    pub const fn all(a: &Matrix) -> Self {
        Block { r0: 0, c0: 0, m: a.rows, n: a.cols }
    }

    /// Sub-block relative to this block.
    pub const fn sub(&self, r: usize, c: usize, m: usize, n: usize) -> Self {
        Block { r0: self.r0 + r, c0: self.c0 + c, m, n }
    }
}
