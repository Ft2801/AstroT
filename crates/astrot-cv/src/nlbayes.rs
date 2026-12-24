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

use rayon::prelude::*;

/// Dimensions of a channel-planar float image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NlbImageSize {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
}

impl NlbImageSize {
    #[inline]
    fn wh(&self) -> usize {
        self.width * self.height
    }
    #[inline]
    fn whc(&self) -> usize {
        self.wh() * self.channels
    }
}

/// Parameters of one NL-Bayes step (`nlbParams` of NlBayes.h).
#[derive(Debug, Clone)]
pub struct NlbParams {
    pub sigma: f32,
    pub size_patch: usize,
    pub n_similar_patches: usize,
    pub size_search_window: usize,
    pub boundary: usize,
    pub offset: usize,
    pub use_homogeneous_area: bool,
    pub gamma: f32,
    pub beta: f32,
    pub tau: f32,
    pub is_first_step: bool,
    pub do_paste_boost: bool,
}

/// `initializeNlbParameters` of NlBayes.cpp, with the exact threshold structure.
pub fn initialize_nlb_parameters(sigma: f32, size: NlbImageSize, use_area1: bool, use_area2: bool) -> (NlbParams, NlbParams) {
    let (size_patch1, size_patch2, n_sim1, n_sim2, beta1, beta2);
    if size.channels == 1 {
        size_patch1 = if sigma < 30.0 { 5 } else { 7 };
        size_patch2 = 5;
        n_sim1 = if sigma < 10.0 {
            35
        } else if sigma < 30.0 {
            45
        } else if sigma < 80.0 {
            90
        } else {
            100
        };
        n_sim2 = if sigma < 20.0 {
            15
        } else if sigma < 40.0 {
            25
        } else if sigma < 80.0 {
            30
        } else {
            45
        };
        beta1 = if sigma < 15.0 {
            1.1
        } else if sigma < 70.0 {
            1.0
        } else {
            0.9
        };
        beta2 = if sigma < 15.0 {
            1.1
        } else if sigma < 35.0 {
            1.0
        } else {
            0.9
        };
    } else {
        size_patch1 = if sigma < 20.0 {
            3
        } else if sigma < 50.0 {
            5
        } else {
            7
        };
        size_patch2 = if sigma < 50.0 {
            3
        } else if sigma < 70.0 {
            5
        } else {
            7
        };
        n_sim1 = size_patch1 * size_patch1 * 3;
        n_sim2 = size_patch2 * size_patch2 * 3;
        beta1 = 1.0;
        beta2 = if sigma < 50.0 { 1.2 } else { 1.0 };
    }
    let mut step1 = NlbParams {
        sigma,
        size_patch: size_patch1,
        n_similar_patches: n_sim1,
        size_search_window: 0,
        boundary: 0,
        offset: size_patch1 / 2,
        use_homogeneous_area: use_area1,
        gamma: 1.05,
        beta: beta1,
        tau: 0.0,
        is_first_step: true,
        do_paste_boost: true,
    };
    let mut step2 = NlbParams {
        sigma,
        size_patch: size_patch2,
        n_similar_patches: n_sim2,
        size_search_window: 0,
        boundary: 0,
        offset: size_patch2 / 2,
        use_homogeneous_area: use_area2,
        gamma: 1.05,
        beta: beta2,
        tau: 16.0 * (size_patch2 * size_patch2 * size.channels) as f32,
        is_first_step: false,
        do_paste_boost: true,
    };
    let mut sw1 = step1.n_similar_patches / 2;
    if sw1.is_multiple_of(2) {
        sw1 += 1;
    }
    step1.size_search_window = sw1;
    let mut sw2 = step2.n_similar_patches / 2;
    if sw2.is_multiple_of(2) {
        sw2 += 1;
    }
    step2.size_search_window = sw2;
    step1.boundary = (1.5f32 * sw1 as f32) as usize;
    step2.boundary = (1.5f32 * sw2 as f32) as usize;
    (step1, step2)
}

/// `sanitize` of NlBayes.cpp: NaN/inf repaired from the previous pixel (row wrap goes up
/// one row, first pixel gets EPSILON), values below zero become EPSILON. Port note: the
/// reference `error` counter is sticky once set (every later pixel is "repaired"), the
/// loop reproduces that literally.
pub fn sanitize(input: &[f32], size: NlbImageSize) -> Vec<f32> {
    const EPSILON: f32 = 1.0e-29;
    let mut out = input.to_vec();
    let mut error = false;
    for i in 0..out.len() {
        let x = i % size.width;
        if out[i].is_nan() || out[i].is_infinite() {
            error = true;
        }
        if error {
            if i == 0 {
                out[i] = EPSILON;
            } else if x < size.width - 1 {
                out[i] = out[i - 1];
            } else if x == 0 {
                out[i] = out[i - size.width];
            }
        }
        if out[i] < 0.0 {
            out[i] = EPSILON.max(out[i]);
        }
    }
    out
}

/// `transformColorSpace` of Utilities.cpp: no-op for mono; RGB<->YUV (orthonormal) and
/// the 4-channel Gr-R-B-Gb form for CFA work. Channel-planar layout.
pub fn transform_color_space(im: &mut [f32], size: NlbImageSize, forward: bool) {
    if size.channels == 1 {
        return;
    }
    let wh = size.wh();
    let chnls = size.channels;
    let mut tmp = vec![0.0f32; wh * chnls];
    if forward {
        if chnls == 3 {
            let (red, green, blue) = (0usize, wh, wh * 2);
            let a = 1.0f32 / 3.0f32.sqrt();
            let b = 1.0f32 / 2.0f32.sqrt();
            let c = 2.0 * a * 2.0f32.sqrt();
            for k in 0..wh {
                tmp[k + red] = a * (im[k + red] + im[k + green] + im[k + blue]);
                tmp[k + green] = b * (im[k + red] - im[k + blue]);
                tmp[k + blue] = c * (0.25 * im[k + red] - 0.5 * im[k + green] + 0.25 * im[k + blue]);
            }
        } else {
            let (gr, rr, bb, gb) = (0usize, wh, wh * 2, wh * 3);
            let a = 0.5f32;
            let b = 1.0f32 / 2.0f32.sqrt();
            for k in 0..wh {
                tmp[k + gr] = a * (im[k + gr] + im[k + rr] + im[k + bb] + im[k + gb]);
                tmp[k + rr] = b * (im[k + rr] - im[k + bb]);
                tmp[k + bb] = a * (-im[k + gr] + im[k + rr] + im[k + bb] - im[k + gb]);
                tmp[k + gb] = b * (-im[k + gr] + im[k + gb]);
            }
        }
    } else if chnls == 3 {
        let (red, green, blue) = (0usize, wh, wh * 2);
        let a = 1.0f32 / 3.0f32.sqrt();
        let b = 1.0f32 / 2.0f32.sqrt();
        let c = a / b;
        for k in 0..wh {
            tmp[k + red] = a * im[k + red] + b * im[k + green] + c * 0.5 * im[k + blue];
            tmp[k + green] = a * im[k + red] - c * im[k + blue];
            tmp[k + blue] = a * im[k + red] - b * im[k + green] + c * 0.5 * im[k + blue];
        }
    } else {
        let (gr, rr, bb, gb) = (0usize, wh, wh * 2, wh * 3);
        let a = 0.5f32;
        let b = 1.0f32 / 2.0f32.sqrt();
        for k in 0..wh {
            tmp[k + gr] = a * im[k + gr] - a * im[k + bb] - b * im[k + gb];
            tmp[k + rr] = a * im[k + gr] + b * im[k + rr] + a * im[k + bb];
            tmp[k + bb] = a * im[k + gr] - b * im[k + rr] + a * im[k + bb];
            tmp[k + gb] = a * im[k + gr] - a * im[k + bb] + b * im[k + gb];
        }
    }
    im.copy_from_slice(&tmp);
}

