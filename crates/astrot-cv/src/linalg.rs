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

//! Dense linear algebra of OpenCV 4.5.3 core with the exact floating-point order of the bundled
//! library. Matrices are row-major slices.
//!
//! Compilation model (measured against `libopencv_core.so.4.5`):
//! * `lapack.cpp`, `matrix_decomp.cpp`, `norm.cpp` and `mulTransposed` (`CV_MULTRANSPOSED_BASELINE_ONLY`)
//!   run baseline code: plain multiply then add;
//! * `gemm` and `dotProd_64f` belong to the `matmul` dispatch group, which runs the AVX-512 SKX
//!   build: GCC (`-ffp-contract=fast`) fused `a*b + c*d` into `fma(a, b, c*d)` (first product
//!   fused) and the `s += a*b` accumulations into `fma(a, b, s)`; in the `A*B^T` path of
//!   `GEMMSingleMul` the unrolled loop is vectorised (in-order reduction, products rounded) for
//!   the first `8*floor(m/8)` groups of four when `m = n/4 >= 8`.

/// True when OpenCV's dispatcher runs the AVX-512 SKX build of the `matmul` group on this
/// processor (AVX-512 F, CD, BW, DQ and VL), the build these formulas were first measured on;
/// otherwise the AVX2 build runs, whose order the engine's own DLL shows (see [`gemm33`]).
fn avx512_dispatch() -> bool {
    static DETECTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DETECTED.get_or_init(|| {
        #[cfg(target_arch = "x86_64")]
        {
            std::arch::is_x86_feature_detected!("avx512f")
                && std::arch::is_x86_feature_detected!("avx512cd")
                && std::arch::is_x86_feature_detected!("avx512bw")
                && std::arch::is_x86_feature_detected!("avx512dq")
                && std::arch::is_x86_feature_detected!("avx512vl")
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            false
        }
    })
}

/// OpenCV's private `hypot` template of `lapack.cpp`.
fn hypot_cv(a: f64, b: f64) -> f64 {
    let a = a.abs();
    let b = b.abs();
    if a > b {
        let r = b / a;
        return a * (1.0 + r * r).sqrt();
    }
    if b > 0.0 {
        let r = a / b;
        return b * (1.0 + r * r).sqrt();
    }
    0.0
}

