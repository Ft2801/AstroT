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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
//
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use std::sync::OnceLock;

const LAB_LUT_DIM: usize = 33;
const LAB_BASE: i32 = 1 << 14;
const TRILINEAR_BASE: i32 = 1 << 4;
const GAMMA_TAB_SIZE: usize = 1024;

/// sRGB to XYZ, D65: the `softdouble::fromRaw` bit patterns of the source, so that the
/// constants are exactly the ones OpenCV computes with.
const SRGB2XYZ_D65: [u64; 9] = [
    0x3fda65a14488c60d,
    0x3fd6e297396d0918,
    0x3fc71819d2391d58,
    0x3fcb38cda6e75ff6,
    0x3fe6e297396d0918,
    0x3fb279aae6c8f755,
    0x3f93cc4ac6cdaf4b,
    0x3fbe836eb4e98138,
    0x3fee68427418d691,
];

/// XYZ to sRGB, D65.
const XYZ2SRGB_D65: [u64; 9] = [
    0x4009ec804102ff8f,
    0xbff8982a9930be0e,
    0xbfdfe7ff583a53b9,
    0xbfef042528ae74f3,
    0x3ffe040f23897204,
    0x3fa546d3f9e7b80b,
    0x3fac7de5082cf52c,
    0xbfca1e14bdfd2631,
    0x3ff0eabef06b3786,
];

/// The D65 white point OpenCV uses for Lab.
const D65: [u64; 3] = [0x3fee6a22b3892ee8, 0x3ff0000000000000, 0x3ff16b8950763a19];

/// One of the constant tables, as the double precision value of its bit pattern.
fn raw(bits: u64) -> f64 {
    f64::from_bits(bits)
}

/// `softfloat` thresholds: `216/24389` is `(6/29)^3`, `841/108` is `(29/3)^3/(29*4)`.
const LTHRESH: f32 = 216.0 / 24389.0;
const LSCALE: f32 = 841.0 / 108.0;
const LBIAS: f32 = 16.0 / 116.0;
const F9033: f32 = 29.0 * 29.0 * 29.0 / 27.0;

/// `applyGamma` of the source: the sRGB transfer function, in double precision.
fn apply_gamma(x: f32) -> f32 {
    let xd = f64::from(x);
    let v = if xd <= 809.0 / 20000.0 { xd / (323.0 / 25.0) } else { ((xd + 11.0 / 200.0) / (1.0 + 11.0 / 200.0)).powf(12.0 / 5.0) };
    v as f32
}

/// `applyInvGamma` of the source.
fn apply_inv_gamma(x: f32) -> f32 {
    let xd = f64::from(x);
    let v = if xd <= 7827.0 / 2500000.0 { xd * (323.0 / 25.0) } else { xd.powf(5.0 / 12.0) * (1.0 + 11.0 / 200.0) - 11.0 / 200.0 };
    v as f32
}

/// `f32_cbrt` of `modules/core/src/softfloat.cpp`: a quartic rational polynomial in double
/// precision over `[1/8, 1)`, then the mantissa is truncated to 23 bits, not rounded.
fn cbrt_f32(x: f32) -> f32 {
    if x.is_nan() {
        return f32::NAN;
    }
    if x.is_infinite() {
        return x;
    }
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    let frac = (bits & 0x7f_ffff) as u64;
    let mut shx = exp % 3;
    if shx >= 0 {
        shx -= 3;
    }
    let ex = (exp - shx) / 3 - 1;
    let fr = f64::from_bits(((shx + 1023) as u64) << 52 | (frac << 29));
    const A: [u64; 5] = [0x4046a09e6653ba70, 0x406808f46c6116e0, 0x405dca97439cae14, 0x402add70d2827500, 0x3fc4f15f83f55d2d];
    const B: [u64; 5] = [0x402d9e20660edb21, 0x4062ff15c0285815, 0x406510d06a8112ce, 0x4040fecbc9e2c375, 0x3ff0000000000000];
    let num = (((raw(A[0]) * fr + raw(A[1])) * fr + raw(A[2])) * fr + raw(A[3])) * fr + raw(A[4]);
    let den = (((raw(B[0]) * fr + raw(B[1])) * fr + raw(B[2])) * fr + raw(B[3])) * fr + raw(B[4]);
    let r = (num / den).to_bits();
    if bits & 0x7fff_ffff == 0 {
        return if bits >> 31 == 1 { -0.0 } else { 0.0 };
    }
    let mant = ((r & 0x000f_ffff_ffff_ffff) >> 29) as u32;
    f32::from_bits((bits & 0x8000_0000) | (((ex + 127) as u32) << 23) | mant)
}

/// `cvRound`: round half to even, then saturate to `int16`.
fn round_i16(v: f32) -> i16 {
    let r = v.round_ties_even();
    if r <= -32768.0 {
        -32768
    } else if r >= 32767.0 {
        32767
    } else {
        r as i16
    }
}

