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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

use crate::levmarq::{LmCallback, lm_run};
use crate::linalg::{det3_matx, gemm33, jacobi};
use crate::rng::Rng;

/// Point of a 2D set (`Point2f`).
pub type P2 = [f32; 2];
/// Point of a 3D set (`Point3f`).
pub type P3 = [f32; 3];

/// A fitted model and the inlier mask (one byte per input point, 0 or 1).
#[derive(Debug, Clone, PartialEq)]
pub struct RansacResult {
    /// Row-major model: 3x3 for homographies, 2x3 for affine models, 1x3 for translations.
    pub model: Vec<f64>,
    pub mask: Vec<u8>,
}

/// `PointSetRegistrator::Callback`.
trait Kernel {
    type P: Copy;
    fn run_kernel(&self, m1: &[Self::P], m2: &[Self::P]) -> Option<Vec<f64>>;
    fn compute_error(&self, m1: &[Self::P], m2: &[Self::P], model: &[f64], err: &mut Vec<f32>);
    fn check_subset(&self, ms1: &[Self::P], ms2: &[Self::P], count: usize) -> bool;
}

/// `haveCollinearPoints` of `calib3d/src/precomp.hpp`.
fn have_collinear_points(m: &[P2], count: usize) -> bool {
    let eps = f64::from(f32::EPSILON);
    let i = count - 1;
    for j in 0..i {
        let dx1 = f64::from(m[j][0] - m[i][0]);
        let dy1 = f64::from(m[j][1] - m[i][1]);
        for k in 0..j {
            let dx2 = f64::from(m[k][0] - m[i][0]);
            let dy2 = f64::from(m[k][1] - m[i][1]);
            if (dx2 * dy1 - dy2 * dx1).abs() <= eps * (dx1.abs() + dy1.abs() + dx2.abs() + dy2.abs()) {
                return true;
            }
        }
    }
    false
}

/// `RANSACUpdateNumIters`.
fn ransac_update_num_iters(p: f64, ep: f64, model_points: i32, max_iters: i32) -> i32 {
    let p = p.clamp(0.0, 1.0);
    let ep = ep.clamp(0.0, 1.0);
    let num = (1.0 - p).max(f64::MIN_POSITIVE);
    let denom = 1.0 - (1.0 - ep).powf(f64::from(model_points));
    if denom < f64::MIN_POSITIVE {
        return 0;
    }
    let num = num.ln();
    let denom = denom.ln();
    if denom >= 0.0 || -num >= f64::from(max_iters) * (-denom) { max_iters } else { (num / denom).round_ties_even() as i32 }
}

/// `RANSACPointSetRegistrator::run`.
fn ransac_run<K: Kernel>(
    cb: &K,
    m1: &[K::P],
    m2: &[K::P],
    model_points: usize,
    threshold: f64,
    confidence: f64,
    max_iters: i32,
) -> Option<RansacResult> {
    let count = m1.len();
    let mut niters = max_iters.max(1);
    let mut rng = Rng::new(u64::MAX);
    if count < model_points {
        return None;
    }
    if count == model_points {
        let model = cb.run_kernel(m1, m2)?;
        return Some(RansacResult { model, mask: vec![1; count] });
    }
    let t = (threshold * threshold) as f32;
    let mut err = Vec::with_capacity(count);
    let mut best: Option<(Vec<f64>, Vec<u8>)> = None;
    let mut max_good = 0usize;
    let mut idx = vec![0i32; model_points];
    let mut ms1 = Vec::with_capacity(model_points);
    let mut ms2 = Vec::with_capacity(model_points);
    let mut iter = 0i32;
    while iter < niters {
        // getSubset(m1, m2, ms1, ms2, rng, 10000)
        let mut found = false;
        for _ in 0..10000 {
            ms1.clear();
            ms2.clear();
            for i in 0..model_points {
                let mut idx_i = rng.uniform(0, count as i32);
                while idx[..i].contains(&idx_i) {
                    idx_i = rng.uniform(0, count as i32);
                }
                idx[i] = idx_i;
                ms1.push(m1[idx_i as usize]);
                ms2.push(m2[idx_i as usize]);
            }
            if cb.check_subset(&ms1, &ms2, model_points) {
                found = true;
                break;
            }
        }
        if !found {
            if iter == 0 {
                return None;
            }
            break;
        }
        if let Some(model) = cb.run_kernel(&ms1, &ms2) {
            cb.compute_error(m1, m2, &model, &mut err);
            let mask: Vec<u8> = crate::parx::map_collect(&err[..], |&e| u8::from(e <= t));
            let good = mask.iter().filter(|&&f| f != 0).count();
            if good > max_good.max(model_points - 1) {
                max_good = good;
                niters = ransac_update_num_iters(confidence, (count - good) as f64 / count as f64, model_points as i32, niters);
                best = Some((model, mask));
            }
        }
        iter += 1;
    }
    if max_good > 0 { best.map(|(model, mask)| RansacResult { model, mask }) } else { None }
}

