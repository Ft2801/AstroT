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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// installs the Little CMS fast floating point extensions, Copyright (c)
// 1998-2023 Marti Maria Saguer, licensed under GPL-3.0-or-later, built from
// `csrc/lcms2_fast_float` (the copy Siril ships).
// -----------------------------------------------------------------------------

//! The fast floating point plug-in of Little CMS. The reference creates every colour context
//! with it, so its float transforms are the plug-in's optimised ones (curves sampled in tables,
//! a matrix in float, tetrahedral CLUTs) rather than those of the bare library: installing it in
//! the global context makes the transforms of AstroT give the same numbers.

use std::ffi::c_void;

#[allow(unsafe_code)]
unsafe extern "C" {
    /// The descriptor of the plug-in, a static structure Little CMS only reads.
    fn cmsFastFloatExtensions() -> *mut c_void;
}

/// Install the plug-in in the global context of Little CMS. The first call installs it, later
/// calls do nothing; it must run before the transforms it should optimise are created.
pub fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: `cmsFastFloatExtensions` returns a pointer to a static plug-in descriptor that
        // stays valid for the whole run, which is what `cmsPlugin` expects.
        #[allow(unsafe_code)]
        unsafe {
            lcms2_sys::cmsPlugin(cmsFastFloatExtensions());
        }
    });
}