/// `determineFactor` of Utilities.cpp: n = a*b with a,b as close as possible, a >= b.
fn determine_factor(n: usize) -> (usize, usize) {
    if n == 1 {
        return (1, 1);
    }
    let mut b = 2;
    while !n.is_multiple_of(b) {
        b += 1;
    }
    let mut a = n / b;
    let mut b2 = b;
    if b2 > a {
        a = b2;
        b2 = n / a;
    }
    (a, b2)
}

/// `addBoundary` of LibImages.cpp: mirror on the right and on the bottom only (the
/// target starts at the origin, so the top-left pixels keep their own values).
fn add_boundary(src: &[f32], src_size: NlbImageSize, dst_size: NlbImageSize) -> Vec<f32> {
    let (width, height, chnls) = (src_size.width, src_size.height, src_size.channels);
    let (w, h) = (dst_size.width, dst_size.height);
    let mut out = vec![0.0f32; chnls * h * w];
    for c in 0..chnls {
        let dc1 = c * width * height;
        let dc2 = c * w * h;
        crate::parx::simd(|| {
            for i in 0..height {
                for j in 0..width {
                    out[dc2 + i * w + j] = src[dc1 + i * width + j];
                }
            }
        });
        crate::parx::simd(|| {
            for i in 0..height {
                for j in width..w {
                    out[dc2 + i * w + j] = out[dc2 + i * w + mirrored(j, width)];
                }
            }
        });
        for i in height..h {
            for j in 0..w {
                out[dc2 + i * w + j] = out[dc2 + mirrored(i, height) * w + j];
            }
        }
    }
    out
}

/// Position `i` past the end of a side of `n` samples, mirrored back into it; a border wider than
/// the side is mirrored as many times as it takes.
fn mirrored(i: usize, n: usize) -> usize {
    let k = i % (2 * n);
    if k < n { k } else { 2 * n - k - 1 }
}

/// `removeBoundary` of LibImages.cpp.
fn remove_boundary(src: &[f32], dst_size: NlbImageSize, src_size: NlbImageSize) -> Vec<f32> {
    let (width, height, chnls) = (dst_size.width, dst_size.height, dst_size.channels);
    let (w, h) = (src_size.width, src_size.height);
    let mut out = vec![0.0f32; chnls * height * width];
    let mut k = 0;
    for c in 0..chnls {
        let dc = c * w * h;
        crate::parx::simd(|| {
            for i in 0..height {
                for j in 0..width {
                    out[k] = src[dc + i * w + j];
                    k += 1;
                }
            }
        });
    }
    out
}

/// `symetrizeImage(..., forward=true)` of LibImages.cpp: add a mirrored border of size
/// `border` on all four sides, in the exact loop order of the reference.
fn symetrize_forward(src: &[f32], size: NlbImageSize, border: usize) -> (Vec<f32>, NlbImageSize) {
    let w1 = size.width;
    let h1 = size.height;
    let w2 = w1 + 2 * border;
    let h2 = h1 + 2 * border;
    let chnls = size.channels;
    let mut out = vec![0.0f32; chnls * w2 * h2];
    for c in 0..chnls {
        // Center
        let mut dc1 = c * w1 * h1;
        let base_dc2 = c * w2 * h2 + border * (w2 + 1);
        for i in 0..h1 {
            for j in 0..w1 {
                out[base_dc2 + i * w2 + j] = src[dc1];
                dc1 += 1;
            }
        }
        // Top and bottom
        let row0 = c * w2 * h2 + border;
        for dc2 in row0..(row0 + w1) {
            for i in 0..border {
                out[dc2 + i * w2] = out[dc2 + (2 * border - i - 1) * w2];
                out[dc2 + (h2 - i - 1) * w2] = out[dc2 + (h2 - 2 * border + i) * w2];
            }
        }
        // Right and left
        let dc2 = c * w2 * h2;
        for i in 0..h2 {
            let di = dc2 + i * w2;
            for j in 0..border {
                out[di + j] = out[di + 2 * border - j - 1];
                out[di + w2 - j - 1] = out[di + w2 - 2 * border + j];
            }
        }
    }
    (out, NlbImageSize { width: w2, height: h2, channels: chnls })
}

/// `subDivide` of LibImages.cpp: split into `nb` sub-images (a power of two is expected
/// by the reference but not required), each expanded by `boundary` on every side.
fn sub_divide(im: &[f32], size: NlbImageSize, boundary: usize, nb: usize) -> (Vec<Vec<f32>>, NlbImageSize) {
    let (n_w, n_h) = determine_factor(nb);
    let w_tmp = (size.width as f32 / n_w as f32).ceil() as usize;
    let h_tmp = (size.height as f32 / n_h as f32).ceil() as usize;
    let tmp_size = NlbImageSize { width: n_w * w_tmp, height: n_h * h_tmp, channels: size.channels };
    let im_tmp = add_boundary(im, size, tmp_size);
    let (im_sym, sym_size) = symetrize_forward(&im_tmp, tmp_size, boundary);
    let sub_size = NlbImageSize { width: w_tmp + 2 * boundary, height: h_tmp + 2 * boundary, channels: size.channels };
    let mut subs = Vec::with_capacity(nb);
    let mut n = 0;
    for p in 0..n_h {
        for q in 0..n_w {
            n += 1;
            let _ = n;
            let mut sub = vec![0.0f32; sub_size.whc()];
            let mut k = 0;
            for c in 0..size.channels {
                let dc = c * sym_size.wh() + p * h_tmp * sym_size.width + w_tmp * q;
                for i in 0..sub_size.height {
                    for j in 0..sub_size.width {
                        sub[k] = im_sym[dc + i * sym_size.width + j];
                        k += 1;
                    }
                }
            }
            subs.push(sub);
        }
    }
    (subs, sub_size)
}

