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
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! The text files of the engine as the reference writes them on the platform: on Windows every
//! line ends with `\r\n` (`SIRIL_EOL`, and the text mode of `fopen`), elsewhere with `\n`.

use std::path::Path;

/// The line end of the text files of the platform.
pub const EOL: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// `text` with the line ends of the platform: every `\n` that is not already part of `\r\n`
/// becomes [`EOL`].
pub fn native(text: &str) -> std::borrow::Cow<'_, str> {
    if !cfg!(windows) || !text.contains('\n') {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + text.len() / 32);
    let mut prev = '\0';
    for c in text.chars() {
        if c == '\n' && prev != '\r' {
            out.push('\r');
        }
        out.push(c);
        prev = c;
    }
    std::borrow::Cow::Owned(out)
}

/// Write `text` to `path` with the line ends of the platform.
pub fn write(path: impl AsRef<Path>, text: &str) -> std::io::Result<()> {
    std::fs::write(path, native(text).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_ends_follow_the_platform() {
        let t = native("a\nb\r\nc\n");
        if cfg!(windows) {
            assert_eq!(t, "a\r\nb\r\nc\r\n");
        } else {
            assert_eq!(t, "a\nb\r\nc\n");
        }
    }
}
