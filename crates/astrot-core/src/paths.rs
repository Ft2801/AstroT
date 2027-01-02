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

//! The one way paths are written: the separator of the system everywhere, `\` on Windows and `/`
//! on Linux and macOS. Windows takes both, so a path typed or stored with the other one works the
//! same; only what is shown and kept changes.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// `path` with the separator of the system and, on Windows, without the `\\?\` prefix of the
/// extended form of a drive path.
pub fn native(path: &Path) -> PathBuf {
    if !cfg!(windows) {
        return path.to_path_buf();
    }
    path.to_str().map_or_else(|| path.to_path_buf(), |text| PathBuf::from(windows_path(text)))
}

/// [`native`] for a path kept as text. An address (`https://...`) stays as it is.
pub fn native_text(path: &str) -> String {
    if !cfg!(windows) || path.contains("://") { path.to_string() } else { windows_path(path) }
}

fn windows_path(text: &str) -> String {
    let text = match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest,
        _ => text,
    };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let c = if c == '/' { '\\' } else { c };
        // two separators in a row are one, but for the two that begin a network path
        if c == '\\' && out.len() > 1 && out.ends_with('\\') {
            continue;
        }
        out.push(c);
    }
    out
}

/// A line of the log with its paths written like [`native`] does.
pub fn in_line(line: &str) -> Cow<'_, str> {
    if cfg!(windows) { windows_line(line) } else { Cow::Borrowed(line) }
}

/// The paths of a line begin with a drive (`C:/`) or climb a folder (`../`), and end at a quote, a
/// character no name can hold, or the punctuation of the sentence around them.
fn windows_line(line: &str) -> Cow<'_, str> {
    if !line.contains('/') && !line.contains(r"\\?\") {
        return Cow::Borrowed(line);
    }
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        let free = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || matches!(bytes[i - 1], b'.' | b'/' | b'\\' | b'%'));
        let drive = |at: usize| {
            bytes.get(at).is_some_and(u8::is_ascii_alphabetic)
                && bytes.get(at + 1) == Some(&b':')
                && matches!(bytes.get(at + 2), Some(b'/' | b'\\'))
                // `s://` is the end of the scheme of an address
                && !rest[at - i..].get(2..4).is_some_and(|s| s == "//")
        };
        let extended = rest.starts_with(r"\\?\") && drive(i + 4);
        if free && (extended || drive(i) || rest.starts_with("../")) {
            let quote = i.checked_sub(1).map(|k| bytes[k]).filter(|q| matches!(q, b'"' | b'\''));
            let end = path_end(rest, quote);
            out.push_str(&windows_path(&rest[..end]));
            i += end;
            continue;
        }
        let Some(c) = rest.chars().next() else { break };
        out.push(c);
        i += c.len_utf8();
    }
    Cow::Owned(out)
}

/// Whether what follows a blank is about the path and not part of its name: a counter (`3/5`) or a
/// text in brackets, unless the name of a folder goes on after it (`Program Files (x86)\`).
fn remark(text: &str) -> bool {
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let n = digits(text);
    if n > 0 {
        return text[n..].starts_with('/') && digits(&text[n + 1..]) > 0;
    }
    let close = match text.as_bytes().first() {
        Some(b'(') => ')',
        Some(b'[') => ']',
        _ => return false,
    };
    text.find(close).is_none_or(|k| !text[k..].contains(['/', '\\']))
}

/// Where the path that `rest` begins with ends.
fn path_end(rest: &str, quote: Option<u8>) -> usize {
    let skip = if rest.starts_with(r"\\?\") { 4 } else { 0 };
    let b = rest.as_bytes();
    for (k, c) in rest.char_indices().skip(skip) {
        if quote.is_some_and(|q| c == char::from(q)) || matches!(c, '"' | '<' | '>' | '|' | '*' | '?' | '\n' | '\r' | '\t') {
            return k;
        }
        if quote.is_none() {
            let blank_after = b.get(k + 1).is_none_or(|n| *n == b' ');
            // `file: text`, `file, text`, `file -> file`, `file (text`, `file 3/5`
            let ends = matches!(c, ':' | ',' | ';') && blank_after && k > 2
                || c == ' ' && (rest[k..].starts_with(" -> ") || rest[k..].starts_with(" http") || remark(&rest[k + 1..]));
            if ends {
                return k;
            }
        }
    }
    rest.len()
}

/// Whether `path` ends with an extension: `M42 1.5h` and `stack_2026.12.10` have a dot but none.
pub fn has_extension(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        let e = e.to_string_lossy();
        e.eq_ignore_ascii_case("3fr") || !(e.is_empty() || e.contains(' ') || e.starts_with(|c: char| c.is_ascii_digit()))
    })
}