/// `JacobiImpl_<double>`: eigenvalues of the symmetric `n x n` matrix `a` (destroyed) into `w`
/// sorted in descending order, eigenvectors as rows of `v` when given.
pub fn jacobi(a: &mut [f64], n: usize, w: &mut [f64], mut v: Option<&mut [f64]>) {
    let eps = f64::EPSILON;
    if let Some(v) = v.as_deref_mut() {
        crate::parx::chunks_mut_enum(&mut (v)[..], n, |i, row_out| {
            if i >= n {
                return;
            }
            for j in 0..n {
                row_out[j] = 0.0;
            }
            row_out[i] = 1.0;
        });
    }
    let max_iters = n * n * 30;
    let mut ind_r = vec![0usize; n];
    let mut ind_c = vec![0usize; n];
    crate::parx::each_mut_enum3(&mut w[..n], &mut ind_r[..n], &mut ind_c[..n], |k, w_at, ind_r_at, ind_c_at| {
        (*w_at) = a[(n + 1) * k];
        if k + 1 < n {
            let mut m = k + 1;
            let mut mv = a[n * k + m].abs();
            for i in k + 2..n {
                let val = a[n * k + i].abs();
                if mv < val {
                    mv = val;
                    m = i;
                }
            }
            (*ind_r_at) = m;
        }
        if k > 0 {
            let mut m = 0;
            let mut mv = a[k].abs();
            for i in 1..k {
                let val = a[n * i + k].abs();
                if mv < val {
                    mv = val;
                    m = i;
                }
            }
            (*ind_c_at) = m;
        }
    });
    if n > 1 {
        for _ in 0..max_iters {
            // pivot (k, l)
            let mut k = 0;
            let mut mv = a[ind_r[0]].abs();
            for i in 1..n - 1 {
                let val = a[n * i + ind_r[i]].abs();
                if mv < val {
                    mv = val;
                    k = i;
                }
            }
            let mut l = ind_r[k];
            for i in 1..n {
                let val = a[n * ind_c[i] + i].abs();
                if mv < val {
                    mv = val;
                    k = ind_c[i];
                    l = i;
                }
            }
            let p = a[n * k + l];
            if p.abs() <= eps {
                break;
            }
            let y = (w[l] - w[k]) * 0.5;
            let mut t = y.abs() + hypot_cv(p, y);
            let mut s = hypot_cv(p, t);
            let c = t / s;
            s = p / s;
            t = (p / t) * p;
            if y < 0.0 {
                s = -s;
                t = -t;
            }
            a[n * k + l] = 0.0;
            w[k] -= t;
            w[l] += t;
            let rot = |m: &mut [f64], i0: usize, i1: usize| {
                let a0 = m[i0];
                let b0 = m[i1];
                m[i0] = a0 * c - b0 * s;
                m[i1] = a0 * s + b0 * c;
            };
            for i in 0..k {
                rot(a, n * i + k, n * i + l);
            }
            for i in k + 1..l {
                rot(a, n * k + i, n * i + l);
            }
            for i in l + 1..n {
                rot(a, n * k + i, n * l + i);
            }
            if let Some(v) = v.as_deref_mut() {
                for i in 0..n {
                    rot(v, n * k + i, n * l + i);
                }
            }
            for idx in [k, l] {
                if idx + 1 < n {
                    let mut m = idx + 1;
                    let mut mv = a[n * idx + m].abs();
                    for i in idx + 2..n {
                        let val = a[n * idx + i].abs();
                        if mv < val {
                            mv = val;
                            m = i;
                        }
                    }
                    ind_r[idx] = m;
                }
                if idx > 0 {
                    let mut m = 0;
                    let mut mv = a[idx].abs();
                    for i in 1..idx {
                        let val = a[n * i + idx].abs();
                        if mv < val {
                            mv = val;
                            m = i;
                        }
                    }
                    ind_c[idx] = m;
                }
            }
        }
    }
    // selection sort, descending
    for k in 0..n.saturating_sub(1) {
        let mut m = k;
        for i in k + 1..n {
            if w[m] < w[i] {
                m = i;
            }
        }
        if k != m {
            w.swap(m, k);
            if let Some(v) = v.as_deref_mut() {
                for i in 0..n {
                    v.swap(n * m + i, n * k + i);
                }
            }
        }
    }
}

/// A matrix operand of [`svbksb`]: data, leading dimension and transposition flag.
#[derive(Clone, Copy)]
struct Operand<'a> {
    data: &'a [f64],
    ld: usize,
    t: bool,
}