/// `splineBuild`: the cubic spline of `f` over `n + 1` samples, four coefficients per interval.
fn spline_build(f: &[f32]) -> Vec<f32> {
    let n = f.len() - 1;
    let mut tab = vec![0.0f32; n * 4];
    let mut l = vec![0.0f32; n];
    let mut mu = vec![0.0f32; n];
    for i in 1..n {
        let t = (f[i + 1] - f[i] * 2.0 + f[i - 1]) * 3.0;
        let li = 1.0 / (4.0 - l[i - 1]);
        l[i] = li;
        mu[i] = (t - mu[i - 1]) * li;
    }
    let mut cn = 0.0f32;
    for j in 0..n {
        let i = n - j - 1;
        let c = mu[i] - l[i] * cn;
        let b = f[i + 1] - f[i] - (cn + c * 2.0) / 3.0;
        let d = (cn - c) / 3.0;
        tab[i * 4] = f[i];
        tab[i * 4 + 1] = b;
        tab[i * 4 + 2] = c;
        tab[i * 4 + 3] = d;
        cn = c;
    }
    tab
}

/// `splineInterpolate`: the value of the spline at `x`, clamped to `[0, n]`.
fn spline_interpolate(x: f32, tab: &[f32], n: usize) -> f32 {
    let ix = (x as i32).clamp(0, n as i32 - 1) as usize;
    let x = x - ix as f32;
    let t = &tab[ix * 4..ix * 4 + 4];
    ((t[3] * x + t[2]) * x + t[1]) * x + t[0]
}

/// The tables OpenCV builds once: the RGB to Lab nodes and the inverse gamma spline.
struct Tabs {
    /// `LAB_LUT_DIM^3` nodes of `(L, a, b)` scaled by `LAB_BASE`.
    nodes: Vec<i16>,
    /// The eight weights of a trilinear interpolation, for every fractional corner.
    weights: Vec<i16>,
    /// The spline of the inverse sRGB transfer function.
    inv_gamma: Vec<f32>,
    /// `XYZ2sRGB_D65` scaled by the white point and swapped to BGR output order.
    lab_coeffs: [f32; 9],
}

fn build_tabs() -> Tabs {
    // `scaledCoeffs`: sRGB2XYZ rows divided by the white point, in BGR input order.
    let scale_white = [1.0 / raw(D65[0]), 1.0, 1.0 / raw(D65[2])];
    let mut s = [0.0f32; 9];
    crate::parx::chunks_mut_enum(&mut (s)[..], 3, |i, row_out| {
        if i >= 3 {
            return;
        }
        row_out[0] = (raw(SRGB2XYZ_D65[i * 3 + 2]) * scale_white[i]) as f32;
        row_out[1] = (raw(SRGB2XYZ_D65[i * 3 + 1]) * scale_white[i]) as f32;
        row_out[2] = (raw(SRGB2XYZ_D65[i * 3]) * scale_white[i]) as f32;
    });
    // The gamma only depends on the node index, so the 33 values are computed once.
    let gamma: Vec<f32> = crate::parx::collect_range(LAB_LUT_DIM, |i| apply_gamma(i as f32 / (LAB_LUT_DIM - 1) as f32));
    let mut nodes = vec![0i16; LAB_LUT_DIM * LAB_LUT_DIM * LAB_LUT_DIM * 3];
    for p in 0..LAB_LUT_DIM {
        for q in 0..LAB_LUT_DIM {
            for r in 0..LAB_LUT_DIM {
                let (rg, gg, bg) = (gamma[p], gamma[q], gamma[r]);
                let x = rg * s[0] + gg * s[1] + bg * s[2];
                let y = rg * s[3] + gg * s[4] + bg * s[5];
                let z = rg * s[6] + gg * s[7] + bg * s[8];
                let fx = if x > LTHRESH { cbrt_f32(x) } else { x.mul_add(LSCALE, LBIAS) };
                let fy = if y > LTHRESH { cbrt_f32(y) } else { y.mul_add(LSCALE, LBIAS) };
                let fz = if z > LTHRESH { cbrt_f32(z) } else { z.mul_add(LSCALE, LBIAS) };
                let l = if y > LTHRESH { 116.0 * fy - 16.0 } else { F9033 * y };
                let a = 500.0 * (fx - fy);
                let b = 200.0 * (fy - fz);
                let idx = (p + q * LAB_LUT_DIM + r * LAB_LUT_DIM * LAB_LUT_DIM) * 3;
                nodes[idx] = round_i16(LAB_BASE as f32 * l / 100.0);
                nodes[idx + 1] = round_i16(LAB_BASE as f32 * (a + 128.0) / 256.0);
                nodes[idx + 2] = round_i16(LAB_BASE as f32 * (b + 128.0) / 256.0);
            }
        }
    }
    let mut weights = vec![0i16; TRILINEAR_BASE as usize * TRILINEAR_BASE as usize * TRILINEAR_BASE as usize * 8];
    for p in 0..TRILINEAR_BASE {
        for q in 0..TRILINEAR_BASE {
            for r in 0..TRILINEAR_BASE {
                let (pp, qq, rr) = (TRILINEAR_BASE - p, TRILINEAR_BASE - q, TRILINEAR_BASE - r);
                let w = &mut weights[((r * TRILINEAR_BASE + q) * TRILINEAR_BASE + p) as usize * 8..][..8];
                w[0] = (pp * qq * rr) as i16;
                w[1] = (pp * qq * r) as i16;
                w[2] = (pp * q * rr) as i16;
                w[3] = (pp * q * r) as i16;
                w[4] = (p * qq * rr) as i16;
                w[5] = (p * qq * r) as i16;
                w[6] = (p * q * rr) as i16;
                w[7] = (p * q * r) as i16;
            }
        }
    }
    let ig: Vec<f32> = (0..=GAMMA_TAB_SIZE).map(|i| apply_inv_gamma(i as f32 / GAMMA_TAB_SIZE as f32)).collect();
    let inv_gamma = spline_build(&ig);
    // `Lab2RGBfloat`: XYZ2sRGB rows times the white point, columns swapped to BGR output order.
    let mut lab_coeffs = [0.0f32; 9];
    for i in 0..3 {
        lab_coeffs[i + 2 * 3] = (raw(XYZ2SRGB_D65[i]) * raw(D65[i])) as f32;
        lab_coeffs[i + 3] = (raw(XYZ2SRGB_D65[i + 3]) * raw(D65[i])) as f32;
        lab_coeffs[i] = (raw(XYZ2SRGB_D65[i + 6]) * raw(D65[i])) as f32;
    }
    Tabs { nodes, weights, inv_gamma, lab_coeffs }
}

