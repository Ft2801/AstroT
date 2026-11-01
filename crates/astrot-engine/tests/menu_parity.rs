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

#![allow(clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use astrot_engine::Engine;

/// Extract every `Action::Run("name")` payload from the menu catalogue source.
/// The engine commands the menu entries run or open a window for (`Action::Run("..")` and
/// `Tool("..")`).
fn menu_run_commands(menus_rs: &str) -> Vec<String> {
    let mut out = Vec::new();
    for needle in ["Action::Run(\"", "Tool(\""] {
        let mut rest = menus_rs;
        while let Some(pos) = rest.find(needle) {
            let after = &rest[pos + needle.len()..];
            match after.find('"') {
                Some(end) => {
                    out.push(after[..end].to_string());
                    rest = &after[end + 1..];
                }
                None => break,
            }
        }
    }
    out
}

#[test]
fn every_menu_entry_resolves_to_a_registered_command() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let menus_path = manifest.parent().expect("crate dir has a parent workspace dir").join("astrot-ui/src/menus.rs");
    let source = std::fs::read_to_string(&menus_path).unwrap_or_else(|e| panic!("cannot read {}: {e}", menus_path.display()));

    let menu_cmds = menu_run_commands(&source);
    assert!(menu_cmds.len() >= 100, "expected a substantial menu catalogue, found only {} entries", menu_cmds.len());

    let engine = Engine::new();
    let registered: std::collections::HashSet<&'static str> =
        engine.commands().iter().flat_map(|c| std::iter::once(c.name).chain(c.aliases.iter().copied())).collect();

    let mut dangling: Vec<&String> = menu_cmds.iter().filter(|c| !registered.contains(c.as_str())).collect();
    dangling.sort();
    dangling.dedup();
    assert!(dangling.is_empty(), "menu entries with no registered command: {dangling:?}");
}
