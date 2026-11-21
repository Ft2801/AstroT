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

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};

use crate::ChannelMask;

/// Shadows / midtones / highlights of a histogram transformation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MtfParams {
    pub shadows: f32,
    pub midtones: f32,
    pub highlights: f32,
}

impl Default for MtfParams {
    fn default() -> Self {
        Self { shadows: 0.0, midtones: 0.5, highlights: 1.0 }
    }
}

impl MtfParams {
    pub fn new(shadows: f32, midtones: f32, highlights: f32) -> Result<Self> {
        let p = Self { shadows, midtones, highlights };
        p.validate()?;
        Ok(p)
    }
    /// the engine's command checks: `0 ≤ lo < hi ≤ 1`, `0 < m < 1`.
    pub fn validate(&self) -> Result<()> {
        if !(0.0..1.0).contains(&self.shadows) || !(self.highlights > self.shadows && self.highlights <= 1.0) {
            return Err(Error::param("mtf", "shadows/highlights must satisfy 0 <= lo < hi <= 1"));
        }
        if !(self.midtones > 0.0 && self.midtones < 1.0) {
            return Err(Error::param("mtf", "midtones must be in (0, 1)"));
        }
        Ok(())
    }
}

/// the engine `MTF(x, m, lo, hi)` (filters/mtf.c), f32 arithmetic.
#[inline]
pub fn mtf(x: f32, m: f32, lo: f32, hi: f32) -> f32 {
    if x <= lo {
        return 0.0;
    }
    if x >= hi {
        return 1.0;
    }
    let xp = (x - lo) / (hi - lo);
    ((m - 1.0) * xp) / (((2.0 * m - 1.0) * xp) - m)
}

/// the engine `MTF_pseudoinverse` (the `invmtf` command): the exact inverse of [`mtf`] where the
/// forward transform does not clip, evaluated in the engine's order, without clamping.
#[inline]
pub fn mtf_inverse(y: f32, m: f32, lo: f32, hi: f32) -> f32 {
    let (s, h) = (lo, hi);
    (((s + h) * m - s) * y - s * m + s) / ((2.0 * m - 1.0) * y - m + 1.0)
}

/// Apply the same parameters to the selected channels.
pub fn apply(img: &mut Image, p: &MtfParams, mask: ChannelMask) -> Result<()> {
    p.validate()?;
    for (c, plane) in img.planes_mut().enumerate() {
        if mask.get(c) {
            {
                use rayon::prelude::*;
                plane.par_iter_mut().for_each(|v| {
                    crate::parx::simd(|| {
                        *v = mtf(*v, p.midtones, p.shadows, p.highlights);
                    })
                });
            }
        }
    }
    Ok(())
}

/// Apply per-channel parameters (unlinked STF). `params.len()` must equal the channel count
/// or be 1 (broadcast).
pub fn apply_per_channel(img: &mut Image, params: &[MtfParams]) -> Result<()> {
    let n = img.channels();
    if params.len() != n && params.len() != 1 {
        return Err(Error::param("mtf", format!("{} parameter sets for {n} channels", params.len())));
    }
    for (c, plane) in img.planes_mut().enumerate() {
        let p = params.get(c).or_else(|| params.first()).copied().unwrap_or_default();
        {
            use rayon::prelude::*;
            plane.par_iter_mut().for_each(|v| {
                crate::parx::simd(|| {
                    *v = mtf(*v, p.midtones, p.shadows, p.highlights);
                })
            });
        }
    }
    Ok(())
}

/// Apply the inverse transformation (the engine `invmtf`).
pub fn apply_inverse(img: &mut Image, p: &MtfParams, mask: ChannelMask) -> Result<()> {
    p.validate()?;
    for (c, plane) in img.planes_mut().enumerate() {
        if mask.get(c) {
            {
                use rayon::prelude::*;
                plane.par_iter_mut().for_each(|v| {
                    crate::parx::simd(|| {
                        *v = mtf_inverse(*v, p.midtones, p.shadows, p.highlights);
                    })
                });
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
    fn mtf_fixed_points() {
        assert_eq!(mtf(0.0, 0.25, 0.0, 1.0), 0.0);
        assert_eq!(mtf(1.0, 0.25, 0.0, 1.0), 1.0);
        assert!((mtf(0.25, 0.25, 0.0, 1.0) - 0.5).abs() < 1e-7);
        assert!((mtf(0.5, 0.5, 0.0, 1.0) - 0.5).abs() < 1e-7);
        assert_eq!(mtf(0.05, 0.3, 0.1, 0.9), 0.0);
    }

    #[test]
    fn inverse_roundtrips() {
        for &m in &[0.05f32, 0.25, 0.5, 0.8] {
            for i in 1..100 {
                let x = i as f32 / 100.0;
                let y = mtf(x, m, 0.0, 1.0);
                assert!((mtf_inverse(y, m, 0.0, 1.0) - x).abs() < 2e-5, "m={m} x={x}");
            }
        }
    }

    #[test]
    fn validation() {
        assert!(MtfParams::new(0.0, 0.5, 1.0).is_ok());
        assert!(MtfParams::new(0.5, 0.5, 0.4).is_err());
        assert!(MtfParams::new(0.0, 1.0, 1.0).is_err());
    }
}
