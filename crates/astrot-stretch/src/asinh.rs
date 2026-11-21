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
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};

use rayon::prelude::*;

use crate::{ClipMode, rgbblend};

/// Parameters of the `asinh` command.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AsinhParams {
    /// Stretch factor β (the engine requires ≥ 1).
    pub beta: f32,
    /// Black point offset subtracted before stretching.
    pub offset: f32,
    /// Rec.709 luminance weights instead of even weights.
    pub human_luminance: bool,
    pub clip_mode: ClipMode,
}

impl Default for AsinhParams {
    fn default() -> Self {
        Self { beta: 1.0, offset: 0.0, human_luminance: false, clip_mode: ClipMode::RgbBlend }
    }
}

/// The `asinhf` of the C runtime the engine is built with on this platform.
#[inline]
fn asinhf(x: f32) -> f32 {
    astrot_stats::platform::asinhf(x)
}

/// the engine `max(0, y)` macro: `0 > y ? 0 : y` (a NaN passes through).
#[inline]
fn max0(y: f32) -> f32 {
    if 0.0 > y { 0.0 } else { y }
}

/// the engine `min(1.0f, max(0.0f, y))`.
#[inline]
fn clamp01(y: f32) -> f32 {
    let y = max0(y);
    if 1.0 < y { 1.0 } else { y }
}

#[inline]
fn factor(x: f32, beta: f32, asinh_beta: f32) -> f32 {
    if x == 0.0 {
        0.0
    } else if beta == 0.0 {
        1.0
    } else {
        asinhf(beta * x) / (x * asinh_beta)
    }
}

/// Apply the stretch in place (the engine `asinhlut_float`).
pub fn apply(img: &mut Image, p: &AsinhParams) -> Result<()> {
    apply_with_beta(img, p, asinhf(p.beta))
}

/// the engine `asinhlut_ushort` on samples already converted to `w * (1.0f / 65535)`: the same
/// formulas, except that `asinh(beta)` is evaluated in double precision.
pub fn apply_u16(img: &mut Image, p: &AsinhParams) -> Result<()> {
    apply_with_beta(img, p, libm::asinh(f64::from(p.beta)) as f32)
}