/// `subBuild` of LibImages.cpp.
fn sub_build(subs: &[Vec<f32>], out_size: NlbImageSize, sub_size: NlbImageSize, boundary: usize) -> Vec<f32> {
    let (n_w, n_h) = determine_factor(subs.len());
    let h_tmp = sub_size.height - 2 * boundary;
    let w_tmp = sub_size.width - 2 * boundary;
    let tmp_size = NlbImageSize { width: w_tmp * n_w, height: h_tmp * n_h, channels: out_size.channels };
    let mut im_tmp = vec![0.0f32; tmp_size.whc()];
    let mut n = 0;
    for p in 0..n_h {
        for q in 0..n_w {
            for c in 0..out_size.channels {
                let dc = c * tmp_size.wh() + p * h_tmp * tmp_size.width + q * w_tmp;
                let dc_s = c * sub_size.wh() + boundary * sub_size.width + boundary;
                for i in 0..h_tmp {
                    for j in 0..w_tmp {
                        im_tmp[dc + i * tmp_size.width + j] = subs[n][dc_s + i * sub_size.width + j];
                    }
                }
            }
            n += 1;
        }
    }
    remove_boundary(&im_tmp, out_size, tmp_size)
}

// ----------------------------------------------------------------------------
// LibMatrix.cpp
// ----------------------------------------------------------------------------

/// `transposeMatrix`: in-place transpose of a row-major square matrix.
pub fn transpose_matrix(mat: &mut [f32], n: usize) {
    for i in 0..n.saturating_sub(1) {
        let p0 = i * (n + 1) + 1;
        let q0 = i * (n + 1) + n;
        let (mut p, mut q) = (p0, q0);
        for _ in 0..(n - 1 - i) {
            mat.swap(p, q);
            p += 1;
            q += n;
        }
    }
}

/// `inverseMatrix`: Cholesky-based inversion of a symmetric positive definite matrix,
/// in place, in the exact operation order of the ccmath-derived reference.
/// Returns `false` when a non-positive pivot is found (`EXIT_FAILURE`).
pub fn inverse_matrix(mat: &mut [f32], n: usize) -> bool {
    for j in 0..n {
        let p = j * n + j;
        let mut acc = mat[p];
        for &m in &mat[(j * n)..p] {
            acc -= m * m;
        }
        mat[p] = acc;
        if mat[p] <= 0.0 {
            return false;
        }
        mat[p] = mat[p].sqrt();
        for k in (j + 1)..n {
            let q = p + (k - j) * n;
            let mut z = 0.0f32;
            let mut r = j * n;
            let mut s = k * n;
            while r < p {
                z += mat[r] * mat[s];
                r += 1;
                s += 1;
            }
            mat[q] -= z;
            mat[q] /= mat[p];
        }
    }
    transpose_matrix(mat, n);
    for j in 0..n {
        let p = j * n + j;
        mat[p] = 1.0 / mat[p];
        let mut q = j;
        let mut t = 0usize;
        while q < p {
            let mut z = 0.0f32;
            let mut s = q;
            let mut r = t;
            while s < p {
                z -= mat[s] * mat[r];
                s += n;
                r += 1;
            }
            mat[q] = z * mat[p];
            t += n + 1;
            q += n;
        }
    }
    for j in 0..n {
        let p = j * n + j;
        let mut q = j;
        let mut t = p - j;
        while q <= p {
            let mut z = 0.0f32;
            let mut k = j;
            let mut r = p;
            let mut s = q;
            while k < n {
                z += mat[r] * mat[s];
                k += 1;
                r += 1;
                s += 1;
            }
            mat[t] = z;
            mat[q] = z;
            q += n;
            t += 1;
        }
    }
    true
}

/// `covarianceMatrix` of LibMatrix.cpp.
#[inline]
fn covariance_matrix(patches: &[f32], cov: &mut [f32], nb: usize, patch_n: usize) {
    let coef = 1.0f32 / nb as f32;
    for i in 0..patch_n {
        let row_i = &patches[i * nb..(i + 1) * nb];
        for j in 0..=i {
            let row_j = &patches[j * nb..(j + 1) * nb];
            let mut val = 0.0f32;
            for k in 0..nb {
                val += row_i[k] * row_j[k];
            }
            let c = val * coef;
            cov[i * patch_n + j] = c;
            cov[i + j * patch_n] = c;
        }
    }
}

/// `productMatrix` of LibMatrix.cpp: out = A * B with column-wise inner structure.
#[inline]
fn product_matrix(out: &mut [f32], a: &[f32], b: &[f32], q0: &mut [f32], n: usize, m: usize, l: usize) {
    for i in 0..l {
        for k in 0..m {
            q0[k] = b[i + k * l];
        }
        for j in 0..n {
            let a_row = &a[j * m..(j + 1) * m];
            let mut z = 0.0f32;
            for k in 0..m {
                z += a_row[k] * q0[k];
            }
            out[j * l + i] = z;
        }
    }
}

// ----------------------------------------------------------------------------
// Utilities.cpp helpers
// ----------------------------------------------------------------------------

/// `centerData`: subtract per-column means of a (rows x cols) patch-set matrix.
#[inline]
fn center_data(group: &mut [f32], baricenter: &mut [f32], rows: usize, cols: usize) {
    let inv = 1.0f32 / rows as f32;
    for j in 0..cols {
        let col = &mut group[j * rows..(j + 1) * rows];
        let mut sum = 0.0f32;
        for &v in col.iter() {
            sum += v;
        }
        let mean = sum * inv;
        baricenter[j] = mean;
        for v in col.iter_mut() {
            *v -= mean;
        }
    }
}

/// `computeStdDeviation`: Bessel-corrected variance per channel, averaged over channels
/// (the reference returns this "sigma" without the root, exactly as in Utilities.cpp).
fn compute_std_deviation(set: &[f32], sp: usize, n_simp: usize, n_channels: usize) -> f32 {
    let mut sigma = 0.0f32;
    for c in 0..n_channels {
        let mut mean = 0.0f32;
        let mut std_ = 0.0f32;
        for n in 0..n_simp {
            for k in 0..sp {
                let value = set[k + c * sp + n * sp * n_channels];
                mean += value;
                std_ += value * value;
            }
        }
        sigma += (std_ - mean * mean / (sp * n_simp) as f32) / (sp * n_simp - 1) as f32;
    }
    sigma / n_channels as f32
}

// ----------------------------------------------------------------------------
// NlBayes.cpp processing
// ----------------------------------------------------------------------------

struct MatBuffers {
    group3d_transpose: Vec<f32>,
    baricenter: Vec<f32>,
    cov_mat: Vec<f32>,
    q0: Vec<f32>,
}

// ---------------------------------------------------------------------------
// Exact libstdc++ partial_sort emulation (stl_heap.h): make_heap + heap_select
// + sort_heap with the pair comparator on `.first` only, like `comparaisonFirst`.
// The C++ reference's patch selection order on equal distances is whatever these
// heap operations produce; replicating them keeps the groups bit-reproducible.
// ---------------------------------------------------------------------------

fn comp_first(a: &(f32, usize), b: &(f32, usize)) -> bool {
    a.0 < b.0
}

fn push_heap(heap: &mut [(f32, usize)], hole_index: usize, top_index: usize, value: (f32, usize)) {
    let mut hole = hole_index;
    let mut parent = (hole.wrapping_sub(1)) / 2;
    while hole > top_index && comp_first(&heap[parent], &value) {
        heap[hole] = heap[parent];
        hole = parent;
        parent = (hole.wrapping_sub(1)) / 2;
    }
    heap[hole] = value;
}