/// `compressElems`: keeps the masked elements, in order.
/// `scaleFor` of `fundam.cpp`: the factor that brings an entry to 1, unless it is too small.
fn scale_for(x: f64) -> f64 {
    if x.abs() > f64::from(f32::EPSILON) { 1.0 / x } else { 1.0 }
}

fn compress<T: Copy>(v: &[T], mask: &[u8]) -> Vec<T> {
    v.iter().zip(mask).filter(|(_, m)| **m != 0).map(|(p, _)| *p).collect()
}

// ------------------------------------------------------------------- homography

struct HomographyKernel;

impl Kernel for HomographyKernel {
    type P = P2;

    fn check_subset(&self, ms1: &[P2], ms2: &[P2], count: usize) -> bool {
        if have_collinear_points(ms1, count) || have_collinear_points(ms2, count) {
            return false;
        }
        if count == 4 {
            const TT: [[usize; 3]; 4] = [[0, 1, 2], [1, 2, 3], [0, 2, 3], [0, 1, 3]];
            let mut negative = 0;
            for t in TT {
                let m = |p: &[P2], k: usize, c: usize| f64::from(p[t[k]][c]);
                let a = [m(ms1, 0, 0), m(ms1, 0, 1), 1.0, m(ms1, 1, 0), m(ms1, 1, 1), 1.0, m(ms1, 2, 0), m(ms1, 2, 1), 1.0];
                let b = [m(ms2, 0, 0), m(ms2, 0, 1), 1.0, m(ms2, 1, 0), m(ms2, 1, 1), 1.0, m(ms2, 2, 0), m(ms2, 2, 1), 1.0];
                negative += i32::from(det3_matx(&a) * det3_matx(&b) < 0.0);
            }
            if negative != 0 && negative != 4 {
                return false;
            }
        }
        true
    }

    fn run_kernel(&self, big: &[P2], small: &[P2]) -> Option<Vec<f64>> {
        let count = big.len();
        let n = count as f64;
        let (mut cmx, mut cmy, mut cbx, mut cby) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for i in 0..count {
            cmx += f64::from(small[i][0]);
            cmy += f64::from(small[i][1]);
            cbx += f64::from(big[i][0]);
            cby += f64::from(big[i][1]);
        }
        cmx /= n;
        cmy /= n;
        cbx /= n;
        cby /= n;
        let (mut smx, mut smy, mut sbx, mut sby) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for i in 0..count {
            smx += (f64::from(small[i][0]) - cmx).abs();
            smy += (f64::from(small[i][1]) - cmy).abs();
            sbx += (f64::from(big[i][0]) - cbx).abs();
            sby += (f64::from(big[i][1]) - cby).abs();
        }
        if smx.abs() < f64::EPSILON || smy.abs() < f64::EPSILON || sbx.abs() < f64::EPSILON || sby.abs() < f64::EPSILON {
            return None;
        }
        smx = n / smx;
        smy = n / smy;
        sbx = n / sbx;
        sby = n / sby;
        let inv_hnorm = [1.0 / smx, 0.0, cmx, 0.0, 1.0 / smy, cmy, 0.0, 0.0, 1.0];
        let hnorm2 = [sbx, 0.0, -cbx * sbx, 0.0, sby, -cby * sby, 0.0, 0.0, 1.0];
        let mut ltl = [0f64; 81];
        for i in 0..count {
            let x = (f64::from(small[i][0]) - cmx) * smx;
            let y = (f64::from(small[i][1]) - cmy) * smy;
            let bx = (f64::from(big[i][0]) - cbx) * sbx;
            let by = (f64::from(big[i][1]) - cby) * sby;
            let lx = [bx, by, 1.0, 0.0, 0.0, 0.0, -x * bx, -x * by, -x];
            let ly = [0.0, 0.0, 0.0, bx, by, 1.0, -y * bx, -y * by, -y];
            crate::parx::chunks_mut_enum(&mut (ltl)[..], 9, |j, row_out| {
                if j >= 9 {
                    return;
                }
                for k in j..9 {
                    row_out[k] += lx[j] * lx[k] + ly[j] * ly[k];
                }
            });
        }
        for j in 0..9 {
            for k in 0..j {
                ltl[j * 9 + k] = ltl[k * 9 + j];
            }
        }
        // `eigen(LtL, W, V)` of an OpenCV built with Eigen, the engine's build; the Jacobi solver
        // of OpenCV's own code only when the QR iterations do not converge.
        let v = match crate::selfadjoint::eigen_symmetric(&ltl, 9) {
            Some((_, v)) => v,
            None => {
                let mut w = [0f64; 9];
                let mut v = vec![0f64; 81];
                jacobi(&mut ltl, 9, &mut w, Some(&mut v));
                v
            }
        };
        let mut h0 = [0f64; 9];
        h0.copy_from_slice(&v[72..81]);
        let htemp = gemm33(&inv_hnorm, &h0);
        let h0 = gemm33(&htemp, &hnorm2);
        let scale = scale_for(h0[8]);
        if (scale - 1.0).abs() < f64::EPSILON {
            return Some(h0.to_vec());
        }
        Some(crate::parx::map_collect(&h0[..], |h| h * scale + 0.0))
    }

