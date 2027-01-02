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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The preprocessing scripts only use sequences that a command of theirs has made.

#![allow(clippy::expect_used)]

use std::collections::HashSet;

/// The sequences a line makes from the sequence `of`.
fn made(command: &str, of: &str, line: &str) -> Vec<String> {
    match command {
        "convert" | "link" => vec![of.to_string()],
        "calibrate" => vec![format!("pp_{of}")],
        "seqsubsky" => vec![format!("bkg_{of}")],
        "seqextract_ha" => vec![format!("Ha_{of}")],
        "seqextract_haoiii" => vec![format!("Ha_{of}"), format!("OIII_{of}")],
        "register" if !line.contains("-2pass") => vec![format!("r_{of}")],
        "seqapplyreg" => vec![format!("r_{of}")],
        // numbered stacks are the frames of a sequence of their own
        "stack" => {
            let numbered = line.split_once("-out=").and_then(|(_, out)| out.split_whitespace().next()?.rsplit_once('_'));
            numbered
                .filter(|(_, n)| n.len() == 5 && n.bytes().all(|b| b.is_ascii_digit()))
                .map(|(name, _)| name.to_string())
                .into_iter()
                .collect()
        }
        _ => Vec::new(),
    }
}

#[test]
fn every_stacked_sequence_has_been_made() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts");
    let (mut stacks, mut wrong) = (0, Vec::new());
    for entry in std::fs::read_dir(folder).expect("the scripts").flatten() {
        let path = entry.path();
        // the batch stacks sequences that are already there
        let batch = path.file_stem().is_some_and(|s| s == "stacking_batch");
        if batch || path.extension().is_none_or(|e| e != "atsf") {
            continue;
        }
        let mut known = HashSet::new();
        for line in std::fs::read_to_string(&path).expect("a script").lines() {
            let mut words = line.split_whitespace();
            let (Some(command), Some(of)) = (words.next().map(str::to_ascii_lowercase), words.next()) else { continue };
            if matches!(command.as_str(), "calibrate" | "register" | "seqapplyreg" | "seqplatesolve" | "seqsubsky" | "stack") {
                stacks += usize::from(command == "stack");
                if !known.contains(of) {
                    wrong.push(format!("{}: {line}", path.display()));
                }
            }
            known.extend(made(&command, of, line));
        }
    }
    assert!(stacks > 50, "{stacks}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