fn adjust_heap(heap: &mut [(f32, usize)], hole_index: usize, len: usize, value: (f32, usize)) {
    let top_index = hole_index;
    let mut hole = hole_index;
    let mut second_child = hole_index;
    while second_child < (len - 1) / 2 {
        second_child = 2 * (second_child + 1);
        if comp_first(&heap[second_child], &heap[second_child - 1]) {
            second_child -= 1;
        }
        heap[hole] = heap[second_child];
        hole = second_child;
    }
    if (len & 1) == 0 && second_child == (len - 2) / 2 {
        second_child = 2 * (second_child + 1);
        heap[hole] = heap[second_child - 1];
        hole = second_child - 1;
    }
    push_heap(heap, hole, top_index, value);
}

fn make_heap(heap: &mut [(f32, usize)]) {
    let len = heap.len();
    if len < 2 {
        return;
    }
    let mut parent = (len - 2) / 2;
    loop {
        let value = heap[parent];
        adjust_heap(heap, parent, len, value);
        if parent == 0 {
            return;
        }
        parent -= 1;
    }
}

fn pop_heap(heap: &mut [(f32, usize)], last: usize, result: usize) {
    let value = heap[result];
    heap[result] = heap[0];
    adjust_heap(heap, 0, last, value);
}

fn sort_heap(heap: &mut [(f32, usize)], mut last: usize) {
    while last > 1 {
        last -= 1;
        pop_heap(heap, last, last);
    }
}

/// `std::partial_sort(first, middle=first+n, last)` of libstdc++: the n smallest
/// elements (by `.first`) end up of fully sorted in the first n positions.
fn glibc_partial_sort(distance: &mut [(f32, usize)], n: usize) {
    if n == 0 || distance.len() < 2 {
        return;
    }
    let middle = n.min(distance.len());
    make_heap(&mut distance[..middle]);
    for i in middle..distance.len() {
        if comp_first(&distance[i], &distance[0]) {
            // __pop_heap(first, middle, i)
            let value = distance[i];
            distance[i] = distance[0];
            adjust_heap(&mut distance[..middle], 0, middle, value);
        }
    }
    sort_heap(&mut distance[..middle], middle);
}

/// `estimateSimilarPatchesStep1`: distances measured on the first channel only (the Y
/// channel after the colour transform), partial sort of the n_similar_patches best.
#[inline]
fn estimate_similar_patches_step1(
    im: &[f32],
    group3d: &mut [Vec<f32>],
    index: &mut [usize],
    distance: &mut Vec<(f32, usize)>,
    ij: usize,
    size: NlbImageSize,
    params: &NlbParams,
) {
    let (sw, sp) = (params.size_search_window, params.size_patch);
    let width = size.width;
    let chnls = size.channels;
    let wh = width * size.height;
    let ind = ij - (sw - 1) * (width + 1) / 2;
    let n_sim_p = params.n_similar_patches;
    distance.clear();
    for i in 0..sw {
        for j in 0..sw {
            let k = i * width + j + ind;
            let mut diff = 0.0f32;
            for p in 0..sp {
                for q in 0..sp {
                    let tv = im[ij + p * width + q] - im[k + p * width + q];
                    diff += tv * tv;
                }
            }
            distance.push((diff, k));
        }
    }
    glibc_partial_sort(distance, n_sim_p);
    for n in 0..n_sim_p {
        index[n] = distance[n].1;
    }
    for (c, g) in group3d.iter_mut().enumerate().take(chnls) {
        let mut k = 0usize;
        for p in 0..sp {
            for q in 0..sp {
                for item in index.iter().take(n_sim_p) {
                    g[k] = im[*item + p * width + q + c * wh];
                    k += 1;
                }
            }
        }
    }
}

/// `estimateSimilarPatchesStep2`: distances on ALL channels of the basic image; the
/// threshold is max(tau, distance of the nSP-th best) and only nearer patches kept.
/// Returns the number of kept patches.
#[allow(clippy::too_many_arguments)]
#[inline]
fn estimate_similar_patches_step2(
    noisy: &[f32],
    basic: &[f32],
    group_noisy: &mut [f32],
    group_basic: &mut [f32],
    index: &mut [usize],
    distance: &mut Vec<(f32, usize)>,
    ij: usize,
    size: NlbImageSize,
    params: &NlbParams,
) -> usize {
    let width = size.width;
    let chnls = size.channels;
    let wh = size.wh();
    let sp = params.size_patch;
    let sw = params.size_search_window;
    let ind = ij - (sw - 1) * (width + 1) / 2;
    distance.clear();
    for i in 0..sw {
        for j in 0..sw {
            let k = i * width + j + ind;
            let mut diff = 0.0f32;
            for c in 0..chnls {
                let dc = c * wh;
                for p in 0..sp {
                    for q in 0..sp {
                        let tv = basic[dc + ij + p * width + q] - basic[dc + k + p * width + q];
                        diff += tv * tv;
                    }
                }
            }
            distance.push((diff, k));
        }
    }
    glibc_partial_sort(distance, params.n_similar_patches);
    let threshold = params.tau.max(distance[params.n_similar_patches - 1].0);
    let mut n_sim_p = 0usize;
    for &(d, k) in distance.iter() {
        if d < threshold {
            index[n_sim_p] = k;
            n_sim_p += 1;
        }
    }
    let mut k = 0usize;
    for c in 0..chnls {
        for p in 0..sp {
            for q in 0..sp {
                for item in index.iter().take(n_sim_p) {
                    group_noisy[k] = noisy[c * wh + *item + p * width + q];
                    group_basic[k] = basic[c * wh + *item + p * width + q];
                    k += 1;
                }
            }
        }
    }
    n_sim_p
}

/// `computeHomogeneousAreaStep1`.
fn compute_homogeneous_area_step1(group3d: &mut [Vec<f32>], sp: usize, n_sim: usize, threshold: f32, chnls: usize) -> bool {
    let n = sp * sp * n_sim;
    let mut std_dev = 0.0f32;
    for g in group3d.iter().take(chnls) {
        std_dev += compute_std_deviation(g, sp * sp, n_sim, 1);
    }
    if std_dev < threshold {
        for g in group3d.iter_mut().take(chnls) {
            let mut mean = 0.0f32;
            for &v in g[..n].iter() {
                mean += v;
            }
            mean /= n as f32;
            g[..n].fill(mean);
        }
        return true;
    }
    false
}

/// `computeHomogeneousAreaStep2`.
fn compute_homogeneous_area_step2(noisy: &[f32], basic: &mut [f32], sp: usize, n_sim: usize, threshold: f32, chnls: usize) -> bool {
    let sp2 = sp * sp;
    let spc = sp2 * chnls;
    let std_dev = compute_std_deviation(noisy, sp2, n_sim, chnls);
    if std_dev < threshold {
        for c in 0..chnls {
            let mut mean = 0.0f32;
            for n in 0..n_sim {
                let base = n * spc + c * sp2;
                for &v in &basic[base..base + sp2] {
                    mean += v;
                }
            }
            mean /= (sp2 * n_sim) as f32;
            for n in 0..n_sim {
                let base = n * spc + c * sp2;
                basic[base..base + sp2].fill(mean);
            }
        }
        return true;
    }
    false
}

