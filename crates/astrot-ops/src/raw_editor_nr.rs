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
// This file is derived from or incorporates code from RapidRAW
// (https://github.com/CyberTimon/RapidRAW), Copyright (C) Timon Kach,
// licensed under AGPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

const LUMA_COEFF: [f32; 3] = [0.2126, 0.7152, 0.0722];

fn get_luma(r: f32, g: f32, b: f32) -> f32 {
    r * LUMA_COEFF[0] + g * LUMA_COEFF[1] + b * LUMA_COEFF[2]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// WGSL `hash(vec2 p)`: fract hash used for the sub-pixel jitter of NR taps.
fn hash(px: f32, py: f32) -> f32 {
    let fract01 = |v: f32| (v * 0.1031).abs().fract();
    let (mut x, mut y, mut z) = (fract01(px), fract01(py), fract01(px)); // .xyx swizzle
    let d = x * (y + 33.33) + y * (z + 33.33) + z * (x + 33.33);
    x = (x + d).abs().fract();
    y = (y + d).abs().fract();
    z = (z + d).abs().fract();
    ((x + y) * z).abs().fract()
}

/// A 24-tap ring (excluding the centre) reproduced in the exact order the shader builds
/// `l0..l5`: row -2 left to right, then rows -1..2 skipping the centre (0, 0).
const RING_OFFSETS: [(i32, i32); 24] = [
    (-2, -2),
    (-1, -2),
    (0, -2),
    (1, -2),
    (2, -2),
    (-2, -1),
    (-1, -1),
    (0, -1),
    (1, -1),
    (2, -1),
    (-2, 0),
    (-1, 0),
    (1, 0),
    (2, 0),
    (-2, 1),
    (-1, 1),
    (0, 1),
    (1, 1),
    (2, 1),
    (-2, 2),
    (-1, 2),
    (0, 2),
    (1, 2),
    (2, 2),
];

/// Luminance of a jittered, variable-stride tap of the ORIGINAL snapshot.
#[allow(clippy::too_many_arguments)]
fn nr_luma_tap(orig: &[f32], w: usize, h: usize, channels: usize, cx: i32, cy: i32, dx: i32, dy: i32, extra: f32, jx: f32, jy: f32) -> f32 {
    let ring = dx.abs().max(dy.abs()) as usize;
    let ring_factor = if ring == 2 { 1.0 } else { 0.5 };
    let grow = 1.0 + extra * ring_factor;
    let ox = ((dx as f32 * grow + jx).round() as i32 + cx).clamp(0, w as i32 - 1) as usize;
    let oy = ((dy as f32 * grow + jy).round() as i32 + cy).clamp(0, h as i32 - 1) as usize;
    let (r, g, b) = planar_rgb(orig, w, h, channels, ox, oy);
    get_luma(r.max(0.0), g.max(0.0), b.max(0.0))
}

/// Planar channel read: (r, g, b) at pixel (x, y), mono buffers broadcast the channel.
fn planar_rgb(data: &[f32], w: usize, h: usize, channels: usize, x: usize, y: usize) -> (f32, f32, f32) {
    let np = w * h;
    let i = y * w + x;
    if channels >= 3 { (data[i], data[np + i], data[2 * np + i]) } else { (data[i], data[i], data[i]) }
}

/// Bisquare outlier accumulation (WGSL `nr_accum_outlier`).
fn nr_accum_outlier(acc: &mut [f32; 2], l: f32, init_w: f32, mean: f32, tol: f32) {
    if init_w > 0.0001 {
        let d = l - mean;
        let r = d.abs() / tol;
        let bisq = (1.0 - r * r).max(0.0);
        let w = init_w * bisq * bisq;
        acc[0] += l * w;
        acc[1] += w;
    }
}

/// RGB of a jittered, strided tap of the ORIGINAL snapshot (colour-NR pass).
#[allow(clippy::too_many_arguments)]
fn nr_chroma_tap(
    orig: &[f32],
    w: usize,
    h: usize,
    channels: usize,
    cx: i32,
    cy: i32,
    dx: f32,
    dy: f32,
    jx: f32,
    jy: f32,
) -> (f32, f32, f32) {
    let ox = ((dx + jx).round() as i32 + cx).clamp(0, w as i32 - 1) as usize;
    let oy = ((dy + jy).round() as i32 + cy).clamp(0, h as i32 - 1) as usize;
    let (r, g, b) = planar_rgb(orig, w, h, channels, ox, oy);
    (r.max(0.0), g.max(0.0), b.max(0.0))
}

/// One pixel of `apply_noise_reduction` (WGSL), given the ORIGINAL snapshot in `orig`.
#[allow(clippy::too_many_arguments)]
fn noise_reduction_pixel(
    orig: &[f32],
    w: usize,
    h: usize,
    channels: usize,
    x: usize,
    y: usize,
    luma_amount: f32,
    color_amount: f32,
    res_factor: f32,
) -> (f32, f32, f32) {
    let luma_a = luma_amount.clamp(0.0, 1.0);
    let color_a = color_amount.clamp(0.0, 1.0);

    let (r, g, b) = planar_rgb(orig, w, h, channels, x, y);
    let (r0, g0, b0) = (r.max(0.0), g.max(0.0), b.max(0.0));
    let center_luma = get_luma(r0, g0, b0);
    let center_chroma = [r0 - center_luma, g0 - center_luma, b0 - center_luma];

    let (cx, cy) = (x as i32, y as i32);
    let mut new_luma = center_luma;
    let mut new_chroma = center_chroma;

    // ---- Luminance pass: 5x5 adaptive bilateral with bisquare outlier rejection ----
    if luma_a > 0.001 {
        let l_curve = luma_a.sqrt();
        let stride_f = mix(1.0, 2.0, smoothstep(0.45, 0.95, luma_a)) * res_factor;
        let extra = (stride_f - 1.0).clamp(0.0, 1.0);

        let l_spatial = mix(1.0, 1.5, l_curve);
        let l_spat_n = -1.0 / (2.0 * l_spatial * l_spatial).max(1e-6);

        let h1 = hash(x as f32, y as f32);
        let h2 = hash(x as f32 + 17.31, y as f32 + 71.13);
        let jx = (h1 - 0.5) * 2.0 * extra;
        let jy = (h2 - 0.5) * 2.0 * extra;

        // Spatial weights s(k) with the ring ordering of the shader (sp0..sp5 flattened).
        let e1 = (1.0 * l_spat_n).exp();
        let e2 = (2.0 * l_spat_n).exp();
        let e4 = (4.0 * l_spat_n).exp();
        let e5 = l_spat_n.mul_add(4.0, l_spat_n).exp();
        let e8 = (8.0 * l_spat_n).exp();
        let spat: [f32; 24] = [e8, e5, e4, e5, e8, e5, e2, e1, e2, e5, e4, e1, e1, e4, e5, e2, e1, e2, e5, e8, e5, e4, e5, e8];

        // Ring tap luminances (round only once the offsets resolve to integral taps).
        let mut taps = [0.0f32; 24];
        for (k, (dx, dy)) in RING_OFFSETS.iter().enumerate() {
            taps[k] = nr_luma_tap(orig, w, h, channels, cx, cy, *dx, *dy, extra, jx, jy);
        }

        let lmin = taps.iter().fold(center_luma, |m, &v| m.min(v));
        let lmax = taps.iter().fold(center_luma, |m, &v| m.max(v));

        let luma_range = lmax - lmin;
        let edge_strength = smoothstep(0.04, 0.20, luma_range);
        let edge_midpoint = (lmin + lmax) * 0.5;
        let center_side = center_luma > edge_midpoint;

        let l_range_tol = mix(mix(0.025, 0.075, l_curve), mix(0.010, 0.025, l_curve), edge_strength);

        let mut samp_luma = [0.0f32; 25];
        let mut samp_gate = [0.0f32; 25];
        samp_luma[0] = center_luma;
        let mut sum_a = 0.0f32;
        let mut w_a = 0.0f32;
        for k in 0..25 {
            let lk = if k == 0 { center_luma } else { taps[k - 1] };
            let sk = if k == 0 { 1.0 } else { spat[k - 1] };
            samp_luma[k] = lk;
            let diff = (lk - center_luma).abs();
            let g_range = 1.0 - smoothstep(l_range_tol * 0.6, l_range_tol, diff);
            let s_side = lk > edge_midpoint;
            let g_side = if s_side == center_side { 1.0 } else { 0.0 };
            let g_edge = mix(1.0, g_side, edge_strength);
            let wgt = sk * g_range * g_edge;
            samp_gate[k] = wgt;
            sum_a += lk * wgt;
            w_a += wgt;
        }
        let initial_mean = sum_a / w_a.max(1e-4);

        let outlier_tol = mix(0.07, 0.025, edge_strength);
        let mut acc = [0.0f32; 2];
        for k in 0..25 {
            nr_accum_outlier(&mut acc, samp_luma[k], samp_gate[k], initial_mean, outlier_tol);
        }
        let robust_luma = if acc[1] > 0.01 { acc[0] / acc[1].max(1e-6) } else { initial_mean };

        let strength = luma_a * mix(1.0, 0.6, edge_strength);
        new_luma = mix(center_luma, robust_luma, strength);
    }

    // ---- Colour pass: broad bilateral over (R-Y, B-Y) with luma + chroma gates ----
    if color_a > 0.001 {
        let center_r_y = r0 - center_luma;
        let center_b_y = b0 - center_luma;
        let c_curve = color_a.sqrt();
        let stride_f = mix(2.0, 3.5, c_curve) * res_factor;

        let c_spatial = mix(2.0, 3.5, c_curve);
        let c_spat_n = -1.0 / (2.0 * c_spatial * c_spatial).max(1e-6);

        let luma_tol = mix(0.12, 0.04, c_curve);
        let luma_n = -1.0 / (2.0 * luma_tol * luma_tol).max(1e-6);

        let chroma_tol = mix(0.20, 0.08, c_curve);
        let chroma_n = -1.0 / (2.0 * chroma_tol * chroma_tol).max(1e-6);

        let jh1 = hash(x as f32 + 43.7, y as f32 + 91.1);
        let jh2 = hash(x as f32 + 73.3, y as f32 + 17.9);
        let jx = (jh1 - 0.5) * stride_f * 0.5;
        let jy = (jh2 - 0.5) * stride_f * 0.5;

        let mut sum_r = center_r_y;
        let mut sum_b = center_b_y;
        let mut w_sum = 1.0f32;

        // The shader enumerates the 5x5 grid in (dy, dx) order; the ring set equals
        // RING_OFFSETS but the loop order matters only through jittered rounding.
        for dy in -2..=2_i32 {
            for dx in -2..=2_i32 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let off_x = dx as f32 * stride_f + jx;
                let off_y = dy as f32 * stride_f + jy;
                let (sr, sg, sb) = nr_chroma_tap(orig, w, h, channels, cx, cy, off_x, off_y, 0.0, 0.0);
                let s_luma = get_luma(sr, sg, sb);
                let s_r_y = sr - s_luma;
                let s_b_y = sb - s_luma;

                let r2 = (dx * dx + dy * dy) as f32;
                let w_s = (r2 * c_spat_n).exp();
                let dl = s_luma - center_luma;
                let w_l = (dl * dl * luma_n).exp();
                let dr = s_r_y - center_r_y;
                let db = s_b_y - center_b_y;
                let w_c = ((dr * dr + db * db) * chroma_n).exp();
                let wgt = w_s * w_l * w_c;

                sum_r += s_r_y * wgt;
                sum_b += s_b_y * wgt;
                w_sum += wgt;
            }
        }
        let filtered_r_y = sum_r / w_sum.max(1e-6);
        let filtered_b_y = sum_b / w_sum.max(1e-6);

        let new_r_y = mix(center_r_y, filtered_r_y, color_a);
        let new_b_y = mix(center_b_y, filtered_b_y, color_a);
        let new_g_y = -(LUMA_COEFF[0] * new_r_y + LUMA_COEFF[2] * new_b_y) / LUMA_COEFF[1];
        new_chroma = [new_r_y, new_g_y, new_b_y];
    }

    (new_luma + new_chroma[0], new_luma + new_chroma[1], new_luma + new_chroma[2])
}

