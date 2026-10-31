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
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};

use crate::words;

/// One executable script line.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptLine {
    /// 1-based line number in the source.
    pub number: usize,
    pub words: Vec<String>,
}

/// Parse a script into executable lines (comments/blank lines dropped).
pub fn parse_script(text: &str) -> Result<Vec<ScriptLine>> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let w = words::split(raw).map_err(|e| Error::Script { line: i + 1, reason: e.to_string() })?;
        if !w.is_empty() {
            out.push(ScriptLine { number: i + 1, words: w });
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines_with_numbers() {
        let s = parse_script("# header\n\nload a.fit\r\n  asinh 10\n  # indented\ncd 'my dir'\n").unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].number, 3);
        assert_eq!(s[0].words, vec!["load", "a.fit"]);
        assert_eq!(s[1].words, vec!["asinh", "10"]);
        assert_eq!(s[2].words, vec!["cd", "my dir"]);
        // the engine never rejects a line while tokenising: an open quote runs to the end of line.
        assert_eq!(parse_script("ok\ncd \"x y").unwrap()[1].words, vec!["cd", "x y"]);
    }
}
