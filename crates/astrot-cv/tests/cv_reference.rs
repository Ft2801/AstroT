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

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::assertions_on_constants,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::approx_constant
)]

use astrot_cv::ptsetreg::{P2, P3, estimate_affine_2d, estimate_affine_partial_2d, estimate_translation_3d, find_homography};
use astrot_cv::{Border, Interpolation, lab, smooth, warp_perspective};

fn apply_h(h: &[f64; 9], x: f32, y: f32) -> P2 {
    let (x, y) = (f64::from(x), f64::from(y));
    let d = h[6] * x + h[7] * y + h[8];
    [((h[0] * x + h[1] * y + h[2]) / d) as f32, ((h[3] * x + h[4] * y + h[5]) / d) as f32]
}

fn grid(n: usize) -> Vec<P2> {
    let mut v = Vec::new();
    for i in 0..n {
        v.push([12.5 + (i as f32) * 19.75, 300.0 - (i as f32) * 23.5 + if i % 2 == 0 { 41.0 } else { 0.0 }]);
    }
    v
}

#[test]
fn exact_correspondences_recover_the_generating_models() {
    // Homography: a proper perspective map, 12 exact correspondences, RANSAC path.
    let h: [f64; 9] = [0.9, 0.08, 33.0, 0.07, 1.05, -22.0, 0.0008, 0.0011, 1.0];
    let src = grid(12);
    let dst: Vec<P2> = src.iter().map(|&p| apply_h(&h, p[0], p[1])).collect();
    let r = find_homography(&src, &dst, 3.0, 2000, 0.995).expect("homography estimated");
    assert_eq!(r.model.len(), 9);
    let s = r.model[8];
    let hh: Vec<f64> = r.model.iter().map(|v| v / s).collect();
    for k in 0..9 {
        assert!((hh[k] - h[k]).abs() < 2e-4, "H[{k}]: {} vs {}", hh[k], h[k]);
    }
    assert!(r.mask.iter().all(|&m| m == 1), "all points are inliers");
    // Gerade affine map through estimateAffine2D, including the LM refine phase.
    let a = [0.95_f64, 0.06, -7.5, -0.04, 1.02, 11.25];
    let dst2: Vec<P2> = src
        .iter()
        .map(|p| {
            [
                (a[0] * f64::from(p[0]) + a[1] * f64::from(p[1]) + a[2]) as f32,
                (a[3] * f64::from(p[0]) + a[4] * f64::from(p[1]) + a[5]) as f32,
            ]
        })
        .collect();
    let r2 = estimate_affine_2d(&src, &dst2, 3.0, 2000, 0.995, 10).expect("affine estimated");
    assert_eq!(r2.model.len(), 6);
    for k in 0..6 {
        assert!((r2.model[k] - a[k]).abs() < 3e-5, "A[{k}]: {} vs {}", r2.model[k], a[k]);
    }
    assert!(r2.mask.iter().all(|&m| m == 1));
    // The similarity model (estimateAffinePartial2D) of a rotation-scale.
    let (ang, s) = (0.31_f64, 1.03_f64);
    let (ca, sa) = (ang.cos() * s, ang.sin() * s);
    let dst3: Vec<P2> = src
        .iter()
        .map(|p| [(ca * f64::from(p[0]) + sa * f64::from(p[1]) + 5.25) as f32, (-sa * f64::from(p[0]) + ca * f64::from(p[1]) - 8.5) as f32])
        .collect();
    let r3 = estimate_affine_partial_2d(&src, &dst3, 3.0, 2000, 0.995, 10).expect("similarity estimated");
    assert!((r3.model[0] - ca).abs() < 2e-5 && (r3.model[1] - sa).abs() < 2e-5, "rotation block: {:?}", &r3.model[..2]);
    assert!((r3.model[2] - 5.25).abs() < 2e-4 && (r3.model[5] + 8.5).abs() < 2e-4, "translation: {:?}", &r3.model[2..6]);
    // 3D translation on the P3 kernel.
    let d = [3.5_f32, -2.25, 0.5];
    let from: Vec<P3> = (0..9).map(|i| [i as f32 * 3.0 - 7.0, 11.0 - i as f32, i as f32 * 0.8 + 2.0]).collect();
    let to: Vec<P3> = from.iter().map(|p| [p[0] + d[0], p[1] + d[1], p[2] + d[2]]).collect();
    let r4 = estimate_translation_3d(&from, &to, 1.0, 0.995).expect("translation estimated");
    for k in 0..3 {
        assert!((r4.model[k] as f32 - d[k]).abs() < 1e-4, "d[{k}]: {} vs {}", r4.model[k], d[k]);
    }
    assert!(r4.mask.iter().all(|&m| m == 1));
}

