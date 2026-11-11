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
// This file reproduces the behaviour of Eigen 5.0 (hosted at
// https://gitlab.com/libeigen/eigen), which is licensed under MPL-2.0.
// Original copyright (C) 2008-2025 Gael Guennebaud, Benoit Jacob and the
// Eigen contributors.
//
// This file reproduces the behaviour of OpenCV 4.11 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2025 Intel Corporation, NVIDIA Corporation,
// Itseez Inc., OpenCV Foundation and contributors.
// -----------------------------------------------------------------------------

//! `cv::eigen()` of an OpenCV built with Eigen (`HAVE_EIGEN`), the build the engine ships: the
//! `SelfAdjointEigenSolver<MatrixXd>` of Eigen 5 on a symmetric matrix, with the exact order of
//! its floating-point operations on an x86-64 baseline (SSE2 packets of two doubles, no fused
//! multiply-add): Householder tridiagonalisation, the orthogonal matrix rebuilt from the
//! reflectors, implicit QR steps with the Wilkinson shift, and the ascending sort that OpenCV
//! then reverses.

/// The two lanes of an SSE2 `Packet2d`.
type P2 = [f64; 2];

fn padd(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

/// `pmadd(a, b, c)` without FMA: `a * b + c` lane by lane.
fn pmadd(a: P2, b: P2, c: P2) -> P2 {
    [a[0] * b[0] + c[0], a[1] * b[1] + c[1]]
}

/// `predux` of a `Packet2d`.
fn predux(a: P2) -> f64 {
    a[0] + a[1]
}

/// `DenseBase::sum()` of a dynamic vector (`redux_impl`, `LinearVectorizedTraversal`): two packet
/// accumulators over blocks of four, then the odd element. An expression without direct access
/// starts aligned, so the packets begin at the first element.
fn redux_sum(x: &[f64]) -> f64 {
    let size = x.len();
    let aligned_size = size / 2 * 2;
    let aligned_size2 = size / 4 * 4;
    if aligned_size == 0 {
        let mut res = x[0];
        for v in &x[1..] {
            res += *v;
        }
        return res;
    }
    let mut p0: P2 = [x[0], x[1]];
    if aligned_size > 2 {
        let mut p1: P2 = [x[2], x[3]];
        let mut i = 4;
        while i < aligned_size2 {
            p0 = padd(p0, [x[i], x[i + 1]]);
            p1 = padd(p1, [x[i + 2], x[i + 3]]);
            i += 4;
        }
        p0 = padd(p0, p1);
        if aligned_size > aligned_size2 {
            p0 = padd(p0, [x[aligned_size2], x[aligned_size2 + 1]]);
        }
    }
    let mut res = predux(p0);
    for v in &x[aligned_size..] {
        res += *v;
    }
    res
}

/// `squaredNorm()` of a real vector.
fn squared_norm(x: &[f64]) -> f64 {
    let sq: Vec<f64> = crate::parx::map_collect(x, |v| v * v);
    redux_sum(&sq)
}

/// `a.dot(b)` of Eigen 5 (`inner_product_impl`): up to four packet accumulators, combined
/// pairwise, then the odd element folded in as `a * b + result`.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let size = a.len();
    if size == 0 {
        return 0.0;
    }
    if size < 2 {
        let mut r = a[0] * b[0];
        for k in 1..size {
            r += a[k] * b[k];
        }
        return r;
    }
    let pk = |k: usize| -> P2 { [a[k] * b[k], a[k + 1] * b[k + 1]] };
    let pm = |acc: P2, k: usize| -> P2 { pmadd([a[k], a[k + 1]], [b[k], b[k + 1]], acc) };
    let packet_end = size / 2 * 2;
    let quad_end = size / 8 * 8;
    let num_packets = size / 2;
    let num_rem = (packet_end - quad_end) / 2;
    let mut p0 = pk(0);
    let mut p1 = [0.0; 2];
    let mut p2 = [0.0; 2];
    if num_packets >= 2 {
        p1 = pk(2);
    }
    if num_packets >= 3 {
        p2 = pk(4);
    }
    if num_packets >= 4 {
        let mut p3 = pk(6);
        let mut k = 8;
        while k < quad_end {
            p0 = pm(p0, k);
            p1 = pm(p1, k + 2);
            p2 = pm(p2, k + 4);
            p3 = pm(p3, k + 6);
            k += 8;
        }
        if num_rem >= 1 {
            p0 = pm(p0, quad_end);
        }
        if num_rem >= 2 {
            p1 = pm(p1, quad_end + 2);
        }
        if num_rem == 3 {
            p2 = pm(p2, quad_end + 4);
        }
        p2 = padd(p2, p3);
    }
    if num_packets >= 3 {
        p1 = padd(p1, p2);
    }
    if num_packets >= 2 {
        p0 = padd(p0, p1);
    }
    let mut r = predux(p0);
    for k in packet_end..size {
        r += a[k] * b[k];
    }
    r
}

