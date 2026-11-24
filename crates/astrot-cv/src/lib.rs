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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The policy above is about production code: a test that cannot fail loudly is not a test,
// so the unit tests of this crate may unwrap, expect, panic and mark unreachable arms.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

pub mod clahe;
pub mod da3d;
pub mod distance;
pub mod fops;
pub mod guided;
pub mod hough;
pub mod hsv;
pub mod lab;
pub mod levmarq;
pub mod linalg;
pub mod morph;
pub mod ndimage;
pub mod nlbayes;
pub mod nlmeans;
pub mod npmath;
pub mod nprandom;
pub mod npsort;
pub mod phasecorr;
pub mod ptsetreg;
pub mod pywt;
pub mod resize;
pub mod rng;
pub mod rotate;
pub mod sasstretch;
pub mod selfadjoint;
pub mod skcolor;
pub mod smooth;
pub mod streakmask;
pub mod warp;

pub use ptsetreg::{RansacResult, estimate_affine_2d, estimate_affine_partial_2d, estimate_translation_3d, find_homography};
pub use warp::{Border, Interpolation, warp_perspective};
pub mod ocv;
use astrot_par as parx;
