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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use astrot_ops::display_stretch::{
    DisplayStretch, LEVELS_12, LEVELS_24, black_and_median, build_lut, display_stretch, histogram, lut_from_sample,
};

#[test]
fn black_point_and_median_follow_the_reference_arithmetic_on_hand_histograms() {
    let maxv = LEVELS_12; // 4095
    // All the mass on one bin: median equals the bin; the degenerate robust std is
    // sqrt(1e-12), so the black point truncates to med-1 (sigma=3 and 1e-6 std).
    let mut h = vec![0u64; maxv as usize + 1];
    h[100] = 200;
    assert_eq!(black_and_median(&h, 3.0, maxv, false), (99, 100));
    // The 0.1% quantile floor is the median bin itself when the previous bin is empty of 0.2%:
    // with the same shape at a different scale the floor keeps bp bound to the mass bin.
    let mut h = vec![0u64; maxv as usize + 1];
    h[10] = 50;
    h[20] = 50;
    assert_eq!(black_and_median(&h, 3.0, maxv, false), (9, 10));
    // Broad distribution over 1000 consecutive bins: med = 499, mean_low = 249.5,
    // var = (500^2 - 1)/12, std = 144.36, bp = trunc(499 - 3 * std) = trunc(65.9) = 65
    // (0.1% floor is bin 0).
    let mut h = vec![0u64; maxv as usize + 1];
    for bin in h.iter_mut().take(1000) {
        *bin = 1;
    }
    assert_eq!(black_and_median(&h, 3.0, maxv, false), (65, 499));
    // no_black_clip: the black point is the first non-zero bin.
    let mut h = vec![0u64; maxv as usize + 1];
    h[17] = 4;
    h[900] = 8;
    assert_eq!(black_and_median(&h, 3.0, maxv, true), (17, 900));
}

#[test]
fn the_mtf_lut_maps_the_rescaled_median_onto_the_target_exactly() {
    let maxv = LEVELS_12;
    // bp = 0, sample median at level 2048 -> r = 2048/4095 at i = 2048.
    let lut = build_lut(0, 0.25, 2048.0, maxv);
    assert_eq!(lut.len(), maxv as usize + 1);
    assert_eq!(lut[0], 0.0, "the first element is always black");
    // closed form: (m-1)t*r / (m(t+r-1) - t*r) at r = m == t.
    let m = 2048.0 / 4095.0;
    let r = (2048f32 - 0f32) / 4095f32;
    let expect = ((m as f32 - 1.0) * 0.25f32 * r) / (m as f32 * (0.25f32 + r - 1.0) - 0.25f32 * r);
    let expect = expect.clamp(0.0, 1.0);
    assert!((lut[2048] - expect).abs() < 1e-7, "lut == closed form: {} vs {expect}", lut[2048]);
    assert!((lut[2048] - 0.25).abs() < 2e-4, "median maps onto the target: {}", lut[2048]);
    // Bright end saturates on 1.0 with the same closed form at r = 1.
    assert!((lut[maxv as usize] - 1.0).abs() < 2e-7, "lut end {}", lut[maxv as usize]);
    // Monotone non-decreasing table.
    for w in lut.windows(2) {
        assert!(w[1] >= w[0] - f32::EPSILON, "lut not monotone");
    }
    // lut_from_sample reproduces the hist-driven chain bit for bit, including the
    // degenerate case where the sample median lands on the black mass (m = 1e-9):
    // 1800 pixels at level 820 forms the median, so bp = med = 820.
    let mut sample = vec![0u32; 3072];
    sample[..1800].fill(820);
    sample[1800..].fill(2460);
    let lut2 = lut_from_sample(&sample, 0.25, 3.0, maxv, false);
    let (bp, med) = black_and_median(&histogram(&sample, maxv), 3.0, maxv, false);
    assert_eq!((bp, med), (820, 820));
    assert_eq!(lut2, build_lut(820, 0.25, 820.0, maxv));
    assert_eq!(lut2[820], 0.0, "the black point level is black: {}", lut2[820]);
    assert!(lut2[maxv as usize] >= 0.999999, "the far end saturates: {}", lut2[maxv as usize]);
}

#[test]
fn integrated_stretch_respects_layouts_channels_and_the_fourth_channel_copy() {
    // A two-level 64x48 mono image: 983 pixels at 820, 2089 at 2460 (level/4095).
    let (w, h) = (64usize, 48usize);
    let level = |v: u32| v as f32 / LEVELS_12 as f32;
    let mut img = Vec::with_capacity(w * h);
    img.extend(std::iter::repeat_n(level(820), 983));
    img.extend(std::iter::repeat_n(level(2460), w * h - 983));
    let opts = DisplayStretch { target: 0.25, sigma: 3.0, linked: false, no_black_clip: false, levels: LEVELS_12 };
    let r = display_stretch(&img, w, h, 1, false, opts);
    assert!(r.channels.is_empty(), "mono keeps only the primary LUT");
    // The engine's quantize is `v * maxv + 0.5 floor`: 820/4095 maps exactly onto 820.
    let quant = |v: f32| ((v.clamp(0.0, 1.0) * LEVELS_12 as f32 + 0.5) as u32).min(LEVELS_12);
    assert_eq!(quant(level(820)), 820);
    assert_eq!(quant(level(2460)), 2460);
    // The LUT is applied verbatim at those levels.
    for &i in &[10usize, 2111] {
        assert_eq!(r.values[i], r.primary[quant(img[i]) as usize], "lut mapping at {i}");
    }
    // bp = 820: the black mass sits exactly at 0; the median mass sits on the target
    // (r == m at i == med, same f32 shape as the closed form in the pure LUT test).
    assert_eq!(r.primary[820], 0.0, "the 820 mass is the black point: {}", r.primary[820]);
    assert!((r.primary[2460] - 0.25).abs() < 2e-4, "the median mass maps onto the target: {}", r.primary[2460]);
    // Identical RGB channels (pixel-major = interleaved layout): linked keeps one LUT,
    // unlinked three and all equal.
    let rgb: Vec<f32> = img.iter().flat_map(|v| [*v, *v, *v]).collect();
    let rl = display_stretch(&rgb, w, h, 3, true, DisplayStretch { linked: true, ..opts });
    assert!(rl.channels.is_empty(), "linked -> primary only");
    let ru = display_stretch(&rgb, w, h, 3, true, opts);
    assert_eq!(ru.channels.len(), 2, "unlinked -> green/blue extra LUTs");
    assert_eq!(ru.primary, ru.channels[0]);
    assert_eq!(ru.primary, ru.channels[1]);
    // The 4th channel is copied as `level / maxv` exactly (reference convention).
    let rgba: Vec<f32> = img.iter().flat_map(|v| [0.5, *v, 0.25, *v]).collect();
    let r4 = display_stretch(&rgba, w, h, 4, true, opts);
    for pix in [7usize, 2000] {
        let i = pix * 4 + 3;
        let q = (rgba[i] * LEVELS_12 as f32).round() / LEVELS_12 as f32;
        assert_eq!(r4.values[i], q, "alpha passthrough at {i}");
    }
    // Interleaved and planar mono are identical, bit for bit.
    let p: Vec<f32> = img.clone();
    let rp = display_stretch(&p, w, h, 1, true, opts);
    assert_eq!(rp.values, r.values);
    // levels below the 12-bit minimum clamp silently to 4095.
    let clamped = display_stretch(&img, w, h, 1, false, DisplayStretch { levels: 8, ..opts });
    assert_eq!(clamped.primary.len(), LEVELS_12 as usize + 1);
    let _ = LEVELS_24;
}