/// One output of the row-major `general_matrix_vector_product`: the lanes accumulate the even and
/// the odd terms, the reduction adds them, the odd last column follows.
fn gemv_row(lhs: &[f64], rhs: &[f64]) -> f64 {
    let cols = lhs.len();
    let full = cols / 2 * 2;
    let mut c: P2 = [0.0, 0.0];
    let mut j = 0;
    while j < full {
        c = pmadd([lhs[j], lhs[j + 1]], [rhs[j], rhs[j + 1]], c);
        j += 2;
    }
    let mut cc = predux(c);
    for j in full..cols {
        cc += lhs[j] * rhs[j];
    }
    cc
}

/// A column-major `n x n` matrix with the element `(row, col)` at `col * n + row`.
struct ColMajor {
    n: usize,
    a: Vec<f64>,
}

impl ColMajor {
    fn at(&self, r: usize, c: usize) -> f64 {
        self.a[c * self.n + r]
    }
    fn set(&mut self, r: usize, c: usize, v: f64) {
        self.a[c * self.n + r] = v;
    }
}

/// `selfadjoint_matrix_vector_product<double, ColMajor, Lower>::run` with `res` cleared: the
/// lower triangle of the trailing `size x size` block at `(off, off)` times `rhs`, scaled by
/// `alpha`. `res_offset` is the index of `res[0]` in its 16-byte aligned allocation, which decides
/// where the packet loop starts.
fn symv_lower(m: &ColMajor, off: usize, size: usize, rhs: &[f64], alpha: f64, res: &mut [f64], res_offset: usize) {
    let a = |i: usize, j: usize| m.at(off + i, off + j);
    let bound = (size.saturating_sub(8)) & !1usize;
    let mut j = 0;
    while j < bound {
        let t0 = alpha * rhs[j];
        let pt0: P2 = [t0, t0];
        let t1 = alpha * rhs[j + 1];
        let pt1: P2 = [t1, t1];
        let mut t2 = 0.0f64;
        let mut pt2: P2 = [0.0, 0.0];
        let mut t3 = 0.0f64;
        let mut pt3: P2 = [0.0, 0.0];
        let starti = j + 2;
        let endi = size;
        let misaligned = (res_offset + starti) % 2 == 1;
        let aligned_start = starti + if misaligned { 1.min(endi - starti) } else { 0 };
        let aligned_end = aligned_start + (endi - aligned_start) / 2 * 2;
        res[j] += a(j, j) * t0;
        res[j + 1] += a(j + 1, j + 1) * t1;
        res[j + 1] += a(j + 1, j) * t0;
        t2 += a(j + 1, j) * rhs[j + 1];
        for i in starti..aligned_start {
            res[i] += a(i, j) * t0 + a(i, j + 1) * t1;
            t2 += a(i, j) * rhs[i];
            t3 += a(i, j + 1) * rhs[i];
        }
        let mut i = aligned_start;
        while i < aligned_end {
            let a0: P2 = [a(i, j), a(i + 1, j)];
            let a1: P2 = [a(i, j + 1), a(i + 1, j + 1)];
            let b: P2 = [rhs[i], rhs[i + 1]];
            let x: P2 = [res[i], res[i + 1]];
            let x = pmadd(a0, pt0, pmadd(a1, pt1, x));
            pt2 = pmadd(a0, b, pt2);
            pt3 = pmadd(a1, b, pt3);
            res[i] = x[0];
            res[i + 1] = x[1];
            i += 2;
        }
        for i in aligned_end..endi {
            res[i] += a(i, j) * t0 + a(i, j + 1) * t1;
            t2 += a(i, j) * rhs[i];
            t3 += a(i, j + 1) * rhs[i];
        }
        res[j] += alpha * (t2 + predux(pt2));
        res[j + 1] += alpha * (t3 + predux(pt3));
        j += 2;
    }
    for j in bound..size {
        let t1 = alpha * rhs[j];
        let mut t2 = 0.0f64;
        res[j] += a(j, j) * t1;
        for i in j + 1..size {
            res[i] += a(i, j) * t1;
            t2 += a(i, j) * rhs[i];
        }
        res[j] += alpha * t2;
    }
}