fn tabs() -> &'static Tabs {
    static TABS: OnceLock<Tabs> = OnceLock::new();
    TABS.get_or_init(build_tabs)
}

/// `trilinearInterpolate`: the eight corners of the cube `cx, cy, cz` falls into, weighted by
/// the fractional part, all in integers with a single rounding shift at the end.
fn trilinear(cx: i32, cy: i32, cz: i32) -> (i16, i16, i16) {
    let t = tabs();
    let dim = LAB_LUT_DIM as i32;
    let (tx, ty, tz) = (cx >> 9, cy >> 9, cz >> 9);
    let (fx, fy, fz) = ((cx >> 5) & 15, (cy >> 5) & 15, (cz >> 5) & 15);
    let w = &t.weights[(((fz * TRILINEAR_BASE + fy) * TRILINEAR_BASE + fx) * 8) as usize..][..8];
    let (mut a, mut b, mut c) = (0i32, 0i32, 0i32);
    for (i, wi) in w.iter().enumerate() {
        let (p_, q_, r_) = ((i >> 2) as i32, ((i >> 1) & 1) as i32, (i & 1) as i32);
        let idx = (((tx + p_).min(dim - 1) + (ty + q_).min(dim - 1) * dim + (tz + r_).min(dim - 1) * dim * dim) * 3) as usize;
        a += i32::from(t.nodes[idx]) * i32::from(*wi);
        b += i32::from(t.nodes[idx + 1]) * i32::from(*wi);
        c += i32::from(t.nodes[idx + 2]) * i32::from(*wi);
    }
    let descale = |v: i32| ((v + (1 << 11)) >> 12) as i16;
    (descale(a), descale(b), descale(c))
}

/// `RGB2Lab_f` over `n` interleaved BGR triples: the trilinear table and the scale back to
/// Lab's own ranges (lightness 0 to 100, the two colour axes -128 to 127).
pub fn bgr_to_lab_32f(src: &[f32], dst: &mut [f32], n: usize) {
    assert!(src.len() >= n * 3 && dst.len() >= n * 3);
    // Each triple is converted on its own: blocks of pixels run on every core.
    const BLOCK: usize = 1 << 13;
    let run_block = |ob: &mut [f32], ib: &[f32]| {
        crate::parx::simd(|| {
            for (out, px) in ob.as_chunks_mut::<3>().0.iter_mut().zip(ib.as_chunks::<3>().0.iter()) {
                let (b, g, r) = (px[0], px[1], px[2]);
                let cb = (b.clamp(0.0, 1.0) * LAB_BASE as f32).round_ties_even() as i32;
                let cg = (g.clamp(0.0, 1.0) * LAB_BASE as f32).round_ties_even() as i32;
                let cr = (r.clamp(0.0, 1.0) * LAB_BASE as f32).round_ties_even() as i32;
                let (l, a, bb) = trilinear(cb, cg, cr);
                out[0] = f32::from(l) * (100.0 / LAB_BASE as f32);
                out[1] = f32::from(a).mul_add(256.0 / LAB_BASE as f32, -128.0);
                out[2] = f32::from(bb).mul_add(256.0 / LAB_BASE as f32, -128.0);
            }
        });
    };
    if n < crate::parx::MIN_LEN {
        run_block(&mut dst[..n * 3], &src[..n * 3]);
    } else {
        use rayon::prelude::*;
        dst[..n * 3].par_chunks_mut(BLOCK * 3).zip(src[..n * 3].par_chunks(BLOCK * 3)).for_each(|(ob, ib)| run_block(ob, ib));
    }
}

