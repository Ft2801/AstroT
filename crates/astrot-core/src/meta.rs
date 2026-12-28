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

use serde::{Deserialize, Serialize};

/// Value of a FITS header card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CardValue {
    /// Card without value indicator (e.g. a blank keyword or COMMENT text).
    None,
    Logical(bool),
    Int(i64),
    Real(f64),
    Str(String),
}

impl CardValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(v) => Some(*v as f64),
            Self::Real(v) => Some(*v),
            Self::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            Self::Real(v) if v.fract() == 0.0 && v.abs() < 9.0e15 => Some(*v as i64),
            Self::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Logical(b) => Some(*b),
            _ => None,
        }
    }
}

/// One header card. COMMENT / HISTORY cards keep their text in `comment`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub key: String,
    pub value: CardValue,
    pub comment: String,
}

impl Card {
    pub fn new(key: impl Into<String>, value: CardValue, comment: impl Into<String>) -> Self {
        Self { key: key.into().to_ascii_uppercase(), value, comment: comment.into() }
    }
}

/// Sample format of the file an image was read from (or will be written to).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SampleFormat {
    U8,
    I16,
    U16,
    I32,
    U32,
    #[default]
    F32,
    F64,
    /// IEEE 754 binary16 (`Float16` in XISF; no FITS/TIFF counterpart in the reference).
    /// AstroT extension: 16-bit float read/write.
    F16,
}

impl SampleFormat {
    pub fn bits(self) -> u32 {
        match self {
            Self::U8 => 8,
            Self::I16 | Self::U16 | Self::F16 => 16,
            Self::I32 | Self::U32 | Self::F32 => 32,
            Self::F64 => 64,
        }
    }
    pub fn is_float(self) -> bool {
        matches!(self, Self::F16 | Self::F32 | Self::F64)
    }
    /// Parse the user-facing names used by the reference (`8`, `16`, `32`, `32f`, `float`, `u16` …).
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "8" | "u8" | "byte" => Self::U8,
            "16" | "u16" | "ushort" => Self::U16,
            "i16" | "short" => Self::I16,
            "32" | "u32" | "32i" => Self::U32,
            "i32" | "long" => Self::I32,
            "32f" | "f32" | "float" | "-32" => Self::F32,
            "64f" | "f64" | "double" | "-64" => Self::F64,
            "16f" | "f16" | "half" | "float16" => Self::F16,
            _ => return None,
        })
    }
}

/// Row order of the data as stored in the source file (FITS `ROWORDER` keyword).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RowOrder {
    /// No information: the convention of the reference, first stored row shown at the top.
    #[default]
    Unspecified,
    TopDown,
    BottomUp,
}

/// Image metadata carried through every processing step.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Metadata {
    /// Non-structural FITS cards in file order (SIMPLE/BITPIX/NAXISn/BZERO/BSCALE/END
    /// are regenerated by writers and never stored here).
    pub cards: Vec<Card>,
    /// XISF `<Property>` elements as `(id, type, value)` strings.
    pub xisf_properties: Vec<(String, String, String)>,
    /// Embedded ICC profile, if any.
    pub icc_profile: Option<Vec<u8>>,
    /// Sample format of the source file.
    pub source_format: Option<SampleFormat>,
    /// Row order declared by the source file.
    pub row_order: RowOrder,
    /// Row 0 in memory is the top of the image as the engine displays it. True for top-down
    /// raster formats (TIFF, PNG), which the engine flips on load; false for FITS, whose row 0
    /// the engine always shows at the bottom whatever `ROWORDER` says (reference `rowprobe`).
    #[serde(default)]
    pub display_top_down: bool,
    /// The engine holds this image as 32-bit float even though the source was integer: `load` keeps
    /// 8 and 16-bit data as integers whatever `set16bits`/`set32bits` say, and only a few operations
    /// (`fmul`, `fdiv`) turn it into float (reference `typeprobe`).
    #[serde(default)]
    pub plan_float: bool,
    /// The engine made this image from nothing (`new_fit_image`): its known keywords are zero
    /// rather than at their defaults, so the numeric ones are written with the value 0.
    #[serde(default)]
    pub zeroed_keywords: bool,
    /// Processing history, one entry per applied command (written as HISTORY cards).
    pub history: Vec<String>,
}

