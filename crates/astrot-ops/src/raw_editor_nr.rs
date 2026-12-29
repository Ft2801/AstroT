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

/// The pixels worked out side by side.
const LANES: usize = 16;

/// One value for each pixel of a block.
type Block = [f32; LANES];

/// A block worked out one pixel at a time by `f`.
#[inline(always)]
fn block(f: impl Fn(usize) -> f32) -> Block {
    let mut out = [0.0; LANES];
    for (i, v) in out.iter_mut().enumerate() {
        *v = f(i);
    }
    out
}

/// What the taps read: the luminance of the image as it was and, for the colour pass, its red and
/// blue less the luminance.
struct Snapshot {
    w: usize,
    h: usize,
    luma: Vec<f32>,
    red: Vec<f32>,
    blue: Vec<f32>,
}

impl Snapshot {
    /// Of planar samples: a mono image stands for three equal channels.
    fn new(data: &[f32], w: usize, h: usize, channels: usize, color: bool) -> Self {
        let np = w * h;
        let (r, g, b) =
            if channels >= 3 { (&data[..np], &data[np..2 * np], &data[2 * np..3 * np]) } else { (&data[..np], &data[..np], &data[..np]) };
        let luma = crate::parx::collect_range(np, |i| get_luma(r[i].max(0.0), g[i].max(0.0), b[i].max(0.0)));
        let less = |plane: &[f32]| if color { crate::parx::collect_range(np, |i| plane[i].max(0.0) - luma[i]) } else { Vec::new() };
        let (red, blue) = (less(r), less(b));
        Self { w, h, luma, red, blue }
    }

    /// Where the taps `dx`, `dy` pixels from the ones that start at (`x`, `y`) fall.
    #[inline(always)]
    fn places(&self, x: usize, y: usize, dx: &Block, dy: &Block) -> [usize; LANES] {
        let mut at = [0i32; LANES];
        for (i, at) in at.iter_mut().enumerate() {
            let across = (dx[i].round() as i32 + (x + i) as i32).clamp(0, self.w as i32 - 1);
            let down = (dy[i].round() as i32 + y as i32).clamp(0, self.h as i32 - 1);
            *at = down * self.w as i32 + across;
        }
        at.map(|at| at as usize)
    }
}

/// The settings of a run, and what they give for every pixel.
struct Reduction {
    luma: f32,
    color: f32,
    res_factor: f32,
}