/// `Lab2RGBfloat` over `n` interleaved triples: the inverse transfer function comes from the
/// spline, the matrix is `XYZ2sRGB_D65` scaled by the white point.
///
/// The vector body and the tail do not compute the same thing: the packed loop works with
/// reciprocals where the scalar tail divides. The operations are not fused either way (the
/// reference build has no FMA instruction, so `v_fma` is a multiply and an add), and on
/// saturated colours the three matrix terms nearly cancel, which is why the two paths can
/// differ by a good part of an ulp of the linear value. The vector body covers the whole
/// eights, the tail the last samples.
pub fn lab_to_bgr_32f(src: &[f32], dst: &mut [f32], n: usize) {
    assert!(src.len() >= n * 3 && dst.len() >= n * 3);
    let t = tabs();
    let c = &t.lab_coeffs;
    let (c0, c1, c2) = (c[0], c[1], c[2]);
    let (c3, c4, c5) = (c[3], c[4], c[5]);
    let (c6, c7, c8) = (c[6], c[7], c[8]);
    let inv9033 = 1.0f32 / 903.3;
    let inv116 = 1.0f32 / 116.0;
    let v16_116 = 16.0f32 / 116.0;
    let inv7787 = 1.0f32 / 7.787;
    let inv500 = 1.0f32 / 500.0;
    let ninv200 = -1.0f32 / 200.0;
    let gscale = GAMMA_TAB_SIZE as f32;
    let bulk = n - n % 8;
    // The vector body covers whole eights of pixels, each converted on its own: blocks run on
    // every core; the tail stays the scalar loop.
    const BLOCK: usize = 1 << 13;
    let run_block = |ob: &mut [f32], ib: &[f32]| {
        crate::parx::simd(|| {
            for (out, px) in ob.as_chunks_mut::<3>().0.iter_mut().zip(ib.as_chunks::<3>().0.iter()) {
                let (li, ai, bi) = (px[0], px[1], px[2]);
                let (y, fy) = if li <= 8.0 {
                    let y = li * inv9033;
                    (y, 7.787 * y + v16_116)
                } else {
                    let fy = (li + 16.0) * inv116;
                    (fy * fy * fy, fy)
                };
                let fx = ai * inv500 + fy;
                let fz = bi * ninv200 + fy;
                let x = if fx <= 6.0 / 29.0 { (fx - v16_116) * inv7787 } else { fx * fx * fx };
                let z = if fz <= 6.0 / 29.0 { (fz - v16_116) * inv7787 } else { fz * fz * fz };
                let ro = c0 * x + (c1 * y + c2 * z);
                let go = c3 * x + (c4 * y + c5 * z);
                let bo = c6 * x + (c7 * y + c8 * z);
                out[0] = spline_interpolate(ro.clamp(0.0, 1.0) * gscale, &t.inv_gamma, GAMMA_TAB_SIZE);
                out[1] = spline_interpolate(go.clamp(0.0, 1.0) * gscale, &t.inv_gamma, GAMMA_TAB_SIZE);
                out[2] = spline_interpolate(bo.clamp(0.0, 1.0) * gscale, &t.inv_gamma, GAMMA_TAB_SIZE);
            }
        });
    };
    if bulk < crate::parx::MIN_LEN {
        run_block(&mut dst[..bulk * 3], &src[..bulk * 3]);
    } else {
        use rayon::prelude::*;
        dst[..bulk * 3].par_chunks_mut(BLOCK * 3).zip(src[..bulk * 3].par_chunks(BLOCK * 3)).for_each(|(ob, ib)| run_block(ob, ib));
    }
    for i in bulk..n {
        let (li, ai, bi) = (src[i * 3], src[i * 3 + 1], src[i * 3 + 2]);
        let (y, fy) = if li <= 8.0 {
            let y = li / 903.3;
            (y, 7.787 * y + 16.0 / 116.0)
        } else {
            let fy = (li + 16.0) / 116.0;
            (fy * fy * fy, fy)
        };
        let mut fxz = [ai / 500.0 + fy, fy - bi / 200.0];
        crate::parx::each_mut(&mut fxz[..], |v| {
            if *v <= 6.0 / 29.0 {
                *v = (*v - 16.0 / 116.0) / 7.787;
            } else {
                *v = *v * *v * *v;
            }
        });
        let (x, z) = (fxz[0], fxz[1]);
        let ro = c0 * x + c1 * y + c2 * z;
        let go = c3 * x + c4 * y + c5 * z;
        let bo = c6 * x + c7 * y + c8 * z;
        dst[i * 3] = spline_interpolate(ro.clamp(0.0, 1.0) * gscale, &t.inv_gamma, GAMMA_TAB_SIZE);
        dst[i * 3 + 1] = spline_interpolate(go.clamp(0.0, 1.0) * gscale, &t.inv_gamma, GAMMA_TAB_SIZE);
        dst[i * 3 + 2] = spline_interpolate(bo.clamp(0.0, 1.0) * gscale, &t.inv_gamma, GAMMA_TAB_SIZE);
    }
}

