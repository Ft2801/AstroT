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
// The policy above is about production code: a test that cannot fail loudly is not a test,
// so the unit tests of this crate may unwrap, expect, panic and mark unreachable arms.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

pub mod abe;
pub mod ai_tools;
pub mod annot;
pub mod arith;
pub mod blemish;
pub mod blind;
pub mod blind_si;
pub mod catalog;
pub mod cbe;
pub mod clone_stamp;
pub mod colour;
pub mod convo;
pub mod cvresize;
pub mod deconvolution;
pub mod derotate;
pub mod display_stretch;
pub mod dither;
pub mod drizzle;
pub mod extract_stars;
pub mod fft;
pub mod fftwf;
pub mod fitpack;
pub mod focal_plane;
mod focal_plane_lut;
mod geometry;
pub mod halos;
pub mod heal;
pub mod healpix;
pub mod hunter;
pub mod imppg;
pub mod isophote;
pub mod mask;
pub mod minpack;
pub mod mosaic;
pub mod narrowband;
pub mod palette;
pub mod par;
use astrot_par as parx;
pub mod pcc;
pub mod pocketfft;
pub mod peeker;
pub mod photometry;
pub mod planet_wavelets;
pub mod pupil_psf;
pub mod raw_editor;
pub mod raw_editor_nr;
pub mod seamless;
pub mod signature_insert;
pub mod sky;
pub mod slap;
pub mod spcc;
pub mod spcc_gaia;
pub mod spikes;
pub mod stars;
pub mod unwarp;

pub use abe::{AbeOptions, abe, abe_with};
pub use arith::{NegativeMode, fmul, negate, negative, offset};
pub use cbe::{CbeOptions, compute_gradient_map, extract as catalog_background_extraction};
pub use colour::{
    ScnrChannel, ScnrMethod, ScnrParams, ScnrType, extract_channel, merge_channels, scnr, scnr_channel, scnr_method, scnr_u16,
};
pub use display_stretch::{DisplayStretch, StretchResult, display_stretch};
pub use extract_stars::{DetectedStar, extract_stars};
pub use geometry::{
    CanvasAnchor, Interpolation, anchor_offsets, bin, bin_block, bin_u16, crop, crop_clamped, crop_rotated, mirror_x, mirror_y, resample,
    resample_u16, resize_canvas, resize_canvas_at, rotate_bilinear, rotate90_ccw, rotate90_cw, rotate180,
};
pub use pupil_psf::PupilSpec;
pub use spikes::{SpikeConfig, SpikeStar, apply as apply_spikes, detect_stars as detect_spike_stars};
pub use stars::{HqStar, detect_stars_hq, star_mask_hq};