/// `SVBkSbImpl_<double>` with `eps = 2*DBL_EPSILON`: `x = v * inv(w) * u^T * b`
/// (`b = None` gives the pseudo-inverse with `nb = m`). `x` is `n x nb` with leading dimension `ldx`.
#[allow(clippy::too_many_arguments)]
fn svbksb(
    m: usize,
    n: usize,
    w: &[f64],
    incw: usize,
    u: Operand<'_>,
    v: Operand<'_>,
    b: Option<(&[f64], usize)>,
    mut nb: usize,
    x: &mut [f64],
    ldx: usize,
) {
    let eps = 2.0 * f64::EPSILON;
    let (udelta0, udelta1) = if u.t { (u.ld, 1) } else { (1, u.ld) };
    let (vdelta0, vdelta1) = if v.t { (v.ld, 1) } else { (1, v.ld) };
    let nm = m.min(n);
    if b.is_none() {
        nb = m;
    }
    crate::parx::chunks_mut_enum(&mut (x)[..], ldx, |i, row_out| {
        if i >= n {
            return;
        }
        for j in 0..nb {
            row_out[j] = 0.0;
        }
    });
    let mut threshold = 0.0f64;
    for i in 0..nm {
        threshold += w[i * incw];
    }
    threshold *= eps;
    let mut buffer = vec![0f64; nb];
    for i in 0..nm {
        let ub = i * udelta0;
        let vb = i * vdelta0;
        let mut wi = w[i * incw];
        if wi.abs() <= threshold {
            continue;
        }
        wi = 1.0 / wi;
        if nb == 1 {
            let mut s = 0.0f64;
            if let Some((bd, ldb)) = b {
                for j in 0..m {
                    s += u.data[ub + j * udelta1] * bd[j * ldb];
                }
            } else {
                s = u.data[ub];
            }
            s *= wi;
            crate::parx::chunks_mut_enum(&mut (x)[..], ldx, |j, row_out| {
                if j >= n {
                    return;
                }
                row_out[0] += s * v.data[vb + j * vdelta1];
            });
        } else {
            if let Some((bd, ldb)) = b {
                crate::parx::each_mut(&mut (buffer)[..], |e| {
                    *e = 0.0;
                });
                // MatrAXPY(m, nb, b, ldb, u, udelta1, buffer, 0)
                for ii in 0..m {
                    let s = u.data[ub + ii * udelta1];
                    crate::parx::each_mut_enum(&mut buffer[..nb], |j, buffer_at| {
                        (*buffer_at) += s * bd[ii * ldb + j];
                    });
                }
                crate::parx::each_mut(&mut (buffer)[..], |e| {
                    *e *= wi;
                });
            } else {
                crate::parx::each_mut_enum(&mut (buffer)[..], |j, e| {
                    *e = u.data[ub + j * udelta1] * wi;
                });
            }
            // MatrAXPY(n, nb, buffer, 0, v, vdelta1, x, ldx)
            for ii in 0..n {
                let s = v.data[vb + ii * vdelta1];
                for j in 0..nb {
                    x[ii * ldx + j] += s * buffer[j];
                }
            }
        }
    }
}

/// `cv::solve(A, b, x, DECOMP_EIG)` for a square `n x n` system with one right-hand side.
pub fn solve_eig(a: &[f64], n: usize, b: &[f64]) -> Vec<f64> {
    let mut aa = a[..n * n].to_vec();
    let mut w = vec![0f64; n];
    let mut v = vec![0f64; n * n];
    jacobi(&mut aa, n, &mut w, Some(&mut v));
    let mut x = vec![0f64; n];
    let op = Operand { data: &v, ld: n, t: true };
    svbksb(n, n, &w, 1, op, op, Some((b, 1)), 1, &mut x, 1);
    x
}

/// `cv::invert(A, dst, DECOMP_EIG)` of a symmetric `n x n` matrix: `eigen()`, which the engine's
/// OpenCV runs through Eigen ([`crate::selfadjoint`]), then the back substitution.
pub fn invert_eig(a: &[f64], n: usize) -> Vec<f64> {
    let (w, vt) = crate::selfadjoint::eigen_symmetric(&a[..n * n], n).unwrap_or_else(|| {
        let mut aa = a[..n * n].to_vec();
        let mut w = vec![0f64; n];
        let mut vt = vec![0f64; n * n];
        jacobi(&mut aa, n, &mut w, Some(&mut vt));
        (w, vt)
    });
    let mut u = vec![0f64; n * n];
    for i in 0..n {
        crate::parx::chunks_mut_enum(&mut (u)[..], n, |j, row_out| {
            if j >= n {
                return;
            }
            row_out[i] = vt[i * n + j];
        });
    }
    let mut x = vec![0f64; n * n];
    svbksb(n, n, &w, 1, Operand { data: &u, ld: n, t: false }, Operand { data: &vt, ld: n, t: true }, None, n, &mut x, n);
    x
}

