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
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};

/// Add a constant to every sample (the engine `offset`; values are *not* clipped, like the engine float).
pub fn offset(img: &mut Image, value: f32) -> Result<()> {
    if !value.is_finite() {
        return Err(Error::param("value", "must be finite"));
    }
    img.map_inplace(|v| v + value);
    Ok(())
}

/// Multiply every sample by a constant (the engine `fmul`).
pub fn fmul(img: &mut Image, factor: f32) -> Result<()> {
    if !factor.is_finite() || factor <= 0.0 {
        return Err(Error::param("factor", "must be a positive finite number"));
    }
    img.map_inplace(|v| v * factor);
    Ok(())
}

/// How a negative is taken.
///
/// * `Subtractive` - `1 - x`, the photographic negative of TStar dialog and of the
///   reference `neg`: the one the house tool shows by default.
/// * `Sign` - `-x`, the algebraic negation of the reference `negate`, used in arithmetic
///   scripts where the result is added back to a range.
/// * `Maximum` - `max - x` with the maximum of the frame, the `invert_img` of the reference,
///   which stays inside `0..max` without assuming a normalised range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum NegativeMode {
    /// `1 - x`.
    #[default]
    Subtractive,
    /// `-x`.
    Sign,
    /// `max - x`.
    Maximum,
}

impl NegativeMode {
    /// The word used by the command line and the dialog.
    pub fn word(self) -> &'static str {
        match self {
            Self::Subtractive => "subtractive",
            Self::Sign => "sign",
            Self::Maximum => "maximum",
        }
    }

    /// Parses the word of the command line, accepting the aliases of the reference tools.
    pub fn parse(w: &str) -> Option<Self> {
        match w.to_ascii_lowercase().as_str() {
            "subtractive" | "invert" | "normal" | "1-x" => Some(Self::Subtractive),
            "sign" | "negate" | "-x" => Some(Self::Sign),
            "maximum" | "max" | "max-x" | "invert_img" => Some(Self::Maximum),
            _ => None,
        }
    }
}

/// Polarity of the image: the one switch of the `neg` family (`neg`, `invert`, `negative`,
/// `negate`, `invert_img` all land here). Returns the extreme used by `Maximum`, if any.
pub fn negative(img: &mut Image, mode: NegativeMode) -> Option<f32> {
    match mode {
        NegativeMode::Subtractive => {
            img.map_inplace(|v| 1.0 - v);
            None
        }
        NegativeMode::Sign => {
            img.map_inplace(|v| -v);
            None
        }
        NegativeMode::Maximum => {
            let max_val = img.data().iter().copied().fold(f32::NEG_INFINITY, f32::max);
            img.map_inplace(|v| max_val - v);
            Some(max_val)
        }
    }
}

/// Negative image `1 - x` (the engine `neg`, TStar Invert): the default mode of [`negative`].
pub fn negate(img: &mut Image) {
    let _ = negative(img, NegativeMode::Subtractive);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        let mut img = Image::from_planar(2, 1, 1, vec![0.25, 0.5]).unwrap();
        offset(&mut img, 0.1).unwrap();
        fmul(&mut img, 2.0).unwrap();
        assert!((img.data()[0] - 0.7).abs() < 1e-6);
        negate(&mut img);
        assert!((img.data()[1] - (1.0 - 1.2)).abs() < 1e-6);
        assert!(fmul(&mut img, 0.0).is_err());
        assert!(offset(&mut img, f32::NAN).is_err());
    }
}
