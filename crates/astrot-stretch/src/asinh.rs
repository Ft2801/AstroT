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

/// glibc 2.36 `asinhf`, the libm bundled with the engine AppImage (bit exact port).
#[inline]
fn asinhf(x: f32) -> f32 {
    astrot_stats::glibc::asinhf(x)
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
    if img.channels() != 3 {
        for plane in img.planes_mut() {
            for v in plane.iter_mut() {
                let xp = max0((*v - off) / den);
                *v = clamp01(xp * factor(xp, beta, asinh_beta));
            }
        }
        return Ok(());
    }
    let Some([r, g, b]) = img.rgb_planes_mut() else { return Ok(()) };
    let prime_k = |i: usize, r: &[f32], g: &[f32], b: &[f32]| {
        let pr = [max0((r[i] - off) / den), max0((g[i] - off) / den), max0((b[i] - off) / den)];
        let x = fr * pr[0] + fg * pr[1] + fb * pr[2];
        (pr, factor(x, beta, asinh_beta))
    };
    let n = r.len();
    match p.clip_mode {
        ClipMode::Clip => {
            for i in 0..n {
                let (pr, k) = prime_k(i, r, g, b);
                r[i] = clamp01(pr[0] * k);
                g[i] = clamp01(pr[1] * k);
                b[i] = clamp01(pr[2] * k);
            }
        }
        ClipMode::Rescale => {
            // the engine behaviour (ASINH-003): the input is pre-clamped and never rescaled.
            for i in 0..n {
                let (pr, k) = prime_k(i, r, g, b);
                let sf = [(pr[0] * k).max(0.0), (pr[1] * k).max(0.0), (pr[2] * k).max(0.0)];
                let mx = sf[0].max(sf[1]).max(sf[2]);
                let s = if mx > 1.0 { 1.0 / mx } else { 1.0 };
                r[i] = sf[0] * s;
                g[i] = sf[1] * s;
                b[i] = sf[2] * s;
            }
        }
        ClipMode::RgbBlend => {
            for i in 0..n {
                let (pr, k) = prime_k(i, r, g, b);
                let sf = [clamp01(pr[0] * k), clamp01(pr[1] * k), clamp01(pr[2] * k)];
                let tf = [
                    pr[0] * factor(pr[0], beta, asinh_beta),
                    pr[1] * factor(pr[1], beta, asinh_beta),
                    pr[2] * factor(pr[2], beta, asinh_beta),
                ];
                let out = rgbblend(sf, tf, [r[i], g[i], b[i]], [true; 3], 1.0);
                r[i] = out[0];
                g[i] = out[1];
                b[i] = out[2];
            }
        }
        ClipMode::RescaleGlobal => {
            let mut gmax = -f32::MAX;
            for i in 0..n {
                let (pr, k) = prime_k(i, r, g, b);
                for pc in pr {
                    let sf = clamp01(pc * k);
                    if sf > gmax {
                        gmax = sf;
                    }
                }
            }
            for i in 0..n {
                let (pr, k) = prime_k(i, r, g, b);
                r[i] = (clamp01(pr[0] * k) / gmax).max(0.0);
                g[i] = (clamp01(pr[1] * k) / gmax).max(0.0);
                b[i] = (clamp01(pr[2] * k) / gmax).max(0.0);
            }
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