/// `cv::cvtColor(Lab2BGR)` of a `width x height` plane of interleaved triples: OpenCV runs
/// [`lab_to_bgr_32f`] row by row, so every row has its own scalar tail (`width % 8` pixels).
/// The same code serves the 4.11 build (`color_lab.cpp` is not dispatched to AVX2 there).
pub fn lab_to_bgr_32f_rows(src: &[f32], dst: &mut [f32], width: usize, height: usize) {
    assert!(src.len() >= width * height * 3 && dst.len() >= width * height * 3);
    use rayon::prelude::*;
    dst[..width * height * 3].par_chunks_mut(width * 3).zip(src[..width * height * 3].par_chunks(width * 3)).for_each(|(o, s)| {
        crate::parx::simd(|| {
            lab_to_bgr_32f(s, o, width);
        })
    });
}

// ---- 8 bit linear Lab ------------------------------------------------------------------

/// The integer tables of the 8 bit conversions (`createLabTabs`, `initLUTforABXZ`).
struct Tabs8 {
    cbrt: Vec<u16>,
    to_yf: Vec<[i32; 2]>,
    ab_to_xz: Vec<i32>,
    fwd: [i32; 9],
    inv: [i32; 9],
}

const XYZ_SHIFT: i32 = 12;
const LAB_SHIFT2: i32 = XYZ_SHIFT + 3;
const LUT_BASE: i32 = 1 << 14;
const MIN_AB: i32 = -8145;

fn tabs8() -> &'static Tabs8 {
    static TABS: std::sync::OnceLock<Tabs8> = std::sync::OnceLock::new();
    TABS.get_or_init(|| {
        let scale = 1.0f32 / (255.0f32 * 8.0);
        let cbrt = (0..256 * 3 / 2 * 8)
            .map(|i| {
                let x = scale * i as f32;
                let v = if x < LTHRESH { x.mul_add(LSCALE, LBIAS) } else { cbrt_f32(x) };
                ((1 << LAB_SHIFT2) as f32 * v).round_ties_even() as u16
            })
            .collect();
        let to_yf = (0..256i32)
            .map(|i| {
                if i <= 20 {
                    let y = ((i * LUT_BASE * 20 * 9) as f32 / (17 * 29 * 29 * 29) as f32).round_ties_even() as i32;
                    let ify = (LUT_BASE as f32 * (16.0f32 / 116.0 + (i * 5) as f32 / (3 * 17 * 29) as f32)).round_ties_even() as i32;
                    [y, ify]
                } else {
                    let fy = (i * 100 * LUT_BASE) as f32 / (255 * 116) as f32 + (16 * LUT_BASE) as f32 / 116.0;
                    let y = (fy * fy * fy / (LUT_BASE as f32 * LUT_BASE as f32)).round_ties_even() as i32;
                    [y, fy.round_ties_even() as i32]
                }
            })
            .collect();
        let ab_to_xz = (MIN_AB..LUT_BASE * 9 / 4 + MIN_AB)
            .map(|i| if i <= 3390 { i * 108 / 841 - LUT_BASE * 16 / 116 * 108 / 841 } else { i * i / LUT_BASE * i / LUT_BASE })
            .collect();
        let one = f64::from(1 << XYZ_SHIFT);
        let mut fwd = [0; 9];
        let mut inv = [0; 9];
        for i in 0..3 {
            for j in 0..3 {
                fwd[i * 3 + j] = (one * raw(SRGB2XYZ_D65[i * 3 + j]) / raw(D65[i])).round_ties_even() as i32;
                // the rows of the inverse: red, green, blue of X, Y, Z
                inv[j * 3 + i] = (one * raw(XYZ2SRGB_D65[i + j * 3]) * raw(D65[i])).round_ties_even() as i32;
            }
        }
        Tabs8 { cbrt, to_yf, ab_to_xz, fwd, inv }
    })
}