    fn compute_error(&self, big: &[P2], small: &[P2], model: &[f64], err: &mut Vec<f32>) {
        let hf: Vec<f32> = model[..9].iter().map(|&h| h as f32).collect();
        err.clear();
        for (b, s) in big.iter().zip(small) {
            let ww = 1.0f32 / (hf[6] * b[0] + hf[7] * b[1] + hf[8]);
            let dx = (hf[0] * b[0] + hf[1] * b[1] + hf[2]) * ww - s[0];
            let dy = (hf[3] * b[0] + hf[4] * b[1] + hf[5]) * ww - s[1];
            err.push(dx * dx + dy * dy);
        }
    }
}

struct HomographyRefine<'a> {
    src: &'a [P2],
    dst: &'a [P2],
}

impl LmCallback for HomographyRefine<'_> {
    fn compute(&self, h: &[f64], err: &mut Vec<f64>, jac: Option<&mut Vec<f64>>) -> bool {
        err.clear();
        let mut jv = jac;
        if let Some(j) = jv.as_deref_mut() {
            j.clear();
        }
        for (s, d) in self.src.iter().zip(self.dst) {
            let (mx, my) = (f64::from(s[0]), f64::from(s[1]));
            let mut ww = h[6] * mx + h[7] * my + h[8];
            ww = if ww.abs() > f64::EPSILON { 1.0 / ww } else { 0.0 };
            let xi = (h[0] * mx + h[1] * my + h[2]) * ww;
            let yi = (h[3] * mx + h[4] * my + h[5]) * ww;
            err.push(xi - f64::from(d[0]));
            err.push(yi - f64::from(d[1]));
            if let Some(j) = jv.as_deref_mut() {
                // OpenCV 4.11 refines the nine entries (`HomographyRefineCallback`, `J.cols == 9`).
                j.extend_from_slice(&[mx * ww, my * ww, ww, 0.0, 0.0, 0.0, -mx * ww * xi, -my * ww * xi, -ww * xi]);
                j.extend_from_slice(&[0.0, 0.0, 0.0, mx * ww, my * ww, ww, -mx * ww * yi, -my * ww * yi, -ww * yi]);
            }
        }
        true
    }
}

/// `cv::findHomography(src, dst, RANSAC, threshold, mask, max_iters, confidence)`.
pub fn find_homography(src: &[P2], dst: &[P2], threshold: f64, max_iters: i32, confidence: f64) -> Option<RansacResult> {
    let npoints = src.len();
    if npoints < 4 || dst.len() != npoints {
        return None;
    }
    let threshold = if threshold <= 0.0 { 3.0 } else { threshold };
    let cb = HomographyKernel;
    let mut res = if npoints == 4 {
        RansacResult { model: cb.run_kernel(src, dst)?, mask: vec![1; 4] }
    } else {
        ransac_run(&cb, src, dst, 4, threshold, confidence, max_iters)?
    };
    if npoints > 4 {
        let s = compress(src, &res.mask);
        let d = compress(dst, &res.mask);
        if !s.is_empty() {
            if let Some(h) = cb.run_kernel(&s, &d) {
                res.model = h;
            }
            let mut h9 = [0f64; 9];
            h9.copy_from_slice(&res.model[..9]);
            lm_run(&HomographyRefine { src: &s, dst: &d }, &mut h9, 10);
            // `H.convertTo(H, H.type(), scaleFor(H.at<double>(2,2)))`.
            let scale = scale_for(h9[8]);
            for (m, h) in res.model.iter_mut().zip(h9) {
                *m = if (scale - 1.0).abs() < f64::EPSILON { h } else { h * scale + 0.0 };
            }
        }
    }
    Some(res)
}

