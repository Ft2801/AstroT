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
// -----------------------------------------------------------------------------

#![cfg(test)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::Engine;
use astrot_core::Image;

fn frame(w: usize, h: usize, c: usize, data: Vec<f32>) -> Engine {
    let mut e = Engine::new();
    e.image = Some(Image::from_planar(w, h, c, data).expect("a frame"));
    e
}

fn plane(e: &Engine, c: usize) -> Vec<f32> {
    e.image().expect("a frame").plane(c).expect("a plane").to_vec()
}

fn run(e: &mut Engine, line: &str) {
    e.exec_line(line).unwrap_or_else(|err| panic!("`{line}`: {err}"));
}

fn mean(v: &[f32]) -> f64 {
    v.iter().map(|x| f64::from(*x)).sum::<f64>() / v.len().max(1) as f64
}

fn std_dev(v: &[f32]) -> f64 {
    let m = mean(v);
    (v.iter().map(|x| (f64::from(*x) - m).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt()
}

fn peak(v: &[f32]) -> f32 {
    v.iter().copied().fold(f32::MIN, f32::max)
}

fn assert_finite(e: &Engine, what: &str) {
    for v in e.image().expect("a frame").data() {
        assert!(v.is_finite(), "{what} left {v} in the frame");
    }
}

/// A star of the given width, on a low background, as a plane of `size` by `size`.
fn blurred_star(size: usize, sigma: f64, amplitude: f32) -> Vec<f32> {
    let c = size as f64 / 2.0;
    (0..size * size)
        .map(|i| {
            let (x, y) = ((i % size) as f64, (i / size) as f64);
            let r2 = (x - c).powi(2) + (y - c).powi(2);
            let star = f64::from(amplitude) * (-r2 / (2.0 * sigma * sigma)).exp();
            (0.02 + star) as f32
        })
        .collect()
}

/// The width of the star: the second moment of the brightness above the background. The level of
/// the frame is taken out first, or the flat part of the plane, which carries far more of the
/// total than a star of a few pixels, would decide the moment and hide a change of the star.
fn width(v: &[f32], size: usize) -> f64 {
    let mut levels: Vec<f32> = v.to_vec();
    crate::parx::sort_total(&mut levels[..]);
    let floor = levels[levels.len() / 2];
    let excess: Vec<f64> = crate::parx::map_collect(v, |x| f64::from((x - floor).max(0.0)));
    let total: f64 = excess.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    let c = size as f64 / 2.0;
    let mut moment = 0.0;
    for (i, value) in excess.iter().enumerate() {
        let (x, y) = ((i % size) as f64, (i / size) as f64);
        moment += value * ((x - c).powi(2) + (y - c).powi(2));
    }
    (moment / total).sqrt()
}

// ------------------------------------------------------------------ deconvolution

/// The seven methods of the one deconvolution tool, on the same blurred star and the same PSF
/// the engine made: each one must make the star narrower and brighter, which is the whole point
/// of a deconvolution, and it must leave nothing non finite behind. The star is wider than the
/// PSF it is blurred by, so a deconvolution has a profile to recover rather than a point, and the
/// second moment of what comes back is a width and not the ringing of an ideal inverse.
#[test]
fn every_deconvolution_method_sharpens_a_blurred_star() {
    const SIZE: usize = 48;
    let methods = ["gaussian", "tstar", "rl", "rldeconv", "sb", "wiener", "vancittert"];
    for method in methods {
        let mut e = frame(SIZE, SIZE, 1, blurred_star(SIZE, 4.0, 0.8));
        // The PSF of the blur that the star carries, made by the engine itself.
        run(&mut e, "makepsf manual -gaussian -fwhm=4.7 -ks=15");
        let before = plane(&e, 0);
        let (w0, p0) = (width(&before, SIZE), peak(&before));
        run(&mut e, &format!("deconv -method={method} -iters=8"));
        let after = plane(&e, 0);
        assert_finite(&e, method);
        let (w1, p1) = (width(&after, SIZE), peak(&after));
        assert!(p1 > p0, "`{method}` did not brighten the centre: {p0} -> {p1}");
        assert!(w1 < w0, "`{method}` did not narrow the star: {w0:.3} -> {w1:.3}");
    }
}

/// Deconvolving a flat field must not invent structure: there is no detail to recover, and a
/// kernel that rings would light up the frame.
#[test]
fn the_deconvolution_of_a_flat_frame_stays_flat() {
    for method in ["gaussian", "rl", "sb", "wiener", "vancittert"] {
        let mut e = frame(32, 32, 1, vec![0.25; 32 * 32]);
        run(&mut e, "makepsf manual -gaussian -fwhm=4 -ks=11");
        run(&mut e, &format!("deconv -method={method} -iters=4"));
        let p = plane(&e, 0);
        assert_finite(&e, method);
        for v in p {
            assert!((v - 0.25).abs() < 3e-3, "`{method}` rang on a flat field: {v}");
        }
    }
}

// ------------------------------------------------------------------ wavelets

/// The decomposition of the one wavelet tool and the reconstruction of the same transform with
/// unit coefficients give the frame back: the pair is a round trip, so the detail planes carry
/// exactly what the reconstruction adds.
#[test]
fn the_wavelet_round_trip_returns_the_frame() {
    const SIZE: usize = 48;
    let data = blurred_star(SIZE, 2.5, 0.7);
    let mut e = frame(SIZE, SIZE, 1, data.clone());
    run(&mut e, "wavelet 3 1");
    run(&mut e, "wrecons 1 1 1 1");
    let back = plane(&e, 0);
    assert_finite(&e, "wavelet round trip");
    let worst = back.iter().zip(data.iter()).map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
    assert!(worst < 2e-3, "the round trip lost the frame: worst error {worst}");
}

/// The a trous transform of the one wavelet tool with every coefficient at one is the identity,
/// a flat field survives every mode, and the enhancement never drops a value below what it was
/// asked to keep.
#[test]
fn the_wavelet_modes_keep_a_flat_field_and_the_unit_transform() {
    for line in [
        "wavelets -mode=layers -layers=2 -strength=1",
        "wavelets -mode=atrous -layers=2 -type=1",
        "wavelets -mode=enhance -layers=2 -strength=1",
        "wavelets -mode=decompose -layers=2",
    ] {
        let mut e = frame(32, 32, 1, vec![0.3; 32 * 32]);
        run(&mut e, line);
        assert_finite(&e, line);
        let p = plane(&e, 0);
        let worst = p.iter().map(|v| (v - 0.3).abs()).fold(0.0_f32, f32::max);
        assert!(worst < 2e-3, "`{line}` moved a flat field by {worst}");
    }
    // The detail layer of a flat field is nothing: the mode hands back the high pass it is asked
    // for, which on a constant frame is zero.
    let mut e = frame(32, 32, 1, vec![0.3; 32 * 32]);
    run(&mut e, "wavelets -mode=detail -layer=1");
    let worst = plane(&e, 0).iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
    assert!(worst < 2e-3, "the detail layer of a flat field is not zero: {worst}");
    // The unit a trous transform of a frame with detail is the frame itself.
    let data = blurred_star(32, 2.0, 0.6);
    let mut e = frame(32, 32, 1, data.clone());
    run(&mut e, "wavelets -mode=atrous -layers=2 -type=1 -k=1");
    let p = plane(&e, 0);
    let worst = p.iter().zip(data.iter()).map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
    assert!(worst < 5e-3, "a unit a trous transform changed the frame by {worst}");
}

// ------------------------------------------------------------------ background

/// A frame made of a flat level and a strong linear gradient: the background extraction must take
/// the gradient away. The constant model takes away the level only, so its spread must survive.
#[test]
fn the_background_methods_remove_the_gradient_they_are_asked_for() {
    // A frame with room for the sample boxes of the grid models: a box is 25 pixels wide, so a
    // 64 pixel frame only holds a handful of samples and the interpolation between them, not the
    // models, is what would be measured.
    const SIZE: usize = 256;
    let graded: Vec<f32> = (0..SIZE * SIZE)
        .map(|i| {
            let (x, y) = ((i % SIZE) as f32, (i / SIZE) as f32);
            0.2 + 0.3 * x / SIZE as f32 + 0.2 * y / SIZE as f32
        })
        .collect();
    let before = std_dev(&graded);
    for method in ["auto", "poly", "rbf", "median", "adaptive"] {
        let mut e = frame(SIZE, SIZE, 1, graded.clone());
        run(&mut e, &format!("background -method={method}"));
        assert_finite(&e, method);
        let after = std_dev(&plane(&e, 0));
        assert!(after < before / 5.0, "`{method}` left the gradient: {before:.3} -> {after:.3}");
    }
    // The constant model removes one level: the mean falls to zero, the spread stays.
    let mut e = frame(SIZE, SIZE, 1, graded.clone());
    run(&mut e, "background -method=const");
    let p = plane(&e, 0);
    assert!(mean(&p).abs() < 1e-2, "the constant model left a level: {}", mean(&p));
    assert!(std_dev(&p) > before / 2.0, "the constant model flattened a gradient it cannot model");
}

/// A flat frame has no background to take away: every model must hand it back nearly untouched,
/// without carving the noise of the estimator into it.
#[test]
fn the_background_of_a_flat_frame_is_zero() {
    // The models that anchor the result at the sky level hand the frame back where it was: there
    // is nothing to take away from a flat field.
    for method in ["auto", "poly", "rbf", "adaptive"] {
        let mut e = frame(64, 64, 1, vec![0.4; 64 * 64]);
        run(&mut e, &format!("background -method={method}"));
        assert_finite(&e, method);
        let p = plane(&e, 0);
        let worst = p.iter().map(|v| (v - 0.4).abs()).fold(0.0_f32, f32::max);
        assert!(worst < 5e-3, "`{method}` moved a flat frame by {worst}");
    }
    // The two black point models put the level of the sky at zero.
    for method in ["median", "const"] {
        let mut e = frame(64, 64, 1, vec![0.4; 64 * 64]);
        run(&mut e, &format!("background -method={method}"));
        assert_finite(&e, method);
        let p = plane(&e, 0);
        let worst = p.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
        assert!(worst < 5e-3, "`{method}` invented a background on a flat frame: {worst}");
    }
}

// ------------------------------------------------------------------ cosmetic

/// The cosmetic tool repairs the hot pixel it finds and leaves the rest of the frame alone: that
/// is the check that the automatic detection measures the pixel against its neighbours and not
/// against a constant.
#[test]
fn the_cosmetic_tool_repairs_a_hot_pixel_and_leaves_the_field() {
    let mut data = vec![0.2_f32; 32 * 32];
    data[16 * 32 + 16] = 1.0;
    let mut e = frame(32, 32, 1, data);
    run(&mut e, "cosme -hot=5 -cold=5");
    let p = plane(&e, 0);
    let centre = p[16 * 32 + 16];
    assert!(centre < 0.3, "the hot pixel is still hot: {centre}");
    assert!((centre - 0.2).abs() < 1e-2, "the hot pixel takes the value of its neighbours: {centre}");
    let moved = p.iter().enumerate().filter(|(i, v)| *i != 16 * 32 + 16 && (**v - 0.2).abs() > 1e-6).count();
    assert_eq!(moved, 0, "{moved} clean pixels were touched");
    // A frame without defects comes out as it went in.
    let clean = vec![0.3_f32; 64 * 64];
    let mut e = frame(64, 64, 1, clean.clone());
    run(&mut e, "cosme -hot=5 -cold=5");
    assert_eq!(plane(&e, 0), clean, "a clean frame was modified");
}