/// `tridiagonalization_inplace(mat, hCoeffs)` of the lower triangle.
fn tridiagonalize(m: &mut ColMajor, hcoeffs: &mut [f64]) {
    let n = m.n;
    for i in 0..n.saturating_sub(1) {
        let rem = n - i - 1;
        // makeHouseholderInPlace on matA.col(i).tail(rem), the column below the diagonal.
        let base = i * n + i + 1;
        let c0 = m.a[base];
        let tail_sq = if rem == 1 { 0.0 } else { squared_norm(&m.a[base + 1..base + rem]) };
        let (h, beta);
        if tail_sq <= f64::MIN_POSITIVE {
            h = 0.0;
            beta = c0;
            for v in &mut m.a[base + 1..base + rem] {
                *v = 0.0;
            }
        } else {
            let mut b = (c0 * c0 + tail_sq).sqrt();
            if c0 >= 0.0 {
                b = -b;
            }
            let d = c0 - b;
            for v in &mut m.a[base + 1..base + rem] {
                *v /= d;
            }
            h = (b - c0) / b;
            beta = b;
        }
        m.a[base] = 1.0;
        let v: Vec<f64> = m.a[base..base + rem].to_vec();
        // hCoeffs.tail(rem) = selfadjointView<Lower>(corner) * (h * v): the scalar factor of the
        // right-hand side becomes the alpha of the product, the destination is cleared first.
        let mut hc = vec![0.0f64; rem];
        symv_lower(m, i + 1, rem, &v, h, &mut hc, i);
        // hCoeffs.tail += (h * -0.5 * hCoeffs.tail.dot(v)) * v
        let s = h * -0.5 * dot(&hc, &v);
        crate::parx::each_mut_enum(&mut hc[..rem], |k, hc_at| {
            (*hc_at) += s * v[k];
        });
        // rankUpdate(v, hc, -1): column c of the lower corner += (-v_c) * hc + (-hc_c) * v.
        for c in 0..rem {
            let s1 = -v[c];
            let s2 = -hc[c];
            for r in c..rem {
                let idx = (i + 1 + c) * n + (i + 1 + r);
                m.a[idx] += s1 * hc[r] + s2 * v[r];
            }
        }
        m.a[base] = beta;
        // hCoeffs.tail(rem) of the n - 1 coefficients starts at i.
        hcoeffs[i..i + rem].copy_from_slice(&hc);
        hcoeffs[i] = h;
    }
}