impl Metadata {
    /// First card with this key (case-insensitive).
    pub fn card(&self, key: &str) -> Option<&Card> {
        self.cards.iter().find(|c| c.key.eq_ignore_ascii_case(key))
    }
    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.card(key).and_then(|c| c.value.as_f64())
    }
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.card(key).and_then(|c| c.value.as_i64())
    }
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.card(key).and_then(|c| c.value.as_str())
    }

    /// Insert or replace a valued card (COMMENT/HISTORY are always appended).
    pub fn set(&mut self, key: &str, value: CardValue, comment: &str) {
        let upper = key.to_ascii_uppercase();
        if upper != "COMMENT"
            && upper != "HISTORY"
            && let Some(c) = self.cards.iter_mut().find(|c| c.key == upper)
        {
            c.value = value;
            if !comment.is_empty() {
                c.comment = comment.to_string();
            }
            return;
        }
        self.cards.push(Card::new(upper, value, comment));
    }

    /// Remove every card with this key. Returns how many were removed.
    pub fn remove(&mut self, key: &str) -> usize {
        let before = self.cards.len();
        self.cards.retain(|c| !c.key.eq_ignore_ascii_case(key));
        before - self.cards.len()
    }

    /// Record a processing step.
    pub fn push_history(&mut self, entry: impl Into<String>) {
        self.history.push(entry.into());
    }

    /// Bayer pattern (`BAYERPAT`), if declared.
    pub fn bayer_pattern(&self) -> Option<&str> {
        self.get_str("BAYERPAT").map(str::trim)
    }

    /// The mosaic of a frame of `h` rows named from the row at the top of the view. `ROWORDER =
    /// BOTTOM-UP` already names it so; otherwise `BAYERPAT` starts from the first row in memory, the
    /// one at the bottom, and its rows are taken from the other end.
    pub fn mosaic_from_the_top(&mut self, h: usize) {
        if self.get_str("ROWORDER").is_some_and(|o| o.trim().eq_ignore_ascii_case("BOTTOM-UP")) {
            return;
        }
        let Some(pattern) = self.bayer_pattern().map(str::to_string) else { return };
        let side = match pattern.len() {
            4 => 2,
            36 => 6,
            _ => return,
        };
        let rows: Vec<&str> = (0..side).filter_map(|r| pattern.get(r * side..(r + 1) * side)).collect();
        if rows.len() == side {
            let turned: String = (0..side).map(|r| rows[(h + side * 2 - 1 - r) % side]).collect();
            self.set("BAYERPAT", CardValue::Str(turned), "");
        }
    }

    /// Exposure time in seconds (`EXPTIME` or `EXPOSURE`).
    pub fn exposure(&self) -> Option<f64> {
        self.get_f64("EXPTIME").or_else(|| self.get_f64("EXPOSURE"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_mosaic_is_named_from_the_top_row() {
        let named = |pattern: &str, order: Option<&str>, h: usize| {
            let mut m = Metadata::default();
            m.set("BAYERPAT", CardValue::Str(pattern.into()), "");
            if let Some(o) = order {
                m.set("ROWORDER", CardValue::Str(o.into()), "");
            }
            m.mosaic_from_the_top(h);
            m.bayer_pattern().unwrap().to_string()
        };
        assert_eq!(named("RGGB", None, 10), "GBRG");
        assert_eq!(named("RGGB", Some("TOP-DOWN"), 11), "RGGB");
        assert_eq!(named("RGGB", Some("BOTTOM-UP"), 10), "RGGB");
    }

    #[test]
    fn set_replaces_and_history_appends() {
        let mut m = Metadata::default();
        m.set("exptime", CardValue::Real(30.0), "s");
        m.set("EXPTIME", CardValue::Real(60.0), "");
        m.set("HISTORY", CardValue::None, "a");
        m.set("HISTORY", CardValue::None, "b");
        assert_eq!(m.exposure(), Some(60.0));
        assert_eq!(m.card("EXPTIME").unwrap().comment, "s");
        assert_eq!(m.cards.iter().filter(|c| c.key == "HISTORY").count(), 2);
        assert_eq!(m.remove("history"), 2);
    }

    #[test]
    fn sample_format_names() {
        assert_eq!(SampleFormat::parse("32f"), Some(SampleFormat::F32));
        assert_eq!(SampleFormat::parse("16"), Some(SampleFormat::U16));
        assert_eq!(SampleFormat::parse("x"), None);
        assert_eq!(SampleFormat::U16.bits(), 16);
    }
}