/// `cvtColor(COLOR_LBGR2Lab)` of an interleaved 8 bit frame (no gamma).
pub fn lbgr_to_lab_8u(bgr: &[u8]) -> Vec<u8> {
    let t = tabs8();
    let descale = |v: i32, n: i32| (v + (1 << (n - 1))) >> n;
    let (lscale, lshift) = ((116 * 255 + 50) / 100, -((16 * 255 * (1 << LAB_SHIFT2) + 50) / 100));
    let mut out = vec![0u8; bgr.len()];
    crate::parx::chunks_mut_enum(&mut out[..], 3 * 4096, |k, dst| {
        for (p, o) in bgr[k * 3 * 4096..].as_chunks::<3>().0.iter().zip(dst.as_chunks_mut::<3>().0.iter_mut()) {
            let (r, g, b) = (i32::from(p[2]) << 3, i32::from(p[1]) << 3, i32::from(p[0]) << 3);
            let f = |k: usize| i32::from(t.cbrt[descale(r * t.fwd[k] + g * t.fwd[k + 1] + b * t.fwd[k + 2], XYZ_SHIFT) as usize]);
            let (fx, fy, fz) = (f(0), f(3), f(6));
            o[0] = descale(lscale * fy + lshift, LAB_SHIFT2).clamp(0, 255) as u8;
            o[1] = descale(500 * (fx - fy) + 128 * (1 << LAB_SHIFT2), LAB_SHIFT2).clamp(0, 255) as u8;
            o[2] = descale(200 * (fy - fz) + 128 * (1 << LAB_SHIFT2), LAB_SHIFT2).clamp(0, 255) as u8;
        }
    });
    out
}

/// `cvtColor(COLOR_Lab2LBGR)` of an interleaved 8 bit frame (`Lab2RGBinteger`).
pub fn lab_to_lbgr_8u(lab: &[u8]) -> Vec<u8> {
    const SHIFT: i32 = XYZ_SHIFT + (14 - 12);
    let t = tabs8();
    let mut out = vec![0u8; lab.len()];
    crate::parx::chunks_mut_enum(&mut out[..], 3 * 4096, |k, dst| {
        for (p, o) in lab[k * 3 * 4096..].as_chunks::<3>().0.iter().zip(dst.as_chunks_mut::<3>().0.iter_mut()) {
            let [y, ify] = t.to_yf[usize::from(p[0])];
            let adiv = ((5 * i32::from(p[1]) * 53687 + (1 << 7)) >> 13) - 128 * LUT_BASE / 500;
            let bdiv = ((i32::from(p[2]) * 41943 + (1 << 4)) >> 9) - 128 * LUT_BASE / 200 + 1;
            let x = t.ab_to_xz[(ify + adiv - MIN_AB) as usize];
            let z = t.ab_to_xz[(ify - bdiv - MIN_AB) as usize];
            let c = |k: usize| {
                let v = t.inv[k].wrapping_mul(x).wrapping_add(t.inv[k + 1].wrapping_mul(y)).wrapping_add(t.inv[k + 2].wrapping_mul(z));
                let v = (v.wrapping_add(1 << (SHIFT - 1)) >> SHIFT).clamp(0, 4095);
                (((v << 8) - v) >> 12).clamp(0, 255) as u8
            };
            o[0] = c(6);
            o[1] = c(3);
            o[2] = c(0);
        }
    });
    out
}

// ---- 8 bit sRGB Lab (OpenCV `RGB2Lab_b` / `Lab2RGBinteger` with `srgb = true`) -----------

/// The two tables of the sRGB 8 bit path: the sRGB transfer function on the 256 input levels
/// (`sRGBGammaTab_b`, scaled by `255 * 8`) and its inverse on the 4096 steps of `inv_gamma_shift`.
/// Everything else (`LabCbrtTab_b`, `LabToYF_b`, `abToXZ_b`, the coefficients) is the same as the
/// linear path of [`tabs8`].
struct Tabs8Srgb {
    gamma: Vec<u16>,
    inv_gamma: Vec<u16>,
}

/// `inv_gamma_shift` of the source.
const INV_GAMMA_SHIFT: usize = 12;
/// `INV_GAMMA_TAB_SIZE`.
const INV_GAMMA_TAB_SIZE: usize = 1 << INV_GAMMA_SHIFT;
/// `gamma_shift` of the source.
const GAMMA_SHIFT: usize = 3;

fn tabs8_srgb() -> &'static Tabs8Srgb {
    static TABS: std::sync::OnceLock<Tabs8Srgb> = std::sync::OnceLock::new();
    TABS.get_or_init(|| {
        let int_scale = (255 * (1 << GAMMA_SHIFT)) as f32;
        let gamma = (0..256)
            .map(|i| {
                let x = i as f32 / 255.0_f32;
                (int_scale * apply_gamma(x)).round_ties_even() as u16
            })
            .collect();
        let inv_gamma = (0..INV_GAMMA_TAB_SIZE)
            .map(|i| {
                let x = i as f32 / INV_GAMMA_TAB_SIZE as f32;
                (255.0_f32 * apply_inv_gamma(x)).round_ties_even() as u16
            })
            .collect();
        Tabs8Srgb { gamma, inv_gamma }
    })
}