/// `HouseholderSequence(mat, hCoeffs).setLength(n - 1).setShift(1).evalTo(mat)`, in place.
fn extract_q(m: &mut ColMajor, hcoeffs: &[f64]) {
    let n = m.n;
    for d in 0..n {
        m.set(d, d, 1.0);
        for r in 0..d {
            m.set(r, d, 0.0);
        }
    }
    let vecs = n - 1;
    for k in (0..vecs).rev() {
        let cs = n - k - 1;
        let tau = hcoeffs[k];
        let top = k + 1;
        if cs == 1 {
            let v = m.at(top, top) * (1.0 - tau);
            m.set(top, top, v);
        } else if tau != 0.0 {
            // essential = col k, rows k + 2 .. n; the block is rows/cols k + 1 .. n.
            let ess: Vec<f64> = (0..cs - 1).map(|r| m.at(k + 2 + r, k)).collect();
            let mut tmp: Vec<f64> = (0..cs)
                .map(|c| {
                    let col: Vec<f64> = (0..cs - 1).map(|r| m.at(top + 1 + r, top + c)).collect();
                    0.0 + 1.0 * gemv_row(&col, &ess)
                })
                .collect();
            crate::parx::each_mut_enum(&mut (tmp)[..], |c, t| {
                *t += m.at(top, top + c);
            });
            for (c, t) in tmp.iter().enumerate() {
                let v = m.at(top, top + c) - tau * t;
                m.set(top, top + c, v);
            }
            let te: Vec<f64> = crate::parx::map_collect(&ess[..], |e| tau * e);
            for (c, t) in tmp.iter().enumerate() {
                for (r, e) in te.iter().enumerate() {
                    let v = m.at(top + 1 + r, top + c) - t * e;
                    m.set(top + 1 + r, top + c, v);
                }
            }
        }
        for r in k + 1..n {
            m.set(r, k, 0.0);
        }
    }
}