// ------------------------------------------------------------------- affine models

struct Affine2DKernel;

fn affine_error(from: &[P2], to: &[P2], f: &[f64], err: &mut Vec<f32>) {
    let ff: Vec<f32> = f[..6].iter().map(|&v| v as f32).collect();
    err.clear();
    for (p, t) in from.iter().zip(to) {
        let a = ff[0] * p[0] + ff[1] * p[1] + ff[2] - t[0];
        let b = ff[3] * p[0] + ff[4] * p[1] + ff[5] - t[1];
        err.push(a * a + b * b);
    }
}

impl Kernel for Affine2DKernel {
    type P = P2;

    fn run_kernel(&self, from: &[P2], to: &[P2]) -> Option<Vec<f64>> {
        let g = |p: &[P2], i: usize, c: usize| f64::from(p[i][c]);
        let (x1, y1, x2, y2, x3, y3) = (g(from, 0, 0), g(from, 0, 1), g(from, 1, 0), g(from, 1, 1), g(from, 2, 0), g(from, 2, 1));
        let (bx1, by1, bx2, by2, bx3, by3) = (g(to, 0, 0), g(to, 0, 1), g(to, 1, 0), g(to, 1, 1), g(to, 2, 0), g(to, 2, 1));
        let d = 1.0 / (x1 * (y2 - y3) + x2 * (y3 - y1) + x3 * (y1 - y2));
        Some(vec![
            d * (bx1 * (y2 - y3) + bx2 * (y3 - y1) + bx3 * (y1 - y2)),
            d * (bx1 * (x3 - x2) + bx2 * (x1 - x3) + bx3 * (x2 - x1)),
            d * (bx1 * (x2 * y3 - x3 * y2) + bx2 * (x3 * y1 - x1 * y3) + bx3 * (x1 * y2 - x2 * y1)),
            d * (by1 * (y2 - y3) + by2 * (y3 - y1) + by3 * (y1 - y2)),
            d * (by1 * (x3 - x2) + by2 * (x1 - x3) + by3 * (x2 - x1)),
            d * (by1 * (x2 * y3 - x3 * y2) + by2 * (x3 * y1 - x1 * y3) + by3 * (x1 * y2 - x2 * y1)),
        ])
    }

    fn compute_error(&self, from: &[P2], to: &[P2], model: &[f64], err: &mut Vec<f32>) {
        affine_error(from, to, model, err);
    }

    fn check_subset(&self, ms1: &[P2], ms2: &[P2], count: usize) -> bool {
        !have_collinear_points(ms1, count) && !have_collinear_points(ms2, count)
    }
}

struct AffinePartial2DKernel;

impl Kernel for AffinePartial2DKernel {
    type P = P2;

    fn run_kernel(&self, from: &[P2], to: &[P2]) -> Option<Vec<f64>> {
        let g = |p: &[P2], i: usize, c: usize| f64::from(p[i][c]);
        let (x1, y1, x2, y2) = (g(from, 0, 0), g(from, 0, 1), g(from, 1, 0), g(from, 1, 1));
        let (bx1, by1, bx2, by2) = (g(to, 0, 0), g(to, 0, 1), g(to, 1, 0), g(to, 1, 1));
        let d = 1.0 / ((x1 - x2) * (x1 - x2) + (y1 - y2) * (y1 - y2));
        let s0 = d * ((bx1 - bx2) * (x1 - x2) + (by1 - by2) * (y1 - y2));
        let s1 = d * ((by1 - by2) * (x1 - x2) - (bx1 - bx2) * (y1 - y2));
        let s2 = d * ((by1 - by2) * (x1 * y2 - x2 * y1) - (bx1 * y2 - bx2 * y1) * (y1 - y2) - (bx1 * x2 - bx2 * x1) * (x1 - x2));
        let s3 = d * (-(bx1 - bx2) * (x1 * y2 - x2 * y1) - (by1 * x2 - by2 * x1) * (x1 - x2) - (by1 * y2 - by2 * y1) * (y1 - y2));
        Some(vec![s0, -s1, s2, s1, s0, s3])
    }