/// `computeBayesEstimateStep1`: per channel, covariance of centered patches, invert,
/// Wiener-like shrink with valDiag = beta*sigma^2.
fn compute_bayes_estimate_step1(group3d: &mut [Vec<f32>], mat: &mut MatBuffers, params: &NlbParams, inverse_failed: &mut usize) {
    let chnls = group3d.len();
    let n_sim = params.n_similar_patches;
    let sp2 = params.size_patch * params.size_patch;
    let val_diag = params.beta * params.sigma * params.sigma;
    for g in group3d.iter_mut().take(chnls) {
        center_data(g, &mut mat.baricenter, n_sim, sp2);
        covariance_matrix(g, &mut mat.cov_mat, n_sim, sp2);
        // A channel that holds next to nothing beside the noise is flat: a mono frame with a tint
        // has such a colour channel, whose rounding the inverse would blow up. It stays as it is.
        let trace: f32 = (0..sp2).map(|k| mat.cov_mat[k * sp2 + k]).sum();
        if trace > val_diag * sp2 as f32 * 1.0e-6 && inverse_matrix(&mut mat.cov_mat, sp2) {
            product_matrix(&mut mat.group3d_transpose, &mat.cov_mat, g, &mut mat.q0, sp2, sp2, n_sim);
            for (v, t) in g.iter_mut().zip(mat.group3d_transpose.iter()).take(sp2 * n_sim) {
                *v -= val_diag * t;
            }
        } else {
            *inverse_failed += 1;
        }
        let mut k = 0usize;
        for j in 0..sp2 {
            for _ in 0..n_sim {
                g[k] += mat.baricenter[j];
                k += 1;
            }
        }
    }
}

/// `computeBayesEstimateStep2`.
#[inline]
fn compute_bayes_estimate_step2(
    noisy: &mut [f32],
    basic: &mut [f32],
    mat: &mut MatBuffers,
    params: &NlbParams,
    chnls: usize,
    n_sim: usize,
    inverse_failed: &mut usize,
) {
    let diag_val = params.beta * params.sigma * params.sigma;
    let spc = params.size_patch * params.size_patch * chnls;
    center_data(basic, &mut mat.baricenter, n_sim, spc);
    center_data(noisy, &mut mat.baricenter, n_sim, spc);
    covariance_matrix(basic, &mut mat.cov_mat, n_sim, spc);
    for k in 0..spc {
        mat.cov_mat[k * spc + k] += diag_val;
    }
    if inverse_matrix(&mut mat.cov_mat, spc) {
        product_matrix(basic, &mat.cov_mat, noisy, &mut mat.q0, spc, spc, n_sim);
        for (basic_at, &noisy_at) in basic[..spc * n_sim].iter_mut().zip(noisy[..spc * n_sim].iter()) {
            *basic_at = noisy_at - diag_val * (*basic_at);
        }
    } else {
        *inverse_failed += 1;
    }
    let mut k = 0usize;
    for j in 0..spc {
        for _ in 0..n_sim {
            basic[k] += mat.baricenter[j];
            k += 1;
        }
    }
}

/// `computeAggregationStep1` with the paste trick.
#[allow(clippy::too_many_arguments)]
fn compute_aggregation_step1(
    im: &mut [f32],
    weight: &mut [f32],
    mask: &mut [bool],
    group3d: &[Vec<f32>],
    index: &[usize],
    size: NlbImageSize,
    params: &NlbParams,
) {
    let chnls = size.channels;
    let width = size.width;
    let height = size.height;
    let sp = params.size_patch;
    let n_sim = params.n_similar_patches;
    for (n, item) in index.iter().take(n_sim).enumerate() {
        let ind = *item;
        for (c, g) in group3d.iter().enumerate().take(chnls) {
            let ij = ind + c * width * height;
            for p in 0..sp {
                for q in 0..sp {
                    im[ij + p * width + q] += g[(p * sp + q) * n_sim + n];
                    weight[ij + p * width + q] += 1.0;
                }
            }
        }
        mask[ind] = false;
        if params.do_paste_boost {
            mask[ind - width] = false;
            mask[ind + width] = false;
            mask[ind - 1] = false;
            mask[ind + 1] = false;
        }
    }
}

/// `computeAggregationStep2` with the paste trick.
#[allow(clippy::too_many_arguments)]
fn compute_aggregation_step2(
    im: &mut [f32],
    weight: &mut [f32],
    mask: &mut [bool],
    group: &[f32],
    index: &[usize],
    size: NlbImageSize,
    params: &NlbParams,
    n_sim: usize,
) {
    let chnls = size.channels;
    let width = size.width;
    let wh = size.wh();
    let sp = params.size_patch;
    for (n, item) in index.iter().take(n_sim).enumerate() {
        let ind = *item;
        let mut k = 0usize;
        for c in 0..chnls {
            let ij = ind + c * wh;
            for p in 0..sp {
                for q in 0..sp {
                    im[ij + p * width + q] += group[k * n_sim + n];
                    weight[ij + p * width + q] += 1.0;
                    k += 1;
                }
            }
        }
        mask[ind] = false;
        if params.do_paste_boost {
            mask[ind - width] = false;
            mask[ind + width] = false;
            mask[ind - 1] = false;
            mask[ind + 1] = false;
        }
    }
}

/// `computeWeightedAggregation`.
fn compute_weighted_aggregation(
    noisy: &[f32],
    basic: &mut [f32],
    final_im: &mut [f32],
    weight: &[f32],
    params: &NlbParams,
    size: NlbImageSize,
) {
    let mut k = 0usize;
    for _c in 0..size.channels {
        for _ij in 0..size.wh() {
            if weight[k] > 0.0 {
                if params.is_first_step {
                    basic[k] /= weight[k];
                } else {
                    final_im[k] /= weight[k];
                }
            } else if params.is_first_step {
                basic[k] = noisy[k];
            } else {
                final_im[k] = basic[k];
            }
            k += 1;
        }
    }
}

