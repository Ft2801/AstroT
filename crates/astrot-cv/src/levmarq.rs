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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

//! `cv::LMSolver` of OpenCV 4.5.3 (`calib3d/src/levmarq.cpp`, `LMSolverImpl::run`).

use crate::linalg::{dot, gemm_atb, gemm_ax, invert_eig, mul_transposed_ata, norm_inf, norm_l2sqr, solve_eig};

/// The model of `LMSolver::Callback::compute`.
pub trait LmCallback {
    /// Residuals of the parameters `x` into `err`; the Jacobian (`err.len() x x.len()`,
    /// row-major) into `jac` when requested. `false` aborts the solver.
    fn compute(&self, x: &[f64], err: &mut Vec<f64>, jac: Option<&mut Vec<f64>>) -> bool;
}

/// `LMSolver::create(cb, max_iters)->run(param)` with `eps = FLT_EPSILON`. Returns the
/// iteration count (negated when `max_iters` was reached, -1 when the callback failed).
pub fn lm_run(cb: &dyn LmCallback, param: &mut [f64], max_iters: i32) -> i32 {
    let eps = f64::from(f32::EPSILON);
    let lx = param.len();
    let mut x = param.to_vec();
    let mut r = Vec::new();
    let mut jac = Vec::new();
    if !cb.compute(&x, &mut r, Some(&mut jac)) {
        return -1;
    }
    let mut s = norm_l2sqr(&r);
    let mut a = mul_transposed_ata(&jac, r.len(), lx);
    let mut v = gemm_atb(&jac, r.len(), lx, &r);
    let dg: Vec<f64> = crate::parx::collect_range(lx, |i| a[i * lx + i]);
    let (rlo, rhi) = (0.25, 0.75);
    let mut lambda = 1.0f64;
    let mut lc = 0.75f64;
    let mut iter = 0i32;
    let mut rd = Vec::new();
    loop {
        let mut ap = a.clone();
        crate::parx::chunks_mut_enum(&mut (ap)[..], lx, |i, row_out| {
            if i >= lx {
                return;
            }
            row_out[i] += lambda * dg[i];
        });
        let d = solve_eig(&ap, lx, &v);
        let xd: Vec<f64> = x.iter().zip(&d).map(|(p, q)| p - q).collect();
        if !cb.compute(&xd, &mut rd, None) {
            return -1;
        }
        let sd = norm_l2sqr(&rd);
        let temp_d = gemm_ax(&a, lx, &d, -1.0, Some((&v, 2.0)));
        let ds = dot(&d, &temp_d);
        let rr = (s - sd) / (if ds.abs() > f64::EPSILON { ds } else { 1.0 });
        if rr > rhi {
            lambda *= 0.5;
            if lambda < lc {
                lambda = 0.0;
            }
        } else if rr < rlo {
            let t = dot(&d, &v);
            let mut nu = (sd - s) / (if t.abs() > f64::EPSILON { t } else { 1.0 }) + 2.0;
            nu = nu.clamp(2.0, 10.0);
            if lambda == 0.0 {
                let inv = invert_eig(&a, lx);
                let mut maxval = f64::EPSILON;
                for i in 0..lx {
                    maxval = maxval.max(inv[i * lx + i].abs());
                }
                lambda = 1.0 / maxval;
                lc = lambda;
                nu *= 0.5;
            }
            lambda *= nu;
        }
        if sd < s {
            s = sd;
            x = xd;
            if !cb.compute(&x, &mut r, Some(&mut jac)) {
                return -1;
            }
            a = mul_transposed_ata(&jac, r.len(), lx);
            v = gemm_atb(&jac, r.len(), lx, &r);
        }
        iter += 1;
        let proceed = iter < max_iters && norm_inf(&d) >= eps && norm_inf(&r) >= eps;
        if !proceed {
            break;
        }
    }
    param.copy_from_slice(&x);
    if iter == max_iters { -iter } else { iter }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fit y = p0 * exp(p1 * t).
    struct Exp {
        t: Vec<f64>,
        y: Vec<f64>,
    }

    impl LmCallback for Exp {
        fn compute(&self, x: &[f64], err: &mut Vec<f64>, jac: Option<&mut Vec<f64>>) -> bool {
            err.clear();
            for (t, y) in self.t.iter().zip(&self.y) {
                err.push(x[0] * (x[1] * t).exp() - y);
            }
            if let Some(j) = jac {
                j.clear();
                for t in &self.t {
                    let e = (x[1] * t).exp();
                    j.push(e);
                    j.push(x[0] * t * e);
                }
            }
            true
        }
    }

    #[test]
    fn converges() {
        let t: Vec<f64> = (0..20).map(|i| f64::from(i) * 0.1).collect();
        let y: Vec<f64> = t.iter().map(|t| 2.0 * (0.7 * t).exp()).collect();
        let mut p = [1.0, 0.1];
        let it = lm_run(&Exp { t, y }, &mut p, 50);
        assert!(it != -1);
        assert!((p[0] - 2.0).abs() < 1e-6 && (p[1] - 0.7).abs() < 1e-6, "{p:?}");
    }
}