/// `cvtColor(COLOR_BGR2Lab)` of an interleaved 8 bit frame: the sRGB transfer function, the
/// integer XYZ matrix, the cube root table and the integer Lab scales of `RGB2Lab_b`.
pub fn bgr_to_lab_srgb_8u(bgr: &[u8]) -> Vec<u8> {
    let t = tabs8();
    let gamma = &tabs8_srgb().gamma;
    let cbrt = &t.cbrt;
    let descale = |v: i32, n: i32| (v + (1 << (n - 1))) >> n;
    let (lscale, lshift) = ((116 * 255 + 50) / 100, -((16 * 255 * (1 << LAB_SHIFT2) + 50) / 100));
    let mut out = vec![0u8; bgr.len()];
    crate::parx::chunks_mut_enum(&mut out[..], 3 * 4096, |k, dst| {
        for (p, o) in bgr[k * 3 * 4096..].as_chunks::<3>().0.iter().zip(dst.as_chunks_mut::<3>().0.iter_mut()) {
            let (r, g, b) = (i32::from(gamma[usize::from(p[2])]), i32::from(gamma[usize::from(p[1])]), i32::from(gamma[usize::from(p[0])]));
            let f = |k: usize| i32::from(cbrt[descale(r * t.fwd[k] + g * t.fwd[k + 1] + b * t.fwd[k + 2], XYZ_SHIFT) as usize]);
            let (fx, fy, fz) = (f(0), f(3), f(6));
            o[0] = descale(lscale * fy + lshift, LAB_SHIFT2).clamp(0, 255) as u8;
            o[1] = descale(500 * (fx - fy) + 128 * (1 << LAB_SHIFT2), LAB_SHIFT2).clamp(0, 255) as u8;
            o[2] = descale(200 * (fy - fz) + 128 * (1 << LAB_SHIFT2), LAB_SHIFT2).clamp(0, 255) as u8;
        }
    });
    out
}