/// RapidRAW `apply_noise_reduction` over the whole buffer, in place.
///
/// All taps sample a snapshot of the input (as the GPU shader reads the input texture),
/// so the result is identical to the one-pass GPU version. `scale` is RapidRAW's
/// preview scale; the editor passes 1.0 (full resolution).
pub fn apply_noise_reduction(data: &mut [f32], w: usize, h: usize, channels: usize, luma_amount: f32, color_amount: f32, scale: f32) {
    let luma_a = luma_amount.clamp(0.0, 1.0);
    let color_a = color_amount.clamp(0.0, 1.0);
    if luma_a < 0.001 && color_a < 0.001 {
        return;
    }
    let orig = data.to_vec();
    let res_factor = scale.sqrt().clamp(0.5, 2.0);
    let np = w * h;
    if channels >= 3 {
        let (r_plane, rest) = data.split_at_mut(np);
        let (g_plane, b_rest) = rest.split_at_mut(np);
        let b_plane = &mut b_rest[..np];
        crate::parx::chunks_mut_enum3(r_plane, g_plane, b_plane, w, |y, r_row, g_row, b_row| {
            for x in 0..w {
                let (r, g, b) = noise_reduction_pixel(&orig, w, h, channels, x, y, luma_a, color_a, res_factor);
                r_row[x] = r;
                g_row[x] = g;
                b_row[x] = b;
            }
        });
    } else {
        crate::parx::chunks_mut_enum(&mut data[..np], w, |y, row| {
            for (x, r_out) in row.iter_mut().enumerate() {
                let (r, _, _) = noise_reduction_pixel(&orig, w, h, channels, x, y, luma_a, color_a, res_factor);
                *r_out = r; // r == g == b for mono snapshots
            }
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn make_gradient(w: usize, h: usize) -> Vec<f32> {
        let np = w * h;
        let mut d = vec![0.0f32; np * 3];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let v = (x as f32 / w.max(1) as f32) * 0.5;
                d[i] = v;
                d[np + i] = v;
                d[2 * np + i] = v;
            }
        }
        d
    }

    #[test]
    fn identity_on_zero_amounts() {
        let mut d = make_gradient(16, 16);
        let before = d.clone();
        apply_noise_reduction(&mut d, 16, 16, 3, 0.0, 0.0, 1.0);
        assert_eq!(d, before);
    }

    #[test]
    fn flat_image_stays_flat() {
        let mut d = vec![0.4f32; 24 * 24 * 3];
        apply_noise_reduction(&mut d, 24, 24, 3, 0.9, 0.9, 1.0);
        for (i, &v) in d.iter().enumerate() {
            assert!((v - 0.4).abs() < 1e-4, "flat image moved at {i}: {v}");
        }
    }

    #[test]
    fn reduces_luma_noise_variance() {
        // Small statistical noise on a mid-grey field is smoothed; the filter is
        // edge preserving, so the check uses an amplitude that stays inside the
        // shader's "no edge here" range (luma range under 0.04 taps).
        let (w, h) = (32, 32);
        let mut d = vec![0.5f32; w * h * 3];
        let mut seed = 0x1234_5678u32;
        let mut rand = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let np = w * h;
        for i in 0..np {
            let n = (rand() - 0.5) * 0.03;
            d[i] = 0.5 + n;
            d[np + i] = 0.5 + n;
            d[2 * np + i] = 0.5 + n;
        }
        let var = |data: &[f32]| {
            let n = (w * h * 3) as f32;
            let mean: f32 = data.iter().sum::<f32>() / n;
            data.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n
        };
        let mean_of = |data: &[f32]| data.iter().sum::<f32>() / (w * h * 3) as f32;
        let (noisy, noisy_mean) = (var(&d), mean_of(&d));
        apply_noise_reduction(&mut d, w, h, 3, 1.0, 0.0, 1.0);
        assert!(var(&d) < noisy * 0.6, "luma NR did not reduce variance: {} vs {}", var(&d), noisy);
        assert!((mean_of(&d) - noisy_mean).abs() < 0.01, "luma NR shifted the mean");
    }

    #[test]
    fn preserves_a_hard_edge() {
        // Edge preserving: a step discontinuity must survive luma NR largely intact.
        let (w, h) = (24, 24);
        let np = w * h;
        let mut d = vec![0.0f32; np * 3];
        for i in 0..np {
            let v = if i % w < w / 2 { 0.8 } else { 0.2 };
            d[i] = v;
            d[np + i] = v;
            d[2 * np + i] = v;
        }
        let left_before = d[w / 2 - 1];
        let right_before = d[w / 2];
        apply_noise_reduction(&mut d, w, h, 3, 1.0, 0.0, 1.0);
        let step = d[w / 2 - 1] - d[w / 2];
        assert!(step > (left_before - right_before) * 0.7, "luma NR destroyed the edge: step {step}");
    }

    #[test]
    fn reduces_chroma_noise() {
        // Grey field with random per-pixel tint; colour NR narrows the channel spread.
        let (w, h) = (24, 24);
        let mut d = vec![0.5f32; w * h * 3];
        let mut seed = 0xABCD_EF01u32;
        let mut rand = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let np = w * h;
        for p in 0..np {
            d[p] = (0.5 + (rand() - 0.5) * 0.4).clamp(0.0, 1.0);
            d[2 * np + p] = (0.5 - (rand() - 0.5) * 0.4).clamp(0.0, 1.0);
        }
        let spread = |data: &[f32], c: usize| {
            let mut xs: Vec<f32> = (0..np).map(|p| data[c * np + p]).collect();
            xs.sort_by(f32::total_cmp);
            xs[xs.len() - 1] - xs[0]
        };
        let before = spread(&d, 0);
        apply_noise_reduction(&mut d, w, h, 3, 0.0, 1.0, 1.0);
        assert!(spread(&d, 0) < before * 0.9, "colour NR did not narrow the channel spread");
    }

    #[test]
    fn mono_buffer_is_supported() {
        let d = make_gradient(8, 8);
        let mut mono: Vec<f32> = d[..64].to_vec();
        let before = mono.clone();
        apply_noise_reduction(&mut mono, 8, 8, 1, 1.0, 1.0, 1.0);
        assert!(mono.iter().all(|v| v.is_finite()));
        assert_ne!(mono, before, "colour-only flat channel must still respond");
    }
}