#[test]
fn warp_identity_and_integer_shift_are_pixel_exact() {
    // Zero-flux: one f32 channel, distinct value per pixel.
    let (w, h) = (8usize, 6usize);
    let src: Vec<f32> = (0..w * h).map(|i| i as f32 + 0.5).collect();
    let mut dst = vec![0f32; w * h];
    let id = [1.0f64, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    for interp in [Interpolation::Nearest, Interpolation::Linear, Interpolation::Cubic, Interpolation::Lanczos4] {
        warp_perspective(&src, w, h, 1, &mut dst, w, h, &id, true, interp, Border::Transparent);
        assert_eq!(dst, src, "identity {interp:?}");
    }
    // Pure translation tx = 3, ty = -1 on the forward map: the engine inverts it
    // (WARP_INVERSE_MAP), so dst(x, y) = src(x - 3, y + 1); BORDER_TRANSPARENT
    // destination pixels keep their initial value.
    let t = [1.0f64, 0.0, 3.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0];
    let sentinel = -999.0f32;
    dst.fill(sentinel);
    warp_perspective(&src, w, h, 1, &mut dst, w, h, &t, false, Interpolation::Nearest, Border::Transparent);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x as i64 - 3, y as i64 + 1);
            let want = if sx >= 0 && (sy as usize) < h { src[sy as usize * w + sx as usize] } else { sentinel };
            assert_eq!(dst[y * w + x], want, "shift at ({x},{y})");
        }
    }
    // Border::Constant paints the outside with the constant, x0 u8-style on a 16-bit grid.
    let src16: Vec<u16> = (0..w * h).map(|i| (i as u16 + 1) * 300).collect();
    let mut dst16 = vec![0u16; w * h];
    warp_perspective(&src16, w, h, 1, &mut dst16, w, h, &t, false, Interpolation::Nearest, Border::Constant(10.0));
    assert_eq!(dst16[0], 10u16, "constant border fills the outside");
    // dst(x, y) reads src(x - 3, y + 1) when both fall inside, BORDER_CONSTANT elsewhere.
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x as i64 - 3, y as i64 + 1);
            let want = if sx >= 0 && (sy as usize) < h { src16[sy as usize * w + sx as usize] } else { 10 };
            assert_eq!(dst16[y * w + x], want, "u16 shift at ({x},{y})");
        }
    }
}

