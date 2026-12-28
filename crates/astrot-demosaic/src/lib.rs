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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

#![allow(
    clippy::needless_range_loop,
    clippy::too_many_arguments,
    clippy::many_single_char_names,
    clippy::excessive_precision,
    clippy::explicit_counter_loop
)]

pub mod ahd;
pub mod amaze;
pub mod bayerfast;
pub mod border;
pub mod dcb;
pub mod edge_aware;
pub mod hphd;
pub mod igv;
pub mod lmmse;
pub mod markesteijn;
use astrot_par as parx;
pub mod rcd;
pub mod sleef;
pub mod vng4;

/// librtprocess colour filter array: `cfarray[row & 1][col & 1]`.
pub type CfArray = [[u32; 2]; 2];

/// librtprocess X-Trans colour filter array: `cfa[row % 6][col % 6]` (0 red, 1 green, 2 blue).
pub type XtransCfa = [[u32; 6]; 6];

/// Demosaicing failures (librtprocess `rpError`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// `RP_WRONG_CFA`: the colour filter array is not a valid Bayer or X-Trans arrangement.
    WrongCfa,
    /// The raw buffer does not hold `width * height` samples.
    Size,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongCfa => write!(f, "wrong colour filter array"),
            Self::Size => write!(f, "raw buffer size does not match the image dimensions"),
        }
    }
}

impl std::error::Error for Error {}

/// The three demosaiced planes, row-major, `width * height` samples each.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rgb {
    pub width: usize,
    pub height: usize,
    pub red: Vec<f32>,
    pub green: Vec<f32>,
    pub blue: Vec<f32>,
}

impl Rgb {
    /// Zero-filled planes (librtprocess callers allocate the output with `malloc`; every sample
    /// is written by the demosaicers).
    pub fn new(width: usize, height: usize) -> Self {
        let n = width * height;
        Self { width, height, red: vec![0.0; n], green: vec![0.0; n], blue: vec![0.0; n] }
    }
}

/// The Bayer methods the engine offers (`debayer.interpolation` 0 to 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Bilinear,
    Vng,
    Ahd,
    Amaze,
    Dcb,
    Hphd,
    Igv,
    Lmmse,
    Rcd,
}

impl Method {
    /// the engine `interpolation_method` index (`BAYER_BILINEAR` = 0 ... `BAYER_RCD` = 8).
    pub fn from_plan_index(i: i64) -> Option<Self> {
        Some(match i {
            0 => Self::Bilinear,
            1 => Self::Vng,
            2 => Self::Ahd,
            3 => Self::Amaze,
            4 => Self::Dcb,
            5 => Self::Hphd,
            6 => Self::Igv,
            7 => Self::Lmmse,
            8 => Self::Rcd,
            _ => return None,
        })
    }

    pub fn plan_index(self) -> i64 {
        match self {
            Self::Bilinear => 0,
            Self::Vng => 1,
            Self::Ahd => 2,
            Self::Amaze => 3,
            Self::Dcb => 4,
            Self::Hphd => 5,
            Self::Igv => 6,
            Self::Lmmse => 7,
            Self::Rcd => 8,
        }
    }

    /// Display name, as in the engine's preferences.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bilinear => "Bilinear",
            Self::Vng => "VNG",
            Self::Ahd => "AHD",
            Self::Amaze => "AMaZE",
            Self::Dcb => "DCB",
            Self::Hphd => "HPHD",
            Self::Igv => "IGV",
            Self::Lmmse => "LMMSE",
            Self::Rcd => "RCD",
        }
    }

    /// Parse a method name (case-insensitive): the names above plus `rcd`, `vng4`.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "bilinear" | "fast" => Self::Bilinear,
            "vng" | "vng4" => Self::Vng,
            "ahd" => Self::Ahd,
            "amaze" => Self::Amaze,
            "dcb" => Self::Dcb,
            "hphd" => Self::Hphd,
            "igv" => Self::Igv,
            "lmmse" => Self::Lmmse,
            "rcd" => Self::Rcd,
            _ => return None,
        })
    }

    /// Whether the engine passes the four colour array (`pattern_to_cfarray2`, VNG4 only).
    pub fn four_colours(self) -> bool {
        matches!(self, Self::Vng)
    }
}

