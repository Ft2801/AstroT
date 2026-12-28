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

//! The text files of the engine as the reference writes them on the platform: on Windows every
//! line ends with `\r\n` (the end of line of the engine, and the text mode of `fopen`), elsewhere with `\n`.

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

/// The characters of the bytes 0x80 to 0x9F in the code page of the Western editions of Windows.
const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•',
    '\u{2013}', '\u{2014}', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// The text of a file that an editor or a spreadsheet wrote: UTF-8 with or without its mark,
/// UTF-16 with its mark, or the code page of an older program. `None` for a binary file.
pub fn decode(bytes: Vec<u8>) -> Option<String> {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|b| unit(*b)).collect();
        Some(String::from_utf16_lossy(&units))
    };
    match bytes.as_slice() {
        [0xEF, 0xBB, 0xBF, rest @ ..] => return Some(String::from_utf8_lossy(rest).into_owned()),
        [0xFF, 0xFE, rest @ ..] => return wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => return wide(rest, u16::from_be_bytes),
        _ => {}
    }
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(e) if e.as_bytes().contains(&0) => None,
        Err(e) => {
            let letter = |b: &u8| CP1252.get(usize::from(*b).wrapping_sub(0x80)).copied().unwrap_or(char::from(*b));
            Some(e.as_bytes().iter().map(letter).collect())
        }
    }
}

/// The text of the file `path`, whatever program wrote it (see [`decode`]).
pub fn read(path: impl AsRef<Path>) -> std::io::Result<String> {
    decode(std::fs::read(path)?).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "not a text file"))
}

/// A table with commas between its columns. The spreadsheets of the languages that write 12,5 for
/// 12.5 separate them with semicolons, which the first line tells.
pub fn commas(text: String) -> String {
    let first = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'));
    if !first.is_some_and(|l| l.contains(';')) {
        return text;
    }
    let row = |line: &str| if line.starts_with('#') { line.to_string() } else { line.replace(',', ".").replace(';', ",") };
    text.lines().map(row).collect::<Vec<_>>().join("\n")
}

/// The table of the file `path` (see [`commas`]).
pub fn read_table(path: impl AsRef<Path>) -> std::io::Result<String> {
    read(path).map(commas)
}

/// Write `text` to `path` with the line ends of the platform.
pub fn write(path: impl AsRef<Path>, text: &str) -> std::io::Result<()> {
    crate::atomic::save_quick(path, native(text).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_read_whatever_program_wrote_it() {
        let text = "# così\r\nload a.fit";
        let utf16 = |unit: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(unit).collect::<Vec<u8>>();
        assert_eq!(decode(text.into()).as_deref(), Some(text));
        assert_eq!(decode([b"\xEF\xBB\xBF", text.as_bytes()].concat()).as_deref(), Some(text));
        assert_eq!(decode([vec![0xFF, 0xFE], utf16(u16::to_le_bytes)].concat()).as_deref(), Some(text));
        assert_eq!(decode([vec![0xFE, 0xFF], utf16(u16::to_be_bytes)].concat()).as_deref(), Some(text));
        assert_eq!(decode(b"# cos\xEC 5 \x80".to_vec()).as_deref(), Some("# così 5 €"));
        assert_eq!(decode(vec![0x89, b'P', b'N', b'G', 0, 0]), None);
    }

    #[test]
    fn a_table_of_an_italian_spreadsheet_has_commas_again() {
        let text = "# x, y\nx;y;mag\n12,5;45,25;8\n";
        assert_eq!(commas(text.into()), "# x, y\nx,y,mag\n12.5,45.25,8");
        assert_eq!(commas("12,5;45,2".into()), "12.5,45.2");
        assert_eq!(commas("ra,dec\n1.5,2\n".into()), "ra,dec\n1.5,2\n");
    }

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