    fn compute_error(&self, from: &[P2], to: &[P2], model: &[f64], err: &mut Vec<f32>) {
        affine_error(from, to, model, err);
    }

    fn check_subset(&self, ms1: &[P2], ms2: &[P2], count: usize) -> bool {
        !have_collinear_points(ms1, count) && !have_collinear_points(ms2, count)
    }
}

struct Affine2DRefine<'a> {
    src: &'a [P2],
    dst: &'a [P2],
}

impl LmCallback for Affine2DRefine<'_> {
    fn compute(&self, h: &[f64], err: &mut Vec<f64>, jac: Option<&mut Vec<f64>>) -> bool {
        err.clear();
        let mut jv = jac;
        if let Some(j) = jv.as_deref_mut() {
            j.clear();
        }
        for (s, d) in self.src.iter().zip(self.dst) {
            let (mx, my) = (f64::from(s[0]), f64::from(s[1]));
            err.push(h[0] * mx + h[1] * my + h[2] - f64::from(d[0]));
            err.push(h[3] * mx + h[4] * my + h[5] - f64::from(d[1]));
            if let Some(j) = jv.as_deref_mut() {
                j.extend_from_slice(&[mx, my, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, mx, my, 1.0]);
            }
        }
        true
    }
}

struct AffinePartial2DRefine<'a> {
    src: &'a [P2],
    dst: &'a [P2],
}

impl LmCallback for AffinePartial2DRefine<'_> {
    fn compute(&self, h: &[f64], err: &mut Vec<f64>, jac: Option<&mut Vec<f64>>) -> bool {
        err.clear();
        let mut jv = jac;
        if let Some(j) = jv.as_deref_mut() {
            j.clear();
        }
        for (s, d) in self.src.iter().zip(self.dst) {
            let (mx, my) = (f64::from(s[0]), f64::from(s[1]));
            err.push(h[0] * mx - h[1] * my + h[2] - f64::from(d[0]));
            err.push(h[1] * mx + h[0] * my + h[3] - f64::from(d[1]));
            if let Some(j) = jv.as_deref_mut() {
                j.extend_from_slice(&[mx, -my, 1.0, 0.0, my, mx, 0.0, 1.0]);
            }
        }
        true
    }
}

/// `cv::estimateAffine2D(from, to, inliers, RANSAC, threshold, max_iters, confidence, refine_iters)`:
/// the 2x3 model.
pub fn estimate_affine_2d(
    from: &[P2],
    to: &[P2],
    threshold: f64,
    max_iters: i32,
    confidence: f64,
    refine_iters: i32,
) -> Option<RansacResult> {
    let count = from.len();
    let mut res = ransac_run(&Affine2DKernel, from, to, 3, threshold, confidence, max_iters)?;
    if count > 3 && refine_iters > 0 {
        let s = compress(from, &res.mask);
        let d = compress(to, &res.mask);
        if !s.is_empty() {
            lm_run(&Affine2DRefine { src: &s, dst: &d }, &mut res.model[..6], refine_iters);
        }
    }
    Some(res)
}

/// `cv::estimateAffinePartial2D(from, to, inliers, RANSAC, threshold, max_iters, confidence,
/// refine_iters)`: the 2x3 similarity model.
pub fn estimate_affine_partial_2d(
    from: &[P2],
    to: &[P2],
    threshold: f64,
    max_iters: i32,
    confidence: f64,
    refine_iters: i32,
) -> Option<RansacResult> {
    let count = from.len();
    let mut res = ransac_run(&AffinePartial2DKernel, from, to, 2, threshold, confidence, max_iters)?;
    if count > 2 && refine_iters > 0 {
        let s = compress(from, &res.mask);
        let d = compress(to, &res.mask);
        if !s.is_empty() {
            let h = &mut res.model;
            let mut hv = [h[0], h[3], h[2], h[5]];
            lm_run(&AffinePartial2DRefine { src: &s, dst: &d }, &mut hv, refine_iters);
            h[0] = hv[0];
            h[4] = hv[0];
            h[1] = -hv[1];
            h[2] = hv[2];
            h[3] = hv[1];
            h[5] = hv[3];
        }
    }
    Some(res)
}

// ------------------------------------------------------------------- translation