/// `cv::invert(M, dst, DECOMP_LU)` of a 3x3 double matrix (the analytic branch). `None` when
/// the determinant is zero.
pub fn invert3x3(s: &[f64; 9]) -> Option<[f64; 9]> {
    let m = |y: usize, x: usize| s[y * 3 + x];
    let det = m(0, 0) * (m(1, 1) * m(2, 2) - m(1, 2) * m(2, 1)) - m(0, 1) * (m(1, 0) * m(2, 2) - m(1, 2) * m(2, 0))
        + m(0, 2) * (m(1, 0) * m(2, 1) - m(1, 1) * m(2, 0));
    if det == 0.0 {
        return None;
    }
    let d = 1.0 / det;
    Some([
        (m(1, 1) * m(2, 2) - m(1, 2) * m(2, 1)) * d,
        (m(0, 2) * m(2, 1) - m(0, 1) * m(2, 2)) * d,
        (m(0, 1) * m(1, 2) - m(0, 2) * m(1, 1)) * d,
        (m(1, 2) * m(2, 0) - m(1, 0) * m(2, 2)) * d,
        (m(0, 0) * m(2, 2) - m(0, 2) * m(2, 0)) * d,
        (m(0, 2) * m(1, 0) - m(0, 0) * m(1, 2)) * d,
        (m(1, 0) * m(2, 1) - m(1, 1) * m(2, 0)) * d,
        (m(0, 1) * m(2, 0) - m(0, 0) * m(2, 1)) * d,
        (m(0, 0) * m(1, 1) - m(0, 1) * m(1, 0)) * d,
    ])
}

/// `hal::LU64f` (`LUImpl`, `eps = 100*DBL_EPSILON`): solves `A X = B` in place for an
/// `m x m` matrix and `n` right-hand side columns. Returns the permutation sign, 0 when singular.
pub fn lu_solve(a: &mut [f64], m: usize, b: &mut [f64], n: usize) -> i32 {
    let eps = f64::EPSILON * 100.0;
    let mut p = 1;
    for i in 0..m {
        let mut k = i;
        for j in i + 1..m {
            if a[j * m + i].abs() > a[k * m + i].abs() {
                k = j;
            }
        }
        if a[k * m + i].abs() < eps {
            return 0;
        }
        if k != i {
            for j in i..m {
                a.swap(i * m + j, k * m + j);
            }
            for j in 0..n {
                b.swap(i * n + j, k * n + j);
            }
            p = -p;
        }
        let d = -1.0 / a[i * m + i];
        for j in i + 1..m {
            let alpha = a[j * m + i] * d;
            for k in i + 1..m {
                a[j * m + k] += alpha * a[i * m + k];
            }
            for k in 0..n {
                b[j * n + k] += alpha * b[i * n + k];
            }
        }
    }
    for i in (0..m).rev() {
        for j in 0..n {
            let mut s = b[i * n + j];
            for k in i + 1..m {
                s -= a[i * m + k] * b[k * n + j];
            }
            b[i * n + j] = s / a[i * m + i];
        }
    }
    p
}

/// `A.inv() * B` for 3x3 matrices as OpenCV evaluates it (`MatOp_Solve`: `solve(A, B, DECOMP_LU)`).
/// A singular `A` gives a zero matrix, as `solve` does.
pub fn solve3x3(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut aa = *a;
    let mut bb = *b;
    if lu_solve(&mut aa, 3, &mut bb, 3) == 0 {
        return [0.0; 9];
    }
    bb
}

/// `Matx33d` determinant (`Matx_DetOp<double, 3>`), as used by `HomographyEstimatorCallback::checkSubset`.
pub fn det3_matx(a: &[f64; 9]) -> f64 {
    a[0] * (a[4] * a[8] - a[7] * a[5]) - a[1] * (a[3] * a[8] - a[6] * a[5]) + a[2] * (a[3] * a[7] - a[6] * a[4])
}

/// `A * B` of two 3x3 double matrices through `gemm`'s small-matrix branch (AVX-512 build:
/// `t = fma(a2, b2, fma(a0, b0, a1*b1))`, then `t*1 + 0*0`).
pub fn gemm33(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut d = [0f64; 9];
    let fused = avx512_dispatch();
    crate::parx::chunks_mut_enum(&mut (d)[..], 3, |i, row_out| {
        if i >= 3 {
            return;
        }
        for j in 0..3 {
            row_out[j] = if fused {
                let t = a[i * 3 + 2].mul_add(b[6 + j], a[i * 3].mul_add(b[j], a[i * 3 + 1] * b[3 + j]));
                t.mul_add(1.0, 0.0)
            } else {
                // The AVX2 build keeps `t0 = a0*b0 + a1*b1 + a2*b2; d = t0*alpha + c*beta` as
                // written, with the static zero of `gemmImpl` for `c`.
                let t = a[i * 3] * b[j] + a[i * 3 + 1] * b[3 + j] + a[i * 3 + 2] * b[6 + j];
                t * 1.0 + 0.0 * 0.0
            };
        }
    });
    d
}