#[test]
fn smooth_reproduces_kernels_and_leaves_constants_untouched() {
    // Constant planes: any smooth must be the identity (OpenCV convention).
    let (w, h) = (16usize, 12usize);
    let flat = vec![0.375f32; w * h];
    let mut gdst = vec![0f32; w * h];
    smooth::gaussian_blur_32f_ksize(&flat, &mut gdst, w, h, 3, 0.0);
    assert_eq!(gdst, flat, "gaussian of a constant");
    let mut mdst = vec![0f32; w * h];
    smooth::median_blur_32f(&flat, &mut mdst, w, h, 3);
    assert_eq!(mdst, flat, "median of a constant");
    // gaussian_kernel(3): normalized, symmetric around the centre.
    let k3 = smooth::gaussian_kernel(3, 0.0);
    assert_eq!(k3.len(), 3);
    let sum: f64 = k3.iter().map(|&v| f64::from(v)).sum();
    assert!((sum - 1.0).abs() < 1e-6, "kernel normalized: {sum}");
    assert!((k3[0] - k3[2]).abs() < 1e-7, "kernel symmetric");
    assert!(k3[1] > k3[0], "kernel peaked at the centre");
    // The impulse response of the separable 3x3 gaussian at its centre equals k3[1]^2.
    let width = 9usize;
    let mut impulse = vec![0f32; width * width];
    impulse[4 * width + 4] = 1.0;
    let mut dst = vec![0f32; width * width];
    smooth::gaussian_blur_32f_ksize(&impulse, &mut dst, width, width, 3, 0.0);
    let center = f64::from(dst[4 * width + 4]);
    assert!((center - f64::from(k3[1]) * f64::from(k3[1])).abs() < 1e-6, "impulse centre: {center}");
    // Neighbour taps follow k3[i]*k3[1] / k3[1]^2 ratios consistent with separability.
    let right = f64::from(dst[4 * width + 5]);
    assert!((right - f64::from(k3[0]) * f64::from(k3[1])).abs() < 1e-6, "impulse right: {right}");
    // Median of a known 3x3 window: sorted middle of [1..9] around the centre.
    let w2 = 5usize;
    let mut img = vec![0f32; w2 * w2];
    // window rows around (2,2): 2,7,6 / 5,1,9 / 8,4,3 -> sorted 1..9 -> median 5
    let win: [[f32; 3]; 3] = [[2.0, 7.0, 6.0], [5.0, 1.0, 9.0], [8.0, 4.0, 3.0]];
    for (dy, row) in win.iter().enumerate() {
        for (dx, &v) in row.iter().enumerate() {
            img[(1 + dy) * w2 + (1 + dx)] = v;
        }
    }
    let mut md2 = vec![0f32; w2 * w2];
    smooth::median_blur_32f(&img, &mut md2, w2, w2, 3);
    assert_eq!(md2[2 * w2 + 2], 5.0, "median of 1..9 is 5: {}", md2[2 * w2 + 2]);
}

#[test]
fn lab_hits_the_d65_anchors_and_inverts_itself() {
    // Published sRGB-D65 Lab values (OpenCV colour scale: L in [0,100], a/b signed).
    let anchors: [([f32; 3], [f32; 3]); 5] = [
        ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        ([1.0, 1.0, 1.0], [100.0, 0.0, 0.0]),
        ([0.0, 0.0, 1.0], [53.240577, 80.092461, 67.203196]),
        ([0.0, 1.0, 0.0], [87.818512, -86.18464, 83.18116]),
        ([1.0, 0.0, 0.0], [32.30259, 79.19666, -107.86368]),
    ];
    let mut out = [0f32; 3];
    for (bgr, want) in anchors {
        lab::bgr_to_lab_32f(&bgr, &mut out, 1);
        for k in 0..3 {
            assert!((out[k] - want[k]).abs() < 0.15, "Lab anchor {bgr:?}[{k}]: {} vs {}", out[k], want[k]);
        }
    }
    // Pure greys have zero chroma and climb [0, 100].
    for v in [0.25f32, 0.5, 0.75] {
        lab::bgr_to_lab_32f(&[v, v, v], &mut out, 1);
        assert!(out[1].abs() < 1e-4 && out[2].abs() < 1e-4, "grey chroma: {:?}", out);
        assert!(out[0] > 0.0 && out[0] < 100.0, "grey lightness in range");
    }
    // Roundtrip through both directions returns the source triples.
    let mut rng = 0x9e37_79b9_7f4a_7c15u64;
    let mut src = Vec::new();
    for _ in 0..250 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        for _ in 0..3 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            src.push(((rng >> 11) as f64 / 9_007_199_254_740_992.0) as f32);
        }
    }
    let n = src.len() / 3;
    let mut lab_buf = vec![0f32; src.len()];
    lab::bgr_to_lab_32f(&src, &mut lab_buf, n);
    let mut back = vec![0f32; src.len()];
    lab::lab_to_bgr_32f(&lab_buf, &mut back, n);
    let mut worst = 0f32;
    for (a, b) in src.iter().zip(&back) {
        worst = worst.max((a - b).abs());
    }
    assert!(worst < 4e-3, "roundtrip max diff {worst}");
    // Fachlicher sanity: the lightness channel is monotone in the source grey.
    let mut l_prev = -1.0;
    for v in [0.1f32, 0.2, 0.4, 0.8] {
        lab::bgr_to_lab_32f(&[v, v, v], &mut out, 1);
        assert!(out[0] > l_prev, "L monotone");
        l_prev = out[0];
    }
}