fn apply_with_beta(img: &mut Image, p: &AsinhParams, asinh_beta: f32) -> Result<()> {
    if !p.beta.is_finite() || p.beta < 1.0 {
        return Err(Error::param("stretch", "must be >= 1"));
    }
    if !p.offset.is_finite() || p.offset >= 1.0 {
        return Err(Error::param("offset", "must be < 1"));
    }
    let den = 1.0f32 - p.offset;
    let (fr, fg, fb) = if p.human_luminance { (0.2126f32, 0.7152f32, 0.0722f32) } else { (0.3333, 0.3333, 0.3333) };
    let off = p.offset;
    let beta = p.beta;
    // Every pixel is independent: the frame is cut into blocks run on every core, as the engine
    // runs its loop under OpenMP.
    const BLOCK: usize = 1 << 14;
    if img.channels() != 3 {
        for plane in img.planes_mut() {
            crate::parx::chunks_mut(&mut plane[..], BLOCK, |block| {
                crate::parx::each_mut(&mut (block)[..], |v| {
                    let xp = max0((*v - off) / den);
                    *v = clamp01(xp * factor(xp, beta, asinh_beta));
                });
            });
        }
        return Ok(());
    }
    let Some([r, g, b]) = img.rgb_planes_mut() else { return Ok(()) };
    let prime_k = |pix: [f32; 3]| {
        let pr = [max0((pix[0] - off) / den), max0((pix[1] - off) / den), max0((pix[2] - off) / den)];
        let x = fr * pr[0] + fg * pr[1] + fb * pr[2];
        (pr, factor(x, beta, asinh_beta))
    };
    let each = |f: &(dyn Fn([f32; 3]) -> [f32; 3] + Sync), r: &mut [f32], g: &mut [f32], b: &mut [f32]| {
        r.par_chunks_mut(BLOCK).zip(g.par_chunks_mut(BLOCK)).zip(b.par_chunks_mut(BLOCK)).for_each(|((r, g), b)| {
            crate::parx::simd(|| {
                for i in 0..r.len() {
                    let out = f([r[i], g[i], b[i]]);
                    r[i] = out[0];
                    g[i] = out[1];
                    b[i] = out[2];
                }
            })
        });
    };
    match p.clip_mode {
        ClipMode::Clip => each(
            &|pix| {
                let (pr, k) = prime_k(pix);
                [clamp01(pr[0] * k), clamp01(pr[1] * k), clamp01(pr[2] * k)]
            },
            r,
            g,
            b,
        ),
        ClipMode::Rescale => each(
            // the engine behaviour (ASINH-003): the input is pre-clamped and never rescaled.
            &|pix| {
                let (pr, k) = prime_k(pix);
                let sf = [(pr[0] * k).max(0.0), (pr[1] * k).max(0.0), (pr[2] * k).max(0.0)];
                let mx = sf[0].max(sf[1]).max(sf[2]);
                let s = if mx > 1.0 { 1.0 / mx } else { 1.0 };
                [sf[0] * s, sf[1] * s, sf[2] * s]
            },
            r,
            g,
            b,
        ),
        ClipMode::RgbBlend => each(
            &|pix| {
                let (pr, k) = prime_k(pix);
                let sf = [clamp01(pr[0] * k), clamp01(pr[1] * k), clamp01(pr[2] * k)];
                let tf = [
                    pr[0] * factor(pr[0], beta, asinh_beta),
                    pr[1] * factor(pr[1], beta, asinh_beta),
                    pr[2] * factor(pr[2], beta, asinh_beta),
                ];
                rgbblend(sf, tf, pix, [true; 3], 1.0)
            },
            r,
            g,
            b,
        ),
        ClipMode::RescaleGlobal => {
            let gmax = r
                .par_chunks(BLOCK)
                .zip(g.par_chunks(BLOCK))
                .zip(b.par_chunks(BLOCK))
                .map(|((r, g), b)| {
                    crate::parx::simd(|| {
                        let mut m = -f32::MAX;
                        for i in 0..r.len() {
                            let (pr, k) = prime_k([r[i], g[i], b[i]]);
                            for pc in pr {
                                m = m.max(clamp01(pc * k));
                            }
                        }
                        m
                    })
                })
                .reduce(|| -f32::MAX, f32::max);
            each(
                &|pix| {
                    let (pr, k) = prime_k(pix);
                    [(clamp01(pr[0] * k) / gmax).max(0.0), (clamp01(pr[1] * k) / gmax).max(0.0), (clamp01(pr[2] * k) / gmax).max(0.0)]
                },
                r,
                g,
                b,
            );
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn mono_formula() {
        let mut img = Image::from_planar(3, 1, 1, vec![0.0, 0.1, 1.0]).unwrap();
        apply(&mut img, &AsinhParams { beta: 10.0, ..Default::default() }).unwrap();
        let want = asinhf(10.0f32 * 0.1) / asinhf(10.0f32);
        assert!((img.data()[1] - want).abs() < 1e-6);
        assert_eq!(img.data()[0], 0.0);
        assert!((img.data()[2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn rgb_modes_stay_in_range() {
        for mode in [ClipMode::Clip, ClipMode::Rescale, ClipMode::RgbBlend, ClipMode::RescaleGlobal] {
            let mut img = Image::from_planar(2, 1, 3, vec![0.9, 0.01, 0.5, 0.02, 0.1, 0.03]).unwrap();
            apply(&mut img, &AsinhParams { beta: 50.0, offset: 0.0, human_luminance: true, clip_mode: mode }).unwrap();
            assert!(img.data().iter().all(|v| (0.0..=1.0 + 1e-6).contains(v)), "{mode:?} {:?}", img.data());
        }
    }

    #[test]
    fn rejects_bad_params() {
        let mut img = Image::new(1, 1, 1).unwrap();
        assert!(apply(&mut img, &AsinhParams { beta: 0.5, ..Default::default() }).is_err());
        assert!(apply(&mut img, &AsinhParams { beta: 2.0, offset: 1.0, ..Default::default() }).is_err());
    }
}