/// `path` with `ext` after it when it has no extension of its own.
pub fn with_default_extension(path: impl Into<PathBuf>, ext: &str) -> PathBuf {
    let mut path = path.into();
    if !has_extension(&path) {
        path.as_mut_os_string().push(format!(".{ext}"));
    }
    path
}

/// `path` without its extension, if it has one.
pub fn without_extension(path: PathBuf) -> PathBuf {
    if has_extension(&path) { path.with_extension("") } else { path }
}

/// The path as the file system compares it: upper and lower case are the same name on Windows and
/// on macOS.
pub fn name_key(path: &Path) -> PathBuf {
    if cfg!(any(windows, target_os = "macos")) { PathBuf::from(path.to_string_lossy().to_lowercase()) } else { path.to_path_buf() }
}

/// Whether two paths lead to the same file, however they are written.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let full = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    a == b || full(a) == full(b)
}

/// The name of an image file without its extension, both parts of it for a compressed FITS
/// (`M42.fit.fz`): what the files made from it are named after.
pub fn image_stem(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy();
    let packed = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("fz"));
    let inner = stem
        .rsplit_once('.')
        .filter(|(name, ext)| packed && !name.is_empty() && ["fit", "fits", "fts"].iter().any(|e| ext.eq_ignore_ascii_case(e)));
    Some(inner.map_or(&*stem, |(name, _)| name).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_named_after_the_image_without_its_extension() {
        for (file, stem) in
            [("a/M42.fit", "M42"), ("M42.xisf", "M42"), ("M42.fits.fz", "M42"), ("M42 1.5h.fit", "M42 1.5h"), ("M42", "M42")]
        {
            assert_eq!(image_stem(Path::new(file)).as_deref(), Some(stem), "{file}");
        }
    }

    #[test]
    fn a_dot_in_a_name_is_not_an_extension() {
        for (name, whole) in [
            ("M42", "M42.fit"),
            ("M42 1.5h", "M42 1.5h.fit"),
            ("stack_2026.12.10", "stack_2026.12.10.fit"),
            ("ngc.7000", "ngc.7000.fit"),
            ("M42.tif", "M42.tif"),
            ("a.3fr", "a.3fr"),
        ] {
            assert_eq!(with_default_extension(name, "fit"), Path::new(whole));
        }
        assert_eq!(without_extension("curve 1.5h".into()), Path::new("curve 1.5h"));
        assert_eq!(without_extension("curve.csv".into()), Path::new("curve"));
    }

    #[test]
    fn a_windows_path_has_one_kind_of_separator() {
        assert_eq!(windows_path(r"C:\astro/m42/light.fit"), r"C:\astro\m42\light.fit");
        assert_eq!(windows_path(r"\\?\C:\astro\m42"), r"C:\astro\m42");
        assert_eq!(windows_path("//server/share//x"), r"\\server\share\x");
        assert_eq!(windows_path("../masters/dark"), r"..\masters\dark");
        assert_eq!(native_text("https://example.org/a/b"), "https://example.org/a/b");
        let shown = native(Path::new("a/b")).display().to_string();
        assert_eq!(shown, if cfg!(windows) { r"a\b" } else { "a/b" });
    }

    #[test]
    fn only_the_paths_of_a_line_change() {
        for (line, wanted) in [
            (r"Saving image: C:/astro\m 42/a.fit", r"Saving image: C:\astro\m 42\a.fit"),
            ("Setting CWD to 'C:/my data/x'/y", r"Setting CWD to 'C:\my data\x'/y"),
            ("C:/a/b.fit, 3/5 done", r"C:\a\b.fit, 3/5 done"),
            ("C:/a/b.fit 3/5", r"C:\a\b.fit 3/5"),
            ("C:/Program Files (x86)/astap/a.exe (found)", r"C:\Program Files (x86)\astap\a.exe (found)"),
            ("C:/a/b.fit (1/2)", r"C:\a\b.fit (1/2)"),
            ("C:/a/b.fit: 2.5 arcsec/px", r"C:\a\b.fit: 2.5 arcsec/px"),
            ("from C:/a/b -> D:/c/d", r"from C:\a\b -> D:\c\d"),
            ("Asking https://example.org/a/b", "Asking https://example.org/a/b"),
            ("Scale 1.79 arcsec/px, 1/2", "Scale 1.79 arcsec/px, 1/2"),
            (r"in \\?\C:\Temp/x.tif now", r"in C:\Temp\x.tif now"),
            ("dark ../masters/dark.fit", r"dark ..\masters\dark.fit"),
        ] {
            assert_eq!(windows_line(line), wanted, "{line}");
        }
    }
}