/// `processNlBayes`: one step (first or second) on one sub-image.
fn process_nl_bayes(noisy: &[f32], basic: &mut Vec<f32>, final_im: &mut Vec<f32>, size: NlbImageSize, params: &NlbParams) {
    let sw = params.size_search_window;
    let sp = params.size_patch;
    let sp2 = sp * sp;
    let spc = sp2 * size.channels;
    let n_sp = params.n_similar_patches;
    let mut inverse_failed = 0usize;
    let threshold = params.sigma * params.sigma * params.gamma * if params.is_first_step { size.channels as f32 } else { 1.0 };
    if params.is_first_step {
        basic.resize(size.whc(), 0.0);
    }
    final_im.resize(size.whc(), 0.0);
    let mut group3d: Vec<Vec<f32>> = vec![vec![0.0f32; n_sp * sp2]; size.channels];
    let mut group_noisy = vec![0.0f32; sw * sw * spc];
    let mut group_basic = vec![0.0f32; sw * sw * spc];
    let mut index = vec![0usize; if params.is_first_step { n_sp } else { sw * sw }];
    let mut mat = MatBuffers {
        group3d_transpose: vec![0.0f32; if params.is_first_step { n_sp * sp2 } else { sw * sw * spc }],
        baricenter: vec![0.0f32; if params.is_first_step { sp2 } else { spc }],
        cov_mat: vec![0.0f32; if params.is_first_step { sp2 * sp2 } else { spc * spc }],
        q0: vec![0.0f32; if params.is_first_step { sp2 } else { spc }],
    };
    let mut distance: Vec<(f32, usize)> = Vec::with_capacity(sw * sw);
    let mut weight = vec![0.0f32; noisy.len()];
    let mut mask = vec![false; size.wh()];
    for i in sw..size.height - sw {
        for j in sw..size.width - sw {
            mask[i * size.width + j] = true;
        }
    }
    for (n, ij) in (0..size.wh()).step_by(params.offset).enumerate() {
        let _ = n;
        if mask[ij] {
            let mut n_sim_p = n_sp;
            if params.is_first_step {
                estimate_similar_patches_step1(noisy, &mut group3d, &mut index, &mut distance, ij, size, params);
            } else {
                n_sim_p = estimate_similar_patches_step2(
                    noisy,
                    basic,
                    &mut group_noisy,
                    &mut group_basic,
                    &mut index,
                    &mut distance,
                    ij,
                    size,
                    params,
                );
                if n_sim_p < 1 {
                    n_sim_p = 1;
                }
            }
            let mut do_bayes = true;
            if params.use_homogeneous_area {
                do_bayes = if params.is_first_step {
                    !compute_homogeneous_area_step1(&mut group3d, sp, params.n_similar_patches, threshold, size.channels)
                } else {
                    !compute_homogeneous_area_step2(&group_noisy, &mut group_basic, sp, n_sim_p, threshold, size.channels)
                };
            }
            if do_bayes {
                if params.is_first_step {
                    compute_bayes_estimate_step1(&mut group3d, &mut mat, params, &mut inverse_failed);
                } else {
                    compute_bayes_estimate_step2(
                        &mut group_noisy,
                        &mut group_basic,
                        &mut mat,
                        params,
                        size.channels,
                        n_sim_p,
                        &mut inverse_failed,
                    );
                }
            }
            if params.is_first_step {
                compute_aggregation_step1(basic, &mut weight, &mut mask, &group3d, &index, size, params);
            } else {
                compute_aggregation_step2(final_im, &mut weight, &mut mask, &group_basic, &index, size, params, n_sim_p);
            }
        }
    }
    compute_weighted_aggregation(noisy, basic, final_im, &weight, params, size);
}

/// `runNlBayes`: the whole algorithm (two steps) on a channel-planar image, with the
/// image subdivision of the reference for `threads` worker threads (nbParts = 2*threads).
/// Returns (basic, final).
pub fn run_nl_bayes(
    noisy: &[f32],
    size: NlbImageSize,
    use_area1: bool,
    use_area2: bool,
    sigma: f32,
    threads: usize,
) -> Option<(Vec<f32>, Vec<f32>)> {
    let chnls = size.channels;
    if !(chnls == 1 || chnls == 3 || chnls == 4) {
        return None;
    }
    let nb_threads = threads.max(1);
    let (param1, param2) = initialize_nlb_parameters(sigma, size, use_area1, use_area2);
    // Step 1: sanitize + RGB->YUV; note the reference sanitizes a copy and keeps using
    // i_imNoisy for step 2.
    let mut im_noisy = sanitize(noisy, size);
    transform_color_space(&mut im_noisy, size, true);
    let nb_parts = 2 * nb_threads;
    let (im_noisy_sub, sub_size) = sub_divide(&im_noisy, size, param1.boundary, nb_parts);
    let basic_sub: Vec<Vec<f32>> = im_noisy_sub
        .into_par_iter()
        .map(|sub| {
            crate::parx::simd(|| {
                let mut b = Vec::new();
                let mut f = Vec::new();
                process_nl_bayes(&sub, &mut b, &mut f, sub_size, &param1);
                b
            })
        })
        .collect();
    let mut im_basic = sub_build(&basic_sub, size, sub_size, param1.boundary);
    transform_color_space(&mut im_basic, size, false);
    im_basic = sanitize(&im_basic, size);
    // Step 2: subdivide the original noisy input and the basic estimate.
    let (im_noisy_sub, sub2_size) = sub_divide(noisy, size, param2.boundary, nb_parts);
    let (im_basic_sub, _) = sub_divide(&im_basic, size, param2.boundary, nb_parts);
    let final_sub: Vec<Vec<f32>> = im_noisy_sub
        .into_par_iter()
        .zip(im_basic_sub.into_par_iter())
        .map(|(nsub, bsub)| {
            crate::parx::simd(|| {
                let mut basic_mut = bsub;
                let mut f = Vec::new();
                process_nl_bayes(&nsub, &mut basic_mut, &mut f, sub2_size, &param2);
                f
            })
        })
        .collect();
    let im_final = sub_build(&final_sub, size, sub2_size, param2.boundary);
    Some((im_basic, im_final))
}

// ----------------------------------------------------------------------------
// call_nlbayes.cpp do_nlbayes + anscombe.c
// ----------------------------------------------------------------------------

/// `generalized_anscombe_array`: forward VST on the full array.
pub fn generalized_anscombe_array(x: &mut [f32], mu: f32, sigma: f32, gain: f32) {
    let addterm = gain.powi(2) * 0.375 + sigma * sigma - gain * mu;
    let factor = 2.0 / gain;
    crate::parx::each_mut(&mut (x)[..], |v| {
        let y = gain * *v + addterm;
        *v = factor * y.max(0.0).sqrt();
    });
}

/// `inverse_generalized_anscombe_array`: closed-form exact unbiased inverse
/// (Makitalo & Foi 2012) on the full array.
pub fn inverse_generalized_anscombe_array(x: &mut [f32], mu: f32, sigma: f32, gain: f32) {
    crate::parx::each_mut(&mut (x)[..], |v| {
        let test = v.max(1.0);
        let mut inv = 0.25 * test.powi(2) + 0.25 * 1.5f32.sqrt() * test.powi(-1) - 1.375 * test.powi(-2)
            + 0.625 * 1.5f32.sqrt() * test.powi(-3)
            - 0.125
            - sigma.powi(2);
        inv = inv.max(0.0);
        inv *= gain;
        inv += mu;
        if inv.is_nan() {
            inv = 0.0;
        }
        *v = inv;
    });
}

/// Values returned in the reference logging path: measured sigmas before/after.
#[derive(Debug, Clone, Copy, Default)]
pub struct NlbReport {
    pub sigma_in: f32,
    pub sigma_out: f32,
    pub sos_converged: bool,
    pub sos_iterations_done: usize,
    /// The DA3D final stage found a colour image with monochromatic noise and reduced it to
    /// monochrome (`call_nlbayes.cpp` warns about it).
    pub da3d_monochrome: bool,
    /// The patches the DA3D final stage accumulated (zero when it did not run).
    pub da3d_patches: usize,
}

