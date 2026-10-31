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
// -----------------------------------------------------------------------------

#![allow(clippy::unwrap_used)] // the test writes its dump or fails loudly

use astrot_engine::Engine;
#[test]
fn dump_params() {
    let e = Engine::new();
    let mut out = String::new();
    let mut cmds: Vec<_> = e.commands().iter().collect();
    cmds.sort_by_key(|c| c.name);
    for c in cmds {
        let origins: Vec<String> = c.origins.iter().map(|o| format!("{o:?}")).collect();
        out.push_str(&format!("{}\t{}\t{}\n", c.name, origins.join(","), c.params.len()));
    }
    // The temporary directory of the host: `/tmp` does not exist on Windows.
    std::fs::write(std::env::temp_dir().join("registry.tsv"), out).unwrap();
}