/// librtprocess `fc`: the filter at `(row, col)` (negative coordinates keep their parity, as
/// the C++ conversion to unsigned does).
#[inline]
pub fn fc(cfa: &CfArray, row: isize, col: isize) -> u32 {
    cfa[(row & 1) as usize][(col & 1) as usize]
}

/// librtprocess `validateBayerCfa`.
pub fn validate_bayer_cfa(colors: u32, cfa: &CfArray) -> bool {
    let mut count = [0u32; 4];
    for row in cfa {
        for &c in row {
            if c < colors {
                count[c as usize] += 1;
            }
        }
    }
    let diag = (cfa[0][0] & 1) == (cfa[1][1] & 1);
    match colors {
        3 => count[0] == 1 && count[2] == 1 && count[1] == 2 && diag,
        4 => count[0] == 1 && count[2] == 1 && count[1] == 1 && count[3] == 1 && diag,
        _ => false,
    }
}

/// `std::max(a, b)` of C++: `(a < b) ? b : a` (keeps `a` when `b` is NaN).
#[inline]
pub(crate) fn cmax(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}

/// `std::min(a, b)` of C++: `(b < a) ? b : a`.
#[inline]
pub(crate) fn cmin(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

/// librtprocess `LIM01`: `max(0, min(a, 1))`.
#[inline]
pub(crate) fn lim01(a: f32) -> f32 {
    cmax(0.0, cmin(a, 1.0))
}

/// librtprocess `LIM(val, low, high)`: `max(low, min(val, high))`.
#[inline]
pub(crate) fn lim(val: f32, low: f32, high: f32) -> f32 {
    cmax(low, cmin(val, high))
}

/// librtprocess `intp(a, b, c)`: `a * (b - c) + c`.
#[inline]
pub(crate) fn intp(a: f32, b: f32, c: f32) -> f32 {
    a * (b - c) + c
}

#[inline]
pub(crate) fn sqr(x: f32) -> f32 {
    x * x
}

/// the engine `pattern_to_cfarray`: the three colour array of a Bayer pattern given by its four
/// cells in memory order (`"RGGB"`, `"BGGR"`, `"GBRG"`, `"GRBG"`).
pub fn cfarray3(pattern: &str) -> Option<CfArray> {
    Some(match pattern {
        "RGGB" => [[0, 1], [1, 2]],
        "BGGR" => [[2, 1], [1, 0]],
        "GBRG" => [[1, 2], [0, 1]],
        "GRBG" => [[1, 0], [2, 1]],
        _ => return None,
    })
}

/// the engine `pattern_to_cfarray2`: the four colour array (second green is 3) used for VNG4.
pub fn cfarray4(pattern: &str) -> Option<CfArray> {
    Some(match pattern {
        "RGGB" => [[0, 1], [3, 2]],
        "BGGR" => [[2, 1], [3, 0]],
        "GBRG" => [[1, 2], [0, 3]],
        "GRBG" => [[1, 0], [2, 3]],
        _ => return None,
    })
}

/// Demosaic `raw` (row-major `width * height`) with the parameters the engine passes to
/// librtprocess for `method` (`demosaicing_rtp.cpp`). `pattern` is the Bayer pattern in memory
/// order. `amaze_scale` is AMaZE's input and output scale: 65535 for 16-bit data, 1 for float
/// data normalised to [0, 1].
pub fn demosaic_plan(method: Method, width: usize, height: usize, raw: &[f32], pattern: &str, amaze_scale: f32) -> Result<Rgb, Error> {
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let cfa = if method.four_colours() { cfarray4(pattern) } else { cfarray3(pattern) }.ok_or(Error::WrongCfa)?;
    match method {
        Method::Rcd => rcd::rcd_demosaic(width, height, raw, &cfa),
        Method::Bilinear => bayerfast::bayerfast_demosaic(width, height, raw, &cfa, 1.0),
        Method::Vng => vng4::vng4_demosaic(width, height, raw, &cfa),
        Method::Ahd => ahd::ahd_demosaic(width, height, raw, &cfa, &[[1.0; 4]; 3]),
        Method::Amaze => amaze::amaze_demosaic(width, height, raw, &cfa, 1.0, 4, amaze_scale, amaze_scale),
        Method::Dcb => dcb::dcb_demosaic(width, height, raw, &cfa, 1, true),
        Method::Hphd => hphd::hphd_demosaic(width, height, raw, &cfa),
        Method::Igv => igv::igv_demosaic(width, height, raw, &cfa),
        Method::Lmmse => lmmse::lmmse_demosaic(width, height, raw, &cfa, 2),
    }
}

/// [`demosaic_plan`] for a fast preview of the same method: RCD starts every row of tiles from
/// clean buffers ([`rcd::rcd_demosaic_cold`]); the other methods are the plan itself.
pub fn demosaic_plan_cold(method: Method, width: usize, height: usize, raw: &[f32], pattern: &str, amaze_scale: f32) -> Result<Rgb, Error> {
    if method != Method::Rcd {
        return demosaic_plan(method, width, height, raw, pattern, amaze_scale);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let cfa = cfarray3(pattern).ok_or(Error::WrongCfa)?;
    rcd::rcd_demosaic_cold(width, height, raw, &cfa)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cold_rcd_differs_from_the_plan_only_near_the_tiles_it_skips() {
        let (w, h) = (601usize, 523usize);
        let raw: Vec<f32> = (0..w * h).map(|i| (((i * 2_654_435_761usize) % 4000) as f32) * 8.0 + 20000.0).collect();
        let both = (demosaic_plan(Method::Rcd, w, h, &raw, "RGGB", 65535.0), demosaic_plan_cold(Method::Rcd, w, h, &raw, "RGGB", 65535.0));
        assert!(both.0.is_ok() && both.1.is_ok());
        let (Ok(a), Ok(b)) = both else { return };
        let mut differ = 0usize;
        for (x, y) in a.red.iter().zip(&b.red).chain(a.green.iter().zip(&b.green)).chain(a.blue.iter().zip(&b.blue)) {
            if x != y {
                differ += 1;
            }
        }
        // the same image but for a few samples at the edges of the narrower last tiles
        assert!(differ * 200 < 3 * w * h, "{differ}");
    }

    #[test]
    fn rcd_takes_every_width() {
        // the last tile of some of them is narrower than the border it leaves out
        for (w, h) in (529..=560).map(|w| (w, 60)).chain((529..=560).map(|h| (60, h))) {
            let raw = vec![30000.0f32; w * h];
            let out = demosaic_plan(Method::Rcd, w, h, &raw, "RGGB", 65535.0);
            assert!(out.is_ok(), "{w}x{h}");
            let Ok(out) = out else { return };
            for plane in [&out.red, &out.green, &out.blue] {
                assert!(plane.iter().all(|v| (v - 30000.0).abs() < 1.0), "{w}x{h}");
            }
        }
    }

    #[test]
    fn cfa_validation() {
        for p in ["RGGB", "BGGR", "GBRG", "GRBG"] {
            assert!(validate_bayer_cfa(3, &cfarray3(p).unwrap_or_default()));
            assert!(validate_bayer_cfa(4, &cfarray4(p).unwrap_or_default()));
        }
        assert!(!validate_bayer_cfa(3, &[[0, 0], [1, 2]]));
        assert!(!validate_bayer_cfa(3, &[[0, 1], [2, 1]]));
    }

    #[test]
    fn method_indices_round_trip() {
        for i in 0..9 {
            let m = Method::from_plan_index(i);
            assert!(m.is_some());
            assert_eq!(m.map(Method::plan_index), Some(i));
            assert_eq!(m.and_then(|m| Method::parse(m.name())), m);
        }
        assert!(Method::from_plan_index(9).is_none());
    }

    /// A uniform mosaic demosaics to uniform planes with every method.
    #[test]
    fn flat_field_stays_flat() {
        let (w, h) = (61, 47);
        let raw = vec![1000.0f32; w * h];
        for i in 0..9 {
            let Some(m) = Method::from_plan_index(i) else { continue };
            let out = demosaic_plan(m, w, h, &raw, "RGGB", 65535.0);
            assert!(out.is_ok(), "{m:?}");
            let out = out.unwrap_or_default();
            // DCB's border fill counts the zero cache cells outside the image, which biases the
            // first rows and columns (as in librtprocess): check the interior.
            for (k, plane) in [&out.red, &out.green, &out.blue].iter().enumerate() {
                for (n, &v) in plane.iter().enumerate() {
                    let (x, y) = (n % w, n / w);
                    if x < 12 || y < 12 || x + 12 >= w || y + 12 >= h {
                        continue;
                    }
                    assert!((v - 1000.0).abs() < 0.5, "{m:?} plane {k} sample {n}: {v}");
                }
            }
        }
    }
}
