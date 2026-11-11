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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// `x.min(1.0).max(0.0)` is kept instead of `clamp` on purpose: it reproduces C
// `fmaxf(0, fminf(x, 1))` NaN semantics (NaN -> 1), which `f32::clamp` does not.
#![allow(clippy::manual_clamp)]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

pub mod asinh;
pub mod display;
pub mod ghs_dialog;
pub mod ght;
pub mod mtf;
use astrot_par as parx;
pub mod statistical;
pub mod stf;

use serde::{Deserialize, Serialize};

/// How out-of-range RGB values are handled by luminance-linked stretches (the engine `clip_mode_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ClipMode {
    /// Clamp each channel to `[0, 1]`.
    Clip,
    /// Rescale the pixel so its largest channel is ≤ 1.
    Rescale,
    /// Blend luminance-stretched and independently-stretched values (the engine default).
    #[default]
    RgbBlend,
    /// Rescale the whole image by its global maximum.
    RescaleGlobal,
}

impl ClipMode {
    /// Parse the engine's `-clipmode=` values (prefix match, case-insensitive, like the engine).
    pub fn parse(s: &str) -> Option<Self> {
        let l = s.to_ascii_lowercase();
        if l.starts_with("clip") {
            Some(Self::Clip)
        } else if l.starts_with("rescale") {
            Some(Self::Rescale)
        } else if l.starts_with("globalrescale") {
            Some(Self::RescaleGlobal)
        } else if l.starts_with("rgbblend") {
            Some(Self::RgbBlend)
        } else {
            None
        }
    }
}

/// Which colour channels an operation touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelMask(pub [bool; 3]);

impl Default for ChannelMask {
    fn default() -> Self {
        Self([true; 3])
    }
}

impl ChannelMask {
    /// Parse the engine channel selectors such as `R`, `GB`, `RGB`.
    pub fn parse(s: &str) -> Option<Self> {
        let mut m = [false; 3];
        for ch in s.chars() {
            match ch.to_ascii_uppercase() {
                'R' => m[0] = true,
                'G' => m[1] = true,
                'B' => m[2] = true,
                _ => return None,
            }
        }
        m.iter().any(|&b| b).then_some(Self(m))
    }
    pub fn all(&self) -> bool {
        self.0.iter().all(|&b| b)
    }
    pub fn get(&self, c: usize) -> bool {
        self.0.get(c).copied().unwrap_or(true)
    }
}

/// the engine `rgbblend` (core/arithm.h): mix luminance-stretched `sf` and independently
/// stretched `tf` so that no channel exceeds 1 while preserving hue where possible.
#[inline]
pub(crate) fn rgbblend(sf: [f32; 3], tf: [f32; 3], old: [f32; 3], mask: [bool; 3], m_cb: f32) -> [f32; 3] {
    let sfmax = sf[0].max(sf[1]).max(sf[2]);
    let tfmax = tf[0].max(tf[1]).max(tf[2]);
    let d = sfmax - tfmax;
    let k = if tfmax + m_cb * d > 1.0 && d != 0.0 { m_cb.min((1.0 - tfmax) / d) } else { m_cb };
    let omk = 1.0 - k;
    let mut out = old;
    for c in 0..3 {
        if mask[c] {
            out[c] = omk * tf[c] + k * sf[c];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipmode_parse_like_plan() {
        assert_eq!(ClipMode::parse("clip"), Some(ClipMode::Clip));
        assert_eq!(ClipMode::parse("RESCALE"), Some(ClipMode::Rescale));
        assert_eq!(ClipMode::parse("globalrescale"), Some(ClipMode::RescaleGlobal));
        assert_eq!(ClipMode::parse("rgbblend"), Some(ClipMode::RgbBlend));
        assert_eq!(ClipMode::parse("x"), None);
    }

    #[test]
    fn channel_mask_parse() {
        assert_eq!(ChannelMask::parse("RB"), Some(ChannelMask([true, false, true])));
        assert_eq!(ChannelMask::parse(""), None);
        assert_eq!(ChannelMask::parse("RX"), None);
    }

    #[test]
    fn rgbblend_keeps_max_at_one() {
        let out = rgbblend([1.4, 0.7, 0.2], [0.95, 0.8, 0.5], [0.0; 3], [true; 3], 1.0);
        let mx = out[0].max(out[1]).max(out[2]);
        assert!((mx - 1.0).abs() < 1e-6, "{out:?}");
        let same = rgbblend([0.5, 0.4, 0.3], [0.6, 0.5, 0.4], [0.0; 3], [true; 3], 1.0);
        assert_eq!(same, [0.5, 0.4, 0.3]);
    }
}