/// `mulTransposed(J, A, true)`: `A = J^T J` for a `rows x cols` matrix, baseline `MulTransposedR`
/// followed by `completeSymm`.
pub fn mul_transposed_ata(j: &[f64], rows: usize, cols: usize) -> Vec<f64> {
    let mut a = vec![0f64; cols * cols];
    crate::parx::chunks_mut_enum(&mut (a)[..], cols, |i, row_out| {
        if i >= cols {
            return;
        }
        for c in i..cols {
            let mut s = 0.0f64;
            for k in 0..rows {
                s += j[k * cols + i] * j[k * cols + c];
            }
            row_out[c] = s;
        }
    });
    for i in 0..cols {
        for c in 0..i {
            a[i * cols + c] = a[c * cols + i];
        }
    }
    a
}

/// One row of `GEMMSingleMul`'s `A * B^T` branch: `sum(a[k]*b[k])` with four partial sums.
fn gemm_row_2t(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len();
    let m = n / 4;
    if !avx512_dispatch() {
        // AVX2 build: the four partial sums as written, each product rounded then added.
        let mut s = [0f64; 4];
        let mut k = 0;
        while k + 4 <= n {
            for q in 0..4 {
                s[q] += a[k + q] * b[k + q];
            }
            k += 4;
        }
        while k < n {
            s[0] += a[k] * b[k];
            k += 1;
        }
        return ((s[0] + s[1]) + s[2]) + s[3];
    }
    let nv = if m >= 8 { (m / 8) * 8 } else { 0 };
    let mut s = [0f64; 4];
    let mut k = 0;
    let mut it = 0;
    while k + 4 <= n {
        for q in 0..4 {
            if it < nv {
                s[q] += a[k + q] * b[k + q];
            } else {
                s[q] = a[k + q].mul_add(b[k + q], s[q]);
            }
        }
        k += 4;
        it += 1;
    }
    while k < n {
        s[0] = a[k].mul_add(b[k], s[0]);
        k += 1;
    }
    ((s[0] + s[1]) + s[2]) + s[3]
}

/// `gemm(J, r, 1, noArray(), 0, v, GEMM_1_T)`: `v = J^T r` for a `rows x cols` matrix `J`.
pub fn gemm_atb(j: &[f64], rows: usize, cols: usize, r: &[f64]) -> Vec<f64> {
    let mut col = vec![0f64; rows];
    (0..cols)
        .map(|c| {
            crate::parx::each_mut_enum(&mut (col)[..], |k, e| {
                *e = j[k * cols + c];
            });
            if rows >= HAL_GEMM_SMALL_MATRIX_THRESH {
                openblas_dgemm_dot(&r[..rows], &col, 1.0)
            } else {
                gemm_row_2t(&col, &r[..rows]) * 1.0
            }
        })
        .collect()
}

/// `HAL_GEMM_SMALL_MATRIX_THRESH` of `hal_internal.cpp`: from this many rows of `A` the engine's
/// OpenCV, built with LAPACK, hands `gemm` to OpenBLAS (`lapack_gemm64f`).
const HAL_GEMM_SMALL_MATRIX_THRESH: usize = 100;

