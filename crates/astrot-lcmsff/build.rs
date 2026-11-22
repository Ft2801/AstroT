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
// builds the Little CMS fast floating point extensions, Copyright (c)
// 1998-2023 Marti Maria Saguer, licensed under GPL-3.0-or-later, in the copy
// Siril (https://gitlab.com/free-astro/siril) ships.
// -----------------------------------------------------------------------------

//! Builds the fast floating point plug-in of Little CMS (`csrc/lcms2_fast_float`), the one the
//! reference installs in every colour context, against the headers of the bundled Little CMS (`lcms2-sys`).

// A build script talks to Cargo through its standard output.
#![allow(clippy::print_stdout)]

use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("csrc/lcms2_fast_float");
    println!("cargo:rerun-if-changed={}", dir.display());
    let include = std::env::var("DEP_LCMS2_INCLUDE").unwrap_or_default();
    let mut build = cc::Build::new();
    for path in include.split(if cfg!(windows) { ';' } else { ':' }).filter(|p| !p.is_empty()) {
        build.include(path);
    }
    build.include(&dir).warnings(false);
    // The same arithmetic on every compiler: no fused multiply-add, no fast maths.
    if build.get_compiler().is_like_msvc() {
        build.flag("/fp:precise");
    } else {
        build.flag("-ffp-contract=off").flag("-fno-fast-math");
    }
    let mut sources: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|it| it.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "c")).collect())
        .unwrap_or_default();
    sources.sort();
    build.files(sources).compile("lcms2_fast_float");
}