impl Reduction {
    /// The luminance pass on the pixels from (`x`, `y`) on: a 5x5 adaptive bilateral with bisquare
    /// outlier rejection.
    #[inline(always)]
    fn luminance(&self, from: &Snapshot, x: usize, y: usize, center: &Block) -> Block {
        let l_curve = self.luma.sqrt();
        let stride_f = mix(1.0, 2.0, smoothstep(0.45, 0.95, self.luma)) * self.res_factor;
        let extra = (stride_f - 1.0).clamp(0.0, 1.0);
        let l_spatial = mix(1.0, 1.5, l_curve);
        let l_spat_n = -1.0 / (2.0 * l_spatial * l_spatial).max(1e-6);
        let jx = block(|i| (hash((x + i) as f32, y as f32) - 0.5) * 2.0 * extra);
        let jy = block(|i| (hash((x + i) as f32 + 17.31, y as f32 + 71.13) - 0.5) * 2.0 * extra);

        // the taps after the pixel itself, in the order of the ring
        let (mut taps, mut spat) = ([*center; 25], [1.0f32; 25]);
        let (mut lmin, mut lmax) = (*center, *center);
        for (k, (dx, dy)) in RING_OFFSETS.iter().enumerate() {
            let grow = 1.0 + extra * if dx.abs().max(dy.abs()) == 2 { 1.0 } else { 0.5 };
            let at = from.places(x, y, &block(|i| *dx as f32 * grow + jx[i]), &block(|i| *dy as f32 * grow + jy[i]));
            let tap = at.map(|at| from.luma[at]);
            for i in 0..LANES {
                lmin[i] = lmin[i].min(tap[i]);
                lmax[i] = lmax[i].max(tap[i]);
            }
            taps[k + 1] = tap;
            spat[k + 1] = ((dx * dx + dy * dy) as f32 * l_spat_n).exp();
        }

        let edge_strength = block(|i| smoothstep(0.04, 0.20, lmax[i] - lmin[i]));
        let edge_midpoint = block(|i| (lmin[i] + lmax[i]) * 0.5);
        let l_range_tol = block(|i| mix(mix(0.025, 0.075, l_curve), mix(0.010, 0.025, l_curve), edge_strength[i]));
        let (mut gates, mut sum, mut weight) = ([[0.0f32; LANES]; 25], [0.0f32; LANES], [0.0f32; LANES]);
        for ((tap, gate), sk) in taps.iter().zip(&mut gates).zip(&spat) {
            for i in 0..LANES {
                let diff = (tap[i] - center[i]).abs();
                let g_range = 1.0 - smoothstep(l_range_tol[i] * 0.6, l_range_tol[i], diff);
                let same = (tap[i] > edge_midpoint[i]) == (center[i] > edge_midpoint[i]);
                let g_edge = mix(1.0, if same { 1.0 } else { 0.0 }, edge_strength[i]);
                let wgt = sk * g_range * g_edge;
                gate[i] = wgt;
                sum[i] += tap[i] * wgt;
                weight[i] += wgt;
            }
        }
        let initial_mean = block(|i| sum[i] / weight[i].max(1e-4));

        // the samples far from that mean count less, or nothing
        let outlier_tol = block(|i| mix(0.07, 0.025, edge_strength[i]));
        let (mut sum, mut weight) = ([0.0f32; LANES], [0.0f32; LANES]);
        for (tap, gate) in taps.iter().zip(&gates) {
            for i in 0..LANES {
                let r = (tap[i] - initial_mean[i]).abs() / outlier_tol[i];
                let bisq = (1.0 - r * r).max(0.0);
                let w = if gate[i] > 0.0001 { gate[i] * bisq * bisq } else { 0.0 };
                sum[i] += tap[i] * w;
                weight[i] += w;
            }
        }
        block(|i| {
            let robust = if weight[i] > 0.01 { sum[i] / weight[i].max(1e-6) } else { initial_mean[i] };
            mix(center[i], robust, self.luma * mix(1.0, 0.6, edge_strength[i]))
        })
    }

    /// The colour pass: a broad bilateral over the red and the blue less the luminance, with a gate on
    /// the luminance and one on the colour.
    #[inline(always)]
    fn colour(&self, from: &Snapshot, x: usize, y: usize, center: &Block, red: &Block, blue: &Block) -> (Block, Block) {
        let c_curve = self.color.sqrt();
        let stride_f = mix(2.0, 3.5, c_curve) * self.res_factor;
        let c_spatial = mix(2.0, 3.5, c_curve);
        let c_spat_n = -1.0 / (2.0 * c_spatial * c_spatial).max(1e-6);
        let luma_tol = mix(0.12, 0.04, c_curve);
        let luma_n = -1.0 / (2.0 * luma_tol * luma_tol).max(1e-6);
        let chroma_tol = mix(0.20, 0.08, c_curve);
        let chroma_n = -1.0 / (2.0 * chroma_tol * chroma_tol).max(1e-6);
        let jx = block(|i| (hash((x + i) as f32 + 43.7, y as f32 + 91.1) - 0.5) * stride_f * 0.5);
        let jy = block(|i| (hash((x + i) as f32 + 73.3, y as f32 + 17.9) - 0.5) * stride_f * 0.5);

        let (mut sum_r, mut sum_b, mut w_sum) = (*red, *blue, [1.0f32; LANES]);
        for (dx, dy) in RING_OFFSETS {
            let at = from.places(x, y, &block(|i| dx as f32 * stride_f + jx[i]), &block(|i| dy as f32 * stride_f + jy[i]));
            let (luma, r, b) = (at.map(|at| from.luma[at]), at.map(|at| from.red[at]), at.map(|at| from.blue[at]));
            let w_s = ((dx * dx + dy * dy) as f32 * c_spat_n).exp();
            for i in 0..LANES {
                let (dl, dr, db) = (luma[i] - center[i], r[i] - red[i], b[i] - blue[i]);
                let wgt = w_s * crate::parx::weight::exp32(dl * dl * luma_n + (dr * dr + db * db) * chroma_n);
                sum_r[i] += r[i] * wgt;
                sum_b[i] += b[i] * wgt;
                w_sum[i] += wgt;
            }
        }
        let mixed = |own: &Block, sum: &Block| block(|i| mix(own[i], sum[i] / w_sum[i].max(1e-6), self.color));
        (mixed(red, &sum_r), mixed(blue, &sum_b))
    }