/// One element of `cblas_dgemm` in OpenBLAS 0.3.33 (`DYNAMIC_ARCH`, Zen and Haswell kernels, the
/// Windows ABI): the level-3 driver cuts `K` into blocks of `GEMM_Q = 128` (the last two halved
/// and rounded up to `GEMM_UNROLL_M = 4` when they exceed it); `dgemm_kernel_4x8_haswell`
/// accumulates each block with fused multiply-adds from zero, scales it by `alpha` and adds it to
/// the output. The product `M * N * K` of these calls stays under the threading threshold.
fn openblas_dgemm_dot(x: &[f64], y: &[f64], alpha: f64) -> f64 {
    const GEMM_Q: usize = 128;
    const GEMM_UNROLL_M: usize = 4;
    let k = x.len();
    let mut c = 0.0f64;
    let mut ls = 0;
    while ls < k {
        let rem = k - ls;
        let len = if rem >= 2 * GEMM_Q {
            GEMM_Q
        } else if rem > GEMM_Q {
            (rem / 2).div_ceil(GEMM_UNROLL_M) * GEMM_UNROLL_M
        } else {
            rem
        };
        let mut acc = 0.0f64;
        for i in ls..ls + len {
            acc = x[i].mul_add(y[i], acc);
        }
        c += alpha * acc;
        ls += len;
    }
    c
}

/// `gemm(A, d, alpha, c, beta, dst)` for an `n x n` matrix `A` and column vectors.
pub fn gemm_ax(a: &[f64], n: usize, x: &[f64], alpha: f64, c: Option<(&[f64], f64)>) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let s = gemm_row_2t(&a[i * n..(i + 1) * n], &x[..n]) * alpha;
            match c {
                Some((cv, beta)) if avx512_dispatch() => cv[i].mul_add(beta, s),
                Some((cv, beta)) => s + cv[i] * beta,
                None => s,
            }
        })
        .collect()
}

/// `Mat::dot` of two double vectors (`dotProd_64f`, AVX-512 build).
pub fn dot(x: &[f64], y: &[f64]) -> f64 {
    let len = x.len().min(y.len());
    if !avx512_dispatch() {
        return dot_avx2(&x[..len], &y[..len]);
    }
    let mut r = 0.0f64;
    let mut i = 0;
    while i + 4 <= len {
        let g = x[i + 3].mul_add(y[i + 3], x[i + 2].mul_add(y[i + 2], x[i].mul_add(y[i], x[i + 1] * y[i + 1])));
        r += g;
        i += 4;
    }
    while i < len {
        r = x[i].mul_add(y[i], r);
        i += 1;
    }
    r
}

/// `dotProd_64f` of the AVX2 build, as the engine's DLL computes it: the groups of four are taken
/// two at a time (`r + fma(a3, b3, fma(a2, b2, fma(a1, b1, a0*b0)))`), an odd last group as
/// `r + fma(a3, b3, fma(a2, b2, fma(a0, b0, a1*b1)))`; of the one to three elements left, the
/// first two are added as rounded products and an odd last one is fused.
fn dot_avx2(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len();
    let groups = n / 4;
    let paired = if groups >= 2 { groups / 2 * 2 } else { 0 };
    let mut r = 0.0f64;
    for g in 0..groups {
        let k = 4 * g;
        let s = if g < paired {
            x[k + 3].mul_add(y[k + 3], x[k + 2].mul_add(y[k + 2], x[k + 1].mul_add(y[k + 1], x[k] * y[k])))
        } else {
            x[k + 3].mul_add(y[k + 3], x[k + 2].mul_add(y[k + 2], x[k].mul_add(y[k], x[k + 1] * y[k + 1])))
        };
        r += s;
    }
    let tail = &x[4 * groups..];
    let ytail = &y[4 * groups..];
    let pairs = if tail.len() >= 2 { 2 } else { 0 };
    for i in 0..pairs {
        r += tail[i] * ytail[i];
    }
    for i in pairs..tail.len() {
        r = tail[i].mul_add(ytail[i], r);
    }
    r
}