/// `cvtColor(COLOR_Lab2BGR)` of an interleaved 8 bit frame: `Lab2RGBinteger` with the sRGB
/// inverse transfer function (`sRGBInvGammaTab_b`).
pub fn lab_to_bgr_srgb_8u(lab: &[u8]) -> Vec<u8> {
    const SHIFT: i32 = XYZ_SHIFT + (14 - 12);
    let t = tabs8();
    let inv_gamma = &tabs8_srgb().inv_gamma;
    let mut out = vec![0u8; lab.len()];
    crate::parx::chunks_mut_enum(&mut out[..], 3 * 4096, |k, dst| {
        for (p, o) in lab[k * 3 * 4096..].as_chunks::<3>().0.iter().zip(dst.as_chunks_mut::<3>().0.iter_mut()) {
            let [y, ify] = t.to_yf[usize::from(p[0])];
            let adiv = ((5 * i32::from(p[1]) * 53687 + (1 << 7)) >> 13) - 128 * LUT_BASE / 500;
            let bdiv = ((i32::from(p[2]) * 41943 + (1 << 4)) >> 9) - 128 * LUT_BASE / 200 + 1;
            let x = t.ab_to_xz[(ify + adiv - MIN_AB) as usize];
            let z = t.ab_to_xz[(ify - bdiv - MIN_AB) as usize];
            let c = |k: usize| {
                let v = t.inv[k].wrapping_mul(x).wrapping_add(t.inv[k + 1].wrapping_mul(y)).wrapping_add(t.inv[k + 2].wrapping_mul(z));
                let v = (v.wrapping_add(1 << (SHIFT - 1)) >> SHIFT).clamp(0, INV_GAMMA_TAB_SIZE as i32 - 1);
                inv_gamma[v as usize].min(255) as u8
            };
            o[0] = c(6);
            o[1] = c(3);
            o[2] = c(0);
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // A 6x6 frame: `np.random.default_rng(5).integers(0, 256, (6, 6, 3))`.
    const BGR: [u8; 108] = [
        171, 206, 5, 206, 120, 131, 161, 73, 250, 13, 71, 98, 146, 104, 33, 11, 0, 12, 38, 255, 48, 167, 192, 60, 72, 111, 67, 249, 45,
        229, 204, 216, 29, 100, 160, 126, 170, 173, 169, 15, 245, 142, 231, 69, 92, 225, 47, 16, 95, 173, 31, 222, 87, 58, 139, 229, 226,
        223, 78, 4, 199, 181, 197, 0, 9, 128, 85, 111, 238, 52, 135, 83, 75, 206, 39, 81, 30, 38, 71, 178, 148, 114, 43, 204, 204, 60, 15,
        81, 37, 204, 133, 129, 74, 129, 247, 60, 196, 3, 80, 238, 223, 21, 215, 216, 116, 94, 250, 243,
    ];
    // `cv2.cvtColor(bgr, cv2.COLOR_BGR2Lab)` of the same frame.
    const LAB_SRGB: [u8; 108] = [
        190, 77, 133, 140, 153, 85, 152, 201, 119, 82, 134, 164, 106, 121, 99, 2, 134, 125, 225, 45, 207, 180, 87, 130, 109, 104, 145, 147,
        216, 66, 200, 83, 122, 158, 105, 156, 180, 126, 129, 223, 68, 211, 106, 181, 49, 85, 185, 39, 159, 74, 158, 109, 164, 56, 227, 114,
        172, 100, 167, 50, 193, 137, 121, 67, 174, 167, 158, 175, 166, 131, 95, 166, 186, 62, 180, 38, 148, 98, 175, 102, 178, 119, 194,
        127, 85, 171, 51, 116, 193, 146, 129, 111, 120, 221, 58, 172, 74, 194, 48, 208, 90, 108, 206, 99, 119, 243, 107, 199,
    ];
    // `cv2.cvtColor(lab, cv2.COLOR_Lab2BGR)` of that Lab frame.
    const BACK_SRGB: [u8; 108] = [
        173, 207, 0, 206, 120, 133, 162, 73, 250, 14, 71, 98, 145, 104, 32, 10, 0, 15, 38, 255, 45, 168, 192, 61, 72, 111, 67, 249, 46,
        230, 204, 216, 31, 99, 160, 126, 171, 174, 170, 13, 245, 141, 231, 69, 89, 225, 48, 20, 95, 173, 26, 222, 87, 59, 138, 229, 226,
        223, 77, 16, 199, 182, 198, 0, 11, 128, 85, 112, 238, 53, 136, 83, 75, 206, 43, 80, 29, 39, 72, 178, 149, 115, 42, 204, 204, 60,
        15, 81, 37, 205, 133, 129, 74, 129, 247, 62, 197, 7, 79, 239, 223, 29, 216, 216, 117, 95, 250, 244,
    ];
    // `cv2.cvtColor(bgr, cv2.COLOR_LBGR2Lab)` and `COLOR_Lab2LBGR`: the linear variant.
    const LAB_LIN: [u8; 108] = [
        213, 79, 124, 195, 141, 104, 187, 176, 114, 154, 127, 173, 170, 114, 107, 29, 162, 108, 230, 64, 186, 214, 97, 126, 175, 109, 140,
        175, 195, 82, 220, 89, 119, 206, 114, 145, 219, 127, 129, 235, 87, 204, 165, 158, 79, 135, 152, 62, 200, 83, 143, 169, 140, 84,
        242, 120, 151, 154, 129, 74, 226, 132, 124, 110, 180, 183, 199, 151, 149, 188, 103, 158, 213, 75, 159, 112, 146, 99, 215, 110, 162,
        162, 181, 115, 143, 139, 72, 157, 181, 126, 188, 115, 122, 232, 81, 148, 109, 204, 54, 223, 90, 113, 230, 110, 122, 248, 114, 170,
    ];
    const BACK_LIN: [u8; 108] = [
        171, 206, 3, 207, 120, 132, 159, 72, 249, 12, 71, 98, 145, 104, 34, 10, 0, 11, 38, 254, 48, 167, 193, 59, 72, 111, 65, 247, 44,
        231, 204, 215, 28, 100, 159, 125, 169, 173, 170, 15, 245, 141, 232, 69, 91, 224, 47, 16, 95, 173, 30, 222, 87, 58, 140, 229, 227,
        223, 78, 3, 201, 183, 195, 0, 9, 127, 83, 111, 236, 52, 135, 82, 74, 206, 38, 80, 29, 38, 72, 179, 147, 113, 42, 204, 205, 60, 13,
        82, 37, 204, 133, 129, 74, 129, 248, 61, 194, 2, 80, 235, 222, 23, 217, 217, 116, 95, 250, 242,
    ];

    #[test]
    fn eight_bit_linear_lab_matches_opencv() {
        assert_eq!(lbgr_to_lab_8u(&BGR), LAB_LIN);
        assert_eq!(lab_to_lbgr_8u(&LAB_LIN), BACK_LIN);
    }

    #[test]
    fn eight_bit_srgb_lab_matches_opencv() {
        assert_eq!(bgr_to_lab_srgb_8u(&BGR), LAB_SRGB);
        assert_eq!(lab_to_bgr_srgb_8u(&LAB_SRGB), BACK_SRGB);
    }
}
