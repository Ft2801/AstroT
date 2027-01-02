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
// The policy above is about production code: a test that cannot fail loudly is not a test.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]

pub mod atomic;
mod error;
mod geom;
pub mod half;
mod image;
mod meta;

pub mod cfmt;
pub mod children;
pub mod datadir;
pub mod dirs;
pub mod disk;
pub mod host;
pub mod live;
pub mod logger;
pub mod names;
pub mod near;
pub mod path_parse;
pub mod paths;
pub mod qsort;
mod samples;
pub mod scratch;
pub mod textfile;
pub mod time;
pub mod wcs;
pub use astrot_par::stop;
pub use error::{Error, Result, catch_panic};
pub use geom::{Rect, empty_border};
pub use image::{Image, MAX_CHANNELS, MAX_DIMENSION};
pub use meta::{Card, CardValue, Metadata, RowOrder, SampleFormat};
pub use samples::Samples;

/// Rec.709 luminance weights (R, G, B) used across the reference and by the `-human` option of the stretches.
pub const LUMA_REC709: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// Rec.601 luminance weights.
pub const LUMA_REC601: [f32; 3] = [0.2990, 0.5870, 0.1140];
/// Rec.2020 luminance weights.
pub const LUMA_REC2020: [f32; 3] = [0.2627, 0.6780, 0.0593];
/// Normalisation constant turning a MAD into a Gaussian-equivalent sigma.
pub const MAD_NORM: f64 = 1.4826;
