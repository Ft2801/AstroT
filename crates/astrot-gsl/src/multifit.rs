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

use crate::cblas::{dgemv_notrans, dgemv_trans, dscal};
use crate::svd::{balance_columns, sv_decomp_mod};
use crate::{Block, DBL_EPSILON, GslError, Matrix};

/// `gsl_multifit_wlinear(X, w, y)`: the coefficients `c` minimising `|| sqrt(W) (y - X c) ||`,
/// through `gsl_multifit_wlinear_tsvd` with `tol = GSL_DBL_EPSILON`: rows scaled by
/// `sqrt(w)` (negative weights as 0), columns balanced, SVD by `SV_decomp_mod`, singular
/// values below `tol * s0` dropped, balancing undone. Only `c` is returned (the engine ignores the
/// covariance and chi-square).
pub fn wlinear(x: &Matrix, w: &[f64], y: &[f64]) -> Result<Vec<f64>, GslError> {
    let (n, p) = (x.rows, x.cols);
    if y.len() != n || w.len() != n {
        return Err(GslError::BadLength);
    }
    // gsl_multifit_linear_applyW
    let mut a = x.clone();
    let mut b = y.to_vec();
    for i in 0..n {
        let wi = if w[i] < 0.0 { 0.0 } else { w[i] };
        let swi = wi.sqrt();
        dscal(swi, &mut a.data, i * p, p, 1);
        b[i] *= swi;
    }
    // multifit_linear_svd with balancing
    let mut d = vec![1.0f64; p];
    balance_columns(&mut a, &mut d);
    let mut qsi = Matrix::zeros(p, p);
    let mut q = Matrix::zeros(p, p);
    let mut s = vec![0.0f64; p];
    sv_decomp_mod(&mut a, &mut qsi, &mut q, &mut s)?;
    // multifit_linear_solve with lambda = 0
    let mut xt = vec![0.0f64; p];
    dgemv_trans(1.0, &a, Block::all(&a), &b, 0.0, &mut xt);
    let mut qsi = q.clone();
    let s0 = s[0];
    for (j, &sj) in s.iter().enumerate() {
        let alpha = if sj <= DBL_EPSILON * s0 { 0.0 } else { 1.0 / sj };
        dscal(alpha, &mut qsi.data, j, p, p);
    }
    let mut c = vec![0.0f64; p];
    dgemv_notrans(1.0, &qsi, Block::all(&qsi), &xt, 0.0, &mut c);
    for (cj, &dj) in c.iter_mut().zip(&d) {
        *cj /= dj;
    }
    Ok(c)
}