    /// The pixels from (`x`, `y`) on, whose samples are `r`, `g` and `b`.
    #[inline(always)]
    fn pixels(&self, from: &Snapshot, x: usize, y: usize, rgb: [Block; 3]) -> [Block; 3] {
        let rgb = rgb.map(|c| c.map(|v| v.max(0.0)));
        let center = block(|i| get_luma(rgb[0][i], rgb[1][i], rgb[2][i]));
        let mut chroma = rgb.map(|c| block(|i| c[i] - center[i]));
        let luma = if self.luma > 0.001 { self.luminance(from, x, y, &center) } else { center };
        if self.color > 0.001 {
            let (red, blue) = self.colour(from, x, y, &center, &chroma[0], &chroma[2]);
            chroma = [red, block(|i| -(LUMA_COEFF[0] * red[i] + LUMA_COEFF[2] * blue[i]) / LUMA_COEFF[1]), blue];
        }
        chroma.map(|c| block(|i| luma[i] + c[i]))
    }

    /// The row `y`, its channels in `rows`: a single one stands for three.
    #[inline(always)]
    fn row<const N: usize>(&self, from: &Snapshot, y: usize, mut rows: [&mut [f32]; N]) {
        let w = from.w;
        for x in (0..w).step_by(LANES) {
            let many = LANES.min(w - x);
            let mut own = [[0.0f32; LANES]; N];
            for (own, row) in own.iter_mut().zip(&rows) {
                own[..many].copy_from_slice(&row[x..x + many]);
            }
            let out = self.pixels(from, x, y, [own[0], own[N / 2], own[N - 1]]);
            for (row, out) in rows.iter_mut().zip(&out) {
                row[x..x + many].copy_from_slice(&out[..many]);
            }
        }
    }
}

/// RapidRAW `apply_noise_reduction` over the whole buffer, in place.
///
/// All taps sample a snapshot of the input (as the GPU shader reads the input texture),
/// so the result is identical to the one-pass GPU version. `scale` is RapidRAW's
/// preview scale; the editor passes 1.0 (full resolution).
pub fn apply_noise_reduction(data: &mut [f32], w: usize, h: usize, channels: usize, luma_amount: f32, color_amount: f32, scale: f32) {
    let run =
        Reduction { luma: luma_amount.clamp(0.0, 1.0), color: color_amount.clamp(0.0, 1.0), res_factor: scale.sqrt().clamp(0.5, 2.0) };
    if run.luma < 0.001 && run.color < 0.001 {
        return;
    }
    let from = Snapshot::new(data, w, h, channels, run.color > 0.001);
    let np = w * h;
    if channels >= 3 {
        let (r_plane, rest) = data.split_at_mut(np);
        let (g_plane, b_rest) = rest.split_at_mut(np);
        crate::parx::chunks_mut_enum3(r_plane, g_plane, &mut b_rest[..np], w, |y, r, g, b| run.row(&from, y, [r, g, b]));
    } else {
        crate::parx::chunks_mut_enum(&mut data[..np], w, |y, row| run.row(&from, y, [row]));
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