/// `numext::hypot` of Eigen (`positive_real_hypot` of the absolute values).
fn hypot(x: f64, y: f64) -> f64 {
    let (x, y) = (x.abs(), y.abs());
    if x.is_infinite() || y.is_infinite() {
        return f64::INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let p = x.max(y);
    if p == 0.0 {
        return 0.0;
    }
    let qp = y.min(x) / p;
    p * (1.0 + qp * qp).sqrt()
}

/// `JacobiRotation::makeGivens(p, q)` for real scalars: `(c, s)`.
fn make_givens(p: f64, q: f64) -> (f64, f64) {
    if q == 0.0 {
        (if p < 0.0 { -1.0 } else { 1.0 }, 0.0)
    } else if p == 0.0 {
        (0.0, if q < 0.0 { 1.0 } else { -1.0 })
    } else if p.abs() > q.abs() {
        let t = q / p;
        let mut u = (1.0 + t * t).sqrt();
        if p < 0.0 {
            u = -u;
        }
        let c = 1.0 / u;
        (c, -t * c)
    } else {
        let t = p / q;
        let mut u = (1.0 + t * t).sqrt();
        if q < 0.0 {
            u = -u;
        }
        let s = -1.0 / u;
        (-t * s, s)
    }
}

/// `tridiagonal_qr_step` with the eigenvectors accumulated in `q` (column-major `n x n`).
fn qr_step(diag: &mut [f64], sub: &mut [f64], start: usize, end: usize, q: &mut ColMajor) {
    let td = (diag[end - 1] - diag[end]) * 0.5;
    let e = sub[end - 1];
    let mut mu = diag[end];
    if td == 0.0 {
        mu -= e.abs();
    } else if e != 0.0 {
        let e2 = e * e;
        let h = hypot(td, e);
        if e2 == 0.0 {
            mu -= e / ((td + if td > 0.0 { h } else { -h }) / e);
        } else {
            mu -= e2 / (td + if td > 0.0 { h } else { -h });
        }
    }
    let mut x = diag[start] - mu;
    let mut z = sub[start];
    let n = q.n;
    let mut k = start;
    while k < end && z != 0.0 {
        let (c, s) = make_givens(x, z);
        let sdk = s * diag[k] + c * sub[k];
        let dkp1 = s * sub[k] + c * diag[k + 1];
        diag[k] = c * (c * diag[k] - s * sub[k]) - s * (c * sub[k] - s * diag[k + 1]);
        diag[k + 1] = s * sdk + c * dkp1;
        sub[k] = c * sdk - s * dkp1;
        if k > start {
            sub[k - 1] = c * sub[k - 1] - s * z;
        }
        x = sub[k];
        if k < end - 1 {
            z = -s * sub[k + 1];
            sub[k + 1] *= c;
        }
        // q.applyOnTheRight(k, k + 1, rot): the transposed rotation (c, -s) on the two columns.
        let s_t = -s;
        for r in 0..n {
            let xi = q.at(r, k);
            let yi = q.at(r, k + 1);
            q.set(r, k, c * xi + s_t * yi);
            q.set(r, k + 1, -s_t * xi + c * yi);
        }
        k += 1;
    }
}

/// `cv::eigen(src, evals, evects)` on a symmetric `n x n` row-major matrix, as built with Eigen:
/// the eigenvalues in descending order and the eigenvectors as the rows of `evects`, in the same
/// order. `None` when the QR iterations do not converge (OpenCV then returns `false`).
pub fn eigen_symmetric(src: &[f64], n: usize) -> Option<(Vec<f64>, Vec<f64>)> {
    if n == 0 {
        return Some((Vec::new(), Vec::new()));
    }
    if n == 1 {
        return Some((vec![src[0]], vec![1.0]));
    }
    // mat = triangularView<Lower>(src); scale to [-1, 1].
    let mut m = ColMajor { n, a: vec![0.0; n * n] };
    for c in 0..n {
        for r in c..n {
            m.set(r, c, src[r * n + c]);
        }
    }
    let mut scale = m.a.iter().fold(0.0f64, |acc, v| acc.max(v.abs()));
    if scale == 0.0 {
        scale = 1.0;
    }
    for c in 0..n {
        for r in c..n {
            let v = m.at(r, c) / scale;
            m.set(r, c, v);
        }
    }
    let mut hcoeffs = vec![0.0f64; n - 1];
    tridiagonalize(&mut m, &mut hcoeffs);
    let mut diag: Vec<f64> = crate::parx::collect_range(n, |d| m.at(d, d));
    let mut sub: Vec<f64> = (0..n - 1).map(|d| m.at(d + 1, d)).collect();
    extract_q(&mut m, &hcoeffs);

    // computeFromTridiagonal_impl
    let max_iterations = 30usize;
    let considered_zero = f64::MIN_POSITIVE;
    let precision_inv = 1.0 / f64::EPSILON;
    let (mut end, mut start, mut iter) = (n - 1, 0usize, 0usize);
    while end > 0 {
        for i in start..end {
            if sub[i].abs() < considered_zero {
                sub[i] = 0.0;
            } else {
                let scaled = precision_inv * sub[i];
                if scaled * scaled <= diag[i].abs() + diag[i + 1].abs() {
                    sub[i] = 0.0;
                }
            }
        }
        while end > 0 && sub[end - 1] == 0.0 {
            end -= 1;
        }
        if end == 0 {
            break;
        }
        iter += 1;
        if iter > max_iterations * n {
            break;
        }
        start = end - 1;
        while start > 0 && sub[start - 1] != 0.0 {
            start -= 1;
        }
        qr_step(&mut diag, &mut sub, start, end, &mut m);
    }
    if iter > max_iterations * n {
        return None;
    }
    for i in 0..n - 1 {
        let mut k = 0;
        for j in 1..n - i {
            if diag[i + j] < diag[i + k] {
                k = j;
            }
        }
        if k > 0 {
            diag.swap(i, i + k);
            for r in 0..n {
                let a = m.at(r, i);
                let b = m.at(r, i + k);
                m.set(r, i, b);
                m.set(r, i + k, a);
            }
        }
    }
    let evals: Vec<f64> = diag.iter().rev().map(|v| v * scale).collect();
    // evects = eigenvectors().rowwise().reverse().transpose(): row i is column n - 1 - i.
    let mut evects = vec![0.0f64; n * n];
    crate::parx::chunks_mut_enum(&mut (evects)[..], n, |i, row_out| {
        if i >= n {
            return;
        }
        for j in 0..n {
            row_out[j] = m.at(j, n - 1 - i);
        }
    });
    Some((evals, evects))
}