/// Pixel function of one background-noise estimation (`sos_update_noise_float`):
/// per channel FnNoise1 then the mean across channels. `noise_of_channel` is injected
/// (astrot-stats `FnNoise1_float`) to keep the crate layering clean.
pub fn sos_update_noise(planes: &[&[f32]], w: usize, h: usize, noise_of_channel: impl Fn(&[f32], usize, usize) -> f64) -> f64 {
    if planes.len() == 1 {
        return noise_of_channel(planes[0], w, h);
    }
    let mut acc = 0.0f64;
    for p in planes {
        acc += noise_of_channel(p, w, h);
    }
    acc / planes.len() as f64
}

/// `do_nlbayes` of call_nlbayes.cpp (float branch): the full the engine pipeline on a
/// channel-planar f32 image whose values are already in [0,1] scaling space.
///
/// * `modulation` in (0,1], SOS iterations `sos >= 1`, `rho` the mix-back fraction,
///   `do_anscombe` the VST switch. DA3D is dispatched by the caller.
/// * `noise_of_channel`: FnNoise1_float estimator of one channel plane.
///
/// Returns the denoised planes (modulation applied) plus the measured sigmas.
#[allow(clippy::too_many_arguments)]
pub fn do_nlbayes(
    data: &[f32],
    size: NlbImageSize,
    modulation: f32,
    mut sos: usize,
    da3d: bool,
    rho: f32,
    do_anscombe: bool,
    threads: usize,
    noise_of_channel: impl Fn(&[f32], usize, usize) -> f64,
) -> Option<(Vec<f32>, NlbReport)> {
    let np = size.whc();
    if sos < 1 {
        sos = 1;
    }
    // Sanitized [0,1]
    let bgr_f: Vec<f32> = crate::parx::map_collect(data, |&v| if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) });
    let planes: Vec<&[f32]> = crate::parx::collect_range(size.channels, |c| &bgr_f[c * size.wh()..(c + 1) * size.wh()]);
    let last_sigma = sos_update_noise(&planes, size.width, size.height, &noise_of_channel) as f32;
    let sigma_in = last_sigma;
    let bgr_orig = bgr_f.clone();
    let mut bgr_out = bgr_orig.clone();
    let mut bgr_v = vec![0.0f32; np];
    // Reference quirk (call_nlbayes.cpp): VST forces sos=1 and disables DA3D.
    if do_anscombe && (sos > 1 || da3d) {
        return None;
    }
    let mut sos_converged = true;
    let mut done = 0usize;
    let mut iter = 0usize;
    while iter < sos {
        crate::parx::each_mut_enum(&mut bgr_v[..np], |i, bgr_v_at| {
            (*bgr_v_at) = rho * bgr_out[i] + (1.0 - rho) * bgr_orig[i];
        });
        let pv: Vec<&[f32]> = crate::parx::collect_range(size.channels, |c| &bgr_v[c * size.wh()..(c + 1) * size.wh()]);
        let mut sigma = sos_update_noise(&pv, size.width, size.height, &noise_of_channel) as f32;
        if sigma > last_sigma * 1.01 {
            sos_converged = false;
            bgr_out = bgr_orig.clone();
            break;
        }
        if do_anscombe && iter == 0 {
            crate::parx::each_mut(&mut (bgr_v)[..], |v| {
                *v *= 65536.0;
            });
            generalized_anscombe_array(&mut bgr_v, 0.0, 0.0, 1.0);
            let norm = 65536.0f32 * 2.0 * (11.0f32 / 8.0).sqrt();
            crate::parx::each_mut(&mut (bgr_v)[..], |v| {
                *v /= norm;
            });
            let pv2: Vec<&[f32]> = crate::parx::collect_range(size.channels, |c| &bgr_v[c * size.wh()..(c + 1) * size.wh()]);
            sigma = sos_update_noise(&pv2, size.width, size.height, &noise_of_channel) as f32;
        }
        let (_basic, final_) = run_nl_bayes(&bgr_v, size, true, true, sigma, threads)?;
        bgr_out = final_;
        if do_anscombe && iter == 0 {
            let norm = 65536.0f32 * 2.0 * (11.0f32 / 8.0).sqrt();
            crate::parx::each_mut(&mut (bgr_out)[..], |v| {
                *v *= norm;
            });
            inverse_generalized_anscombe_array(&mut bgr_out, 0.0, 0.0, 1.0);
            crate::parx::each_mut(&mut (bgr_out)[..], |v| {
                *v /= 65536.0;
            });
        }
        done = iter + 1;
        if iter + 1 < sos {
            crate::parx::each_mut_enum(&mut bgr_out[..np], |i, bgr_out_at| {
                (*bgr_out_at) *= 1.0 / (1.0 - rho);
                (*bgr_out_at) -= bgr_v[i] * (rho / (1.0 - rho));
            });
        }
        iter += 1;
    }
    crate::parx::each_mut(&mut (bgr_out)[..], |v| {
        *v = v.clamp(0.0, 1.0);
    });
    // DA3D final stage: the noisy image is the input, the NL-Bayes output the guide, and the
    // sigma is the one measured before the denoising started (`lastfSigma` of the reference is
    // never updated inside the SOS loop).
    let mut da3d_monochrome = false;
    let mut da3d_patches = 0usize;
    if da3d {
        let size3 = crate::da3d::Da3dSize { width: size.width, height: size.height, channels: size.channels };
        let (denoised, report) = crate::da3d::da3d(&bgr_f, &bgr_out, size3, last_sigma, threads, crate::da3d::Da3dOptions::default());
        bgr_out = denoised;
        da3d_monochrome = report.monochrome_input;
        da3d_patches = report.patches;
    }
    let pfinal: Vec<&[f32]> = crate::parx::collect_range(size.channels, |c| &bgr_out[c * size.wh()..(c + 1) * size.wh()]);
    let sigma_out = sos_update_noise(&pfinal, size.width, size.height, &noise_of_channel) as f32;
    let mut out = vec![0.0f32; np];
    crate::parx::each_mut_enum(&mut out[..np], |i, out_at| {
        (*out_at) = if data[i].is_nan() { bgr_out[i] } else { (1.0 - modulation) * data[i] + modulation * bgr_out[i] };
    });
    Some((out, NlbReport { sigma_in, sigma_out, sos_converged, sos_iterations_done: done, da3d_monochrome, da3d_patches }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn fake_noise(plane: &[f32], _w: usize, _h: usize) -> f64 {
        // Test estimator: standard deviation of the plane (population).
        let n = plane.len() as f64;
        if n < 2.0 {
            return 0.0;
        }
        let mean = plane.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
        let var = plane.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / n;
        var.sqrt()
    }

    #[test]
    fn sanitize_repairs_nan_inf_and_negatives_like_the_reference() {
        let size = NlbImageSize { width: 4, height: 2, channels: 1 };
        let input = vec![0.5, f32::NAN, 0.25, -0.5, f32::INFINITY, 0.75, 0.1, 0.2];
        let out = sanitize(&input, size);
        // error at index 1: repaired from previous pixel; the sticky error flag keeps
        // "repair forward" for every following pixel, like the reference loop.
        assert_eq!(out[0], 0.5);
        assert_eq!(out[1], 0.5);
        assert_eq!(out[2], 0.5);
        // Reference quirks copied one-to-one:
        // - x == 0 always takes the (i>0 && x < width-1) branch of the C++ loop, so the
        //   else-if(x==0) row-wrap is dead code at any width > 1;
        // - the sticky error flag then propagates the last value, so once [3] collapses
        //   to EPSILON every later pixel becomes EPSILON too.
        assert_eq!(out[3], 1.0e-29);
        assert_eq!(out[4], 1.0e-29);
        assert_eq!(out[5], 1.0e-29);
        assert_eq!(out[6], 1.0e-29);
        // x == width-1 pixels are never repaired by the reference loop.
        assert_eq!(out[7], 0.2);
        assert!(out.iter().all(|v| v.is_finite() && *v >= 0.0));
    }

    #[test]
    fn color_space_round_trip_restores_rgb() {
        let size = NlbImageSize { width: 4, height: 2, channels: 3 };
        let mut im = vec![
            0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.15, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85, 0.9, 0.95, 0.11, 0.22, 0.33, 0.44,
            0.66, 0.77,
        ];
        let orig = im.clone();
        transform_color_space(&mut im, size, true);
        transform_color_space(&mut im, size, false);
        for (a, b) in im.iter().zip(orig.iter()) {
            assert!((a - b).abs() < 1e-5, "{a} vs {b}");
        }
    }

    #[test]
    fn chutesky_inversion_recovers_the_identity_product() {
        // SPD 3x3
        let a = [4.0f32, 2.0, 1.0, 2.0, 5.0, 3.0, 1.0, 3.0, 6.0];
        let n = 3;
        let mut m: Vec<f32> = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                m.push(a[i * n + j]);
            }
        }
        assert!(inverse_matrix(&mut m, n));
        // m * a should be identity
        for i in 0..n {
            for j in 0..n {
                let mut acc = 0.0f32;
                for k in 0..n {
                    acc += m[i * n + k] * a[k * n + j];
                }
                let expect = if i == j { 1.0 } else { 0.0 };
                assert!((acc - expect).abs() < 5e-3, "({i},{j}) {acc} vs {expect}");
            }
        }
    }

    #[test]
    fn a_tinted_mono_frame_is_denoised_as_well_as_the_mono_one() {
        let (w, h) = (64usize, 48usize);
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0 - 0.5
        };
        let mono: Vec<f32> = (0..w * h).map(|i| 0.12 + 0.05 * (i % w) as f32 / w as f32 + 0.015 * noise()).collect();
        let size = NlbImageSize { width: w, height: h, channels: 3 };
        for tint in [[(0.9f32, 0.0f32), (0.75, 0.02), (0.6, 0.03)], [(1.0, 0.0), (0.5, 0.0), (0.1, 0.0)]] {
            let data: Vec<f32> = tint.iter().flat_map(|&(k, o)| mono.iter().map(move |v| v * k + o)).collect();
            let (out, _) = do_nlbayes(&data, size, 1.0, 1, false, 0.2, false, 2, |_, _, _| 0.004).unwrap();
            let worst = out.iter().zip(&data).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(worst < 0.02, "{tint:?}: {worst}");
        }
    }

    #[test]
    fn chutesky_inversion_refuses_a_non_positive_pivot() {
        let mut m = vec![1.0f32, 3.0, 3.0, 1.0];
        // matrix [1 3;3 1] has negative eigenvalue -> Cholesky fails
        assert!(!inverse_matrix(&mut m, 2));
    }

    #[test]
    fn nlbayes_reduces_measured_noise_on_a_synthetic_mono_frame() {
        // 60x60 mono, uniform 0.5 plus a deterministic grid of +- noise.
        let (w, h) = (60usize, 60usize);
        let mut plane = vec![0.5f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let s = (((x * 37 + y * 91) % 17) as f32) / 8.0 - 1.0;
                plane[y * w + x] = 0.5 + 0.02 * s;
            }
        }
        let size = NlbImageSize { width: w, height: h, channels: 1 };
        let (out, _rep) = do_nlbayes(&plane, size, 1.0, 1, false, 0.2, false, 1, fake_noise).unwrap();
        // denoised output spreads less around 0.5 than the input
        let spread = |d: &[f32]| {
            let m = d.iter().sum::<f32>() / d.len() as f32;
            d.iter().map(|v| (v - m).powi(2)).sum::<f32>() / d.len() as f32
        };
        assert!(spread(&out) < spread(&plane), "{} vs {}", spread(&out), spread(&plane));
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn nlbayes_rgb_runs_the_three_channel_pipeline() {
        let (w, h) = (40usize, 36usize);
        let wh = w * h;
        let mut data = vec![0.3f32; wh * 3];
        for i in 0..wh {
            data[i] += ((i % 11) as f32) * 0.005;
            data[wh + i] = data[i];
            data[2 * wh + i] = data[i];
        }
        let size = NlbImageSize { width: w, height: h, channels: 3 };
        let (out, rep) = do_nlbayes(&data, size, 1.0, 1, false, 0.2, false, 1, fake_noise).unwrap();
        assert_eq!(out.len(), data.len());
        assert!(rep.sigma_in > 0.0);
    }

    #[test]
    fn vst_path_runs_and_rejects_sos_or_da3d_combinations() {
        let (w, h) = (40usize, 36usize);
        let plane = vec![0.4f32; w * h];
        let size = NlbImageSize { width: w, height: h, channels: 1 };
        assert!(do_nlbayes(&plane, size, 1.0, 1, false, 0.2, true, 1, fake_noise).is_some());
        assert!(do_nlbayes(&plane, size, 1.0, 2, false, 0.2, true, 1, fake_noise).is_none());
        assert!(do_nlbayes(&plane, size, 1.0, 1, true, 0.2, true, 1, fake_noise).is_none());
    }

    #[test]
    fn tiny_and_broken_frames_are_denoised_without_a_crash() {
        for (w, h, c) in [(1, 1, 1), (2, 2, 3), (3, 5, 3), (1, 40, 3)] {
            let size = NlbImageSize { width: w, height: h, channels: c };
            let data: Vec<f32> = (0..size.whc()).map(|i| 0.1 + (i % 7) as f32 * 0.05).collect();
            let (out, _) = do_nlbayes(&data, size, 1.0, 1, false, 0.2, false, 4, |_, _, _| 0.01).unwrap();
            assert!(out.iter().all(|v| v.is_finite()), "{w}x{h}x{c}");
        }
        let size = NlbImageSize { width: 40, height: 32, channels: 3 };
        let data: Vec<f32> = (0..size.whc()).map(|i| if i % 5 == 0 { f32::NAN } else { (i % 11) as f32 * 0.05 }).collect();
        let (out, _) = do_nlbayes(&data, size, 1.0, 1, false, 0.2, false, 4, |_, _, _| 0.01).unwrap();
        assert!(out.iter().all(|v| v.is_finite()));
    }
}
