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
// This file is derived from SEP (https://github.com/sep-developers/sep),
// Copyright 1993-2011 Emmanuel Bertin (IAP/CNRS/UPMC) and 2014 the SEP
// developers, licensed under LGPL-3.0-or-later.  Modified by Fabio Tempera
// (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! Source Extractor as a library (SEP 1.4.1), the detection the star tools of the reference
//! suite run through `import sep`.

pub mod aperture;
pub mod background;
pub mod extract;

pub use aperture::{flux_radius, sum_circle};
pub use background::{Background, BackgroundOptions};
pub use extract::{ExtractError, ExtractOptions, Noise, Source, extract};