/// `ddot` of OpenBLAS 0.3.34 (Haswell kernel): four accumulators of four lanes fused over the
/// blocks of 16, each folded on its upper half, the pairs added, the lanes added, the tail
/// added one product at a time.
pub fn ddot(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len();
    let n1 = n & !15;
    let mut acc = [[0f64; 4]; 4];
    let mut i = 0;
    while i < n1 {
        for (a, lanes) in acc.iter_mut().enumerate() {
            for (l, v) in lanes.iter_mut().enumerate() {
                let k = i + 4 * a + l;
                *v = x[k].mul_add(y[k], *v);
            }
        }
        i += 16;
    }
    let f: Vec<(f64, f64)> = acc.iter().map(|a| (a[0] + a[2], a[1] + a[3])).collect();
    let s01 = (f[0].0 + f[1].0, f[0].1 + f[1].1);
    let s23 = (f[2].0 + f[3].0, f[2].1 + f[3].1);
    let s = (s01.0 + s23.0, s01.1 + s23.1);
    let mut dot = s.0 + s.1;
    for k in n1..n {
        dot += y[k] * x[k];
    }
    dot
}

/// `norm(v, NORM_L2SQR)` of a double vector (baseline `normL2Sqr`, unrolled by four).
pub fn norm_l2sqr(v: &[f64]) -> f64 {
    let n = v.len();
    let mut s = 0.0f64;
    let mut i = 0;
    while i + 4 <= n {
        s += v[i] * v[i] + v[i + 1] * v[i + 1] + v[i + 2] * v[i + 2] + v[i + 3] * v[i + 3];
        i += 4;
    }
    while i < n {
        s += v[i] * v[i];
        i += 1;
    }
    s
}

/// `norm(v, NORM_INF)`.
pub fn norm_inf(v: &[f64]) -> f64 {
    v.iter().fold(0.0f64, |m, x| m.max(x.abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jacobi_diagonalises() {
        let a0 = [4.0, 1.0, 0.5, 1.0, 3.0, 0.25, 0.5, 0.25, 1.0];
        let mut a = a0;
        let mut w = [0.0; 3];
        let mut v = [0.0; 9];
        jacobi(&mut a, 3, &mut w, Some(&mut v));
        assert!(w[0] >= w[1] && w[1] >= w[2]);
        for k in 0..3 {
            for i in 0..3 {
                let av: f64 = (0..3).map(|j| a0[i * 3 + j] * v[k * 3 + j]).sum();
                assert!((av - w[k] * v[k * 3 + i]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn solvers_agree() {
        let a = [5.0, 1.0, 0.0, 1.0, 4.0, 1.0, 0.0, 1.0, 3.0];
        let b = [1.0, 2.0, 3.0];
        let x = solve_eig(&a, 3, &b);
        for i in 0..3 {
            let r: f64 = (0..3).map(|j| a[i * 3 + j] * x[j]).sum();
            assert!((r - b[i]).abs() < 1e-12);
        }
        let inv = invert_eig(&a, 3);
        let inv2 = invert3x3(&a).unwrap_or([0.0; 9]);
        for k in 0..9 {
            assert!((inv[k] - inv2[k]).abs() < 1e-12);
        }
        let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        assert_eq!(solve3x3(&id, &a), a);
        assert!((det3_matx(&a) - 52.0).abs() < 1e-12);
        let p = gemm33(&a, &inv2);
        for k in 0..9 {
            assert!((p[k] - id[k]).abs() < 1e-12);
        }
    }

    #[test]
    fn reductions() {
        let v: Vec<f64> = (0..37).map(|i| f64::from(i) * 0.25 - 3.0).collect();
        let s: f64 = v.iter().map(|x| x * x).sum();
        assert!((norm_l2sqr(&v) - s).abs() < 1e-9);
        assert_eq!(norm_inf(&v), 6.0);
        assert!((dot(&v, &v) - s).abs() < 1e-9);
        let j: Vec<f64> = (0..40 * 3).map(|i| f64::from(i % 7) - 2.5).collect();
        let a = mul_transposed_ata(&j, 40, 3);
        let r: Vec<f64> = (0..40).map(f64::from).collect();
        let jt = gemm_atb(&j, 40, 3, &r);
        for c in 0..3 {
            let e: f64 = (0..40).map(|k| j[k * 3 + c] * r[k]).sum();
            assert!((jt[c] - e).abs() < 1e-9);
            assert_eq!(a[c * 3], a[c]);
        }
    }
}