struct Translation3DKernel;

impl Kernel for Translation3DKernel {
    type P = P3;

    fn run_kernel(&self, from: &[P3], to: &[P3]) -> Option<Vec<f64>> {
        let mut t = [0f64; 3];
        for i in 0..4 {
            for c in 0..3 {
                t[c] = t[c] + f64::from(to[i][c]) - f64::from(from[i][c]);
            }
        }
        let q = f64::from(1.0f32 / 4.0);
        Some(crate::parx::map_collect(&t[..], |v| v * q))
    }

    fn compute_error(&self, from: &[P3], to: &[P3], f: &[f64], err: &mut Vec<f32>) {
        err.clear();
        for (p, t) in from.iter().zip(to) {
            let a = f[0] + f64::from(p[0]) - f64::from(t[0]);
            let b = f[1] + f64::from(p[1]) - f64::from(t[1]);
            let c = f[2] + f64::from(p[2]) - f64::from(t[2]);
            err.push((a * a + b * b + c * c) as f32);
        }
    }

    fn check_subset(&self, _ms1: &[P3], _ms2: &[P3], _count: usize) -> bool {
        true
    }
}

/// `cv::estimateTranslation3D(from, to, out, inliers, threshold, confidence)` (1000 RANSAC
/// iterations, the registrator default): the 1x3 translation.
pub fn estimate_translation_3d(from: &[P3], to: &[P3], threshold: f64, confidence: f64) -> Option<RansacResult> {
    let threshold = if threshold <= 0.0 { 3.0 } else { threshold };
    let eps = f64::EPSILON;
    let confidence = if confidence < eps || confidence > 1.0 - eps { 0.99 } else { confidence };
    ransac_run(&Translation3DKernel, from, to, 4, threshold, confidence, 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Vec<P2> {
        (0..40).map(|i| [(i * 37 % 400) as f32 + 0.25, (i * 91 % 300) as f32 + 0.5]).collect()
    }

    #[test]
    fn homography_recovers_transform() {
        let src = grid();
        let h = [1.01, 0.02, 5.0, -0.015, 0.99, -3.0, 1e-6, -2e-6, 1.0];
        let dst: Vec<P2> = src
            .iter()
            .map(|p| {
                let (x, y) = (f64::from(p[0]), f64::from(p[1]));
                let w = h[6] * x + h[7] * y + 1.0;
                [((h[0] * x + h[1] * y + h[2]) / w) as f32, ((h[3] * x + h[4] * y + h[5]) / w) as f32]
            })
            .collect();
        let r = find_homography(&src, &dst, 3.0, 2000, 0.995).unwrap_or(RansacResult { model: vec![], mask: vec![] });
        assert_eq!(r.mask.iter().filter(|&&m| m != 0).count(), 40);
        for (k, (got, want)) in r.model.iter().zip(&h).take(8).enumerate() {
            assert!((got - want).abs() < 1e-4 * want.abs().max(1e-2), "{k}: {got} vs {want}");
        }
    }

    #[test]
    fn affine_models() {
        let src = grid();
        let dst: Vec<P2> = src.iter().map(|p| [0.98 * p[0] - 0.05 * p[1] + 7.0, 0.05 * p[0] + 0.98 * p[1] - 2.0]).collect();
        let a = estimate_affine_2d(&src, &dst, 3.0, 2000, 0.99, 10).unwrap_or(RansacResult { model: vec![0.0; 6], mask: vec![] });
        assert!((a.model[0] - 0.98).abs() < 1e-5 && (a.model[2] - 7.0).abs() < 1e-3);
        let s = estimate_affine_partial_2d(&src, &dst, 3.0, 2000, 0.99, 10).unwrap_or(RansacResult { model: vec![0.0; 6], mask: vec![] });
        assert!((s.model[3] - 0.05).abs() < 1e-5 && (s.model[5] + 2.0).abs() < 1e-3);
        let f3: Vec<P3> = src.iter().map(|p| [p[0], p[1], 0.0]).collect();
        let t3: Vec<P3> = src.iter().map(|p| [p[0] + 1.5, p[1] - 2.25, 0.0]).collect();
        let t = estimate_translation_3d(&f3, &t3, 8.0, 3.0).unwrap_or(RansacResult { model: vec![0.0; 3], mask: vec![] });
        assert!((t.model[0] - 1.5).abs() < 1e-6 && (t.model[1] + 2.25).abs() < 1e-6);
    }
}
