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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The policy above is about production code: a test that cannot fail loudly is not a test,
// so the unit tests of this crate may unwrap, expect, panic and mark unreachable arms.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

pub mod atpmatch;
pub mod distorsion;
pub mod global;
pub mod gsl;
pub mod mpp;
use astrot_par as parx;
pub mod photometry;
pub mod psf;
pub mod psfweight;
pub mod rtgauss;
pub mod sep;
pub mod shiftmethods;
pub mod starfinder;

pub use photometry::{PhotConfig, Photometry};
pub use psf::{Profile, PsfError, PsfStar, star_radius};
pub use starfinder::{FindResult, FinderParams, Layer, find_stars, star_list_text};
