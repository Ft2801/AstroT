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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};

/// Maximum number of words the engine keeps from one line (`MAX_COMMAND_WORDS` in
/// `core/command.h`); `parse_line` stops after `MAX_COMMAND_WORDS - 1` words.
pub const MAX_COMMAND_WORDS: usize = 50;

/// Split a console or script line into words, ported from the engine `parse_line`
/// (`core/command_line_processor.c`) so that every engine script tokenises identically:
///
/// - words are separated by blanks (space, tab); CR or LF end the line;
/// - a double or a single quote opens a quoted word only at the start of a word, and the
///   matching quote closes it (`cd 'My Data'`, `"-out=/a b/c.fit"`); the closing quote also
///   ends the word, so `"a b"c` gives `a b` and `c`;
/// - a quote inside a word is a literal character: `-out="x.fit"` keeps both quotes, as in
///   the engine (quote the whole word instead, see [`quote_warning`]);
/// - an unterminated quoted word runs to the end of the line;
/// - `#` is an ordinary character inside a line.
///
/// The only addition to the engine: a line whose first non-blank character is `#` is a comment
/// (the engine scripts accept `#` in the first column only, see `execute_script`).
/// The function never fails; it returns `Result` for API stability.
pub fn split(line: &str) -> Result<Vec<String>> {
    let b = line.as_bytes();
    let len = b.len();
    let at = |i: usize| -> u8 { if i < len { b[i] } else { 0 } };
    let blank = |c: u8| c == b' ' || c == b'\t';
    if line.trim_start_matches([' ', '\t']).starts_with('#') {
        return Ok(Vec::new());
    }
    let mut words = Vec::new();
    let mut i = 0usize;
    // the engine keeps `string_starter` across words; it is only reset by a closing quote.
    let mut starter = 0u8;
    loop {
        while i < len && blank(b[i]) {
            i += 1;
        }
        if at(i) == b'"' || at(i) == b'\'' {
            starter = at(i);
            i += 1;
        }
        let c = at(i);
        if c == 0 || c == b'\n' || c == b'\r' {
            break;
        }
        let start = i;
        loop {
            i += 1;
            if starter != 0 && at(i) == starter {
                starter = 0;
                break;
            }
            let c = at(i);
            if !(i < len && (!blank(c) || starter != 0) && c != b'\r' && c != b'\n') {
                break;
            }
        }
        words.push(String::from_utf8_lossy(&b[start..i.min(len)]).into_owned());
        if at(i) == 0 {
            break;
        }
        i += 1;
        if words.len() >= MAX_COMMAND_WORDS - 1 {
            break;
        }
    }
    Ok(words)
}

/// The line that [`split`] reads back as these words: the ones with blanks, or that begin with a
/// quote, are quoted.
pub fn join<S: AsRef<str>>(words: &[S]) -> String {
    let quoted = |w: &S| {
        let w = w.as_ref();
        if !w.contains([' ', '\t']) && !w.starts_with(['"', '\'']) {
            return w.to_string();
        }
        let quote = if w.contains('"') { '\'' } else { '"' };
        format!("{quote}{w}{quote}")
    };
    words.iter().map(quoted).collect::<Vec<_>>().join(" ")
}

/// GLib `g_shell_unquote`, which the engine applies to a few option values (`-bias=` of
/// `calibrate`, the `pm` expression, `set -import=`): single and double quoted parts are
/// unquoted anywhere in the string, a backslash escapes any character outside quotes (an
/// escaped newline is removed) and, inside double quotes, only `"`, `\\`, `` ` ``, `$` and
/// newline. Returns `None` on an unmatched quote, like GLib returning `NULL`.
pub fn shell_unquote(s: &str) -> Option<String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < c.len() {
        while i < c.len() && c[i] != '"' && c[i] != '\'' {
            if c[i] == '\\' {
                i += 1;
                if i < c.len() {
                    if c[i] != '\n' {
                        out.push(c[i]);
                    }
                    i += 1;
                }
            } else {
                out.push(c[i]);
                i += 1;
            }
        }
        if i < c.len() {
            let quote = c[i];
            i += 1;
            let mut closed = false;
            while i < c.len() {
                let ch = c[i];
                if ch == quote {
                    i += 1;
                    closed = true;
                    break;
                }
                if quote == '"' && ch == '\\' {
                    i += 1;
                    match c.get(i) {
                        Some(&e @ ('"' | '\\' | '`' | '$' | '\n')) => {
                            out.push(e);
                            i += 1;
                        }
                        _ => out.push('\\'),
                    }
                } else {
                    out.push(ch);
                    i += 1;
                }
            }
            if !closed {
                return None;
            }
        }
    }
    Some(out)
}

/// Advice for a word such as `-out="My File.fit"`: the engine keeps quotes that do not start a
/// word, so the value would contain the quote characters (the engine then writes into a
/// directory literally named `"`). AstroT executes the line exactly like the engine and adds
/// this note to the output.
pub fn quote_warning(words: &[String]) -> Option<String> {
    let w = words.iter().find(|w| w.starts_with('-') && w.contains("=\""))?;
    Some(format!("note: the quotes in '{w}' are kept literally; quote the whole word instead: \"{}\"", w.replace('"', "")))
}

/// Value of a `-key=value` option (case-insensitive key), if present.
pub fn opt<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    let prefix = format!("-{}=", key.to_ascii_lowercase());
    args.iter().find_map(|a| {
        let l = a.to_ascii_lowercase();
        l.starts_with(&prefix).then(|| &a[prefix.len()..])
    })
}

/// `true` when the flag `-key` (exact, case-insensitive) is present.
pub fn flag(args: &[String], key: &str) -> bool {
    let k = format!("-{}", key.to_ascii_lowercase());
    args.iter().any(|a| a.to_ascii_lowercase() == k)
}

/// Positional (non-option) arguments. Negative numbers count as positionals.
pub fn positionals(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).filter(|a| !a.starts_with('-') || a.parse::<f64>().is_ok()).collect()
}

/// Parse a float with a parameter name for the error message.
pub fn num(s: &str, name: &str) -> Result<f64> {
    let v: f64 = s.trim().parse().map_err(|_| Error::param(name, format!("`{s}` is not a number")))?;
    if v.is_finite() { Ok(v) } else { Err(Error::param(name, "must be finite")) }
}

/// Parse a non-negative integer.
pub fn uint(s: &str, name: &str) -> Result<u64> {
    s.trim().parse().map_err(|_| Error::param(name, format!("`{s}` is not a non-negative integer")))
}

/// Parse a level in ADU, a whole number. `unit`: the command takes levels from 0 to 1 too.
pub fn adu(s: &str, name: &str, unit: bool) -> Result<u64> {
    let hint = if unit { ", or 0 to 1 with -unit" } else { "" };
    s.trim().parse().map_err(|_| Error::param(name, format!("`{s}` is not a level: whole numbers from 0 to 65535{hint}")))
}

/// Parse a boolean word as the engine and the dialogs spell it: `on`/`off`, `true`/`false`,
/// `yes`/`no` or `1`/`0`, case-insensitive.
pub fn boolean(s: &str, name: &str) -> Result<bool> {
    let v = s.trim();
    if v.eq_ignore_ascii_case("on") || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes") || v == "1" {
        Ok(true)
    } else if v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("no") || v == "0" {
        Ok(false)
    } else {
        Err(Error::param(name, format!("`{s}` is not on or off")))
    }
}

/// Error for a wrong number of arguments, quoting the usage.
/// Parse a signed integer with a parameter name for the error message.
pub fn int(s: &str, name: &str) -> Result<i64> {
    s.trim().parse::<i64>().map_err(|_| Error::param(name, format!("expected an integer, got `{s}`")))
}

pub fn usage_err(usage: &str) -> Error {
    Error::param("arguments", format!("usage: {usage}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn tokenizer_matches_plan_parse_line() {
        let sp = |l: &str| split(l).unwrap();
        assert_eq!(sp("cd \"My Data\""), vec!["cd", "My Data"]);
        assert_eq!(sp("cd 'My Data'"), vec!["cd", "My Data"]);
        assert_eq!(sp("  "), Vec::<String>::new());
        assert_eq!(sp("# comment"), Vec::<String>::new());
        assert_eq!(sp("  # indented comment"), Vec::<String>::new());
        // `#` inside a line is an ordinary character in the engine.
        assert_eq!(sp("save m31#2 # x"), vec!["save", "m31#2", "#", "x"]);
        // Quotes only open a word at its start; inside a word they are literal.
        assert_eq!(sp("stack s -out=\"a b.fit\""), vec!["stack", "s", "-out=\"a", "b.fit\""]);
        assert_eq!(sp("stack s \"-out=a b.fit\""), vec!["stack", "s", "-out=a b.fit"]);
        // The closing quote ends the word.
        assert_eq!(sp("\"a b\"c d"), vec!["a b", "c", "d"]);
        // An unterminated quoted word runs to the end of the line.
        assert_eq!(sp("cd \"oops it"), vec!["cd", "oops it"]);
        // A double quote inside a single quoted word is kept.
        assert_eq!(sp("echo 'say \"hi\"' x"), vec!["echo", "say \"hi\"", "x"]);
        // Tabs are blanks; CR ends the line.
        assert_eq!(sp("load\ta.fit\r"), vec!["load", "a.fit"]);
        // the engine stops after MAX_COMMAND_WORDS - 1 words.
        let long = (0..60).map(|i| i.to_string()).collect::<Vec<_>>().join(" ");
        assert_eq!(sp(&long).len(), MAX_COMMAND_WORDS - 1);
    }

    #[test]
    fn a_joined_line_splits_into_the_same_words() {
        for line in
            ["spcc \"-oscsensor=Canon EOS 60D\" -limitmag=5", "cd 'My Data'", "echo 'say \"hi\"' x", "stack s -out=\"a.fit\"", "load a"]
        {
            let words = split(line).unwrap();
            assert_eq!(split(&join(&words)).unwrap(), words, "{line}");
        }
    }

    #[test]
    fn shell_unquote_matches_glib() {
        assert_eq!(shell_unquote("\"=1000\"").as_deref(), Some("=1000"));
        assert_eq!(shell_unquote("=1000").as_deref(), Some("=1000"));
        assert_eq!(shell_unquote("'a b'c\"d e\"").as_deref(), Some("a bcd e"));
        assert_eq!(shell_unquote("a\\ b").as_deref(), Some("a b"));
        assert_eq!(shell_unquote("\"x\\\"y\\z\"").as_deref(), Some("x\"y\\z"));
        assert_eq!(shell_unquote("'it\\s'").as_deref(), Some("it\\s"));
        assert_eq!(shell_unquote("\"open"), None);
    }

    #[test]
    fn quote_warning_points_at_mid_word_quotes() {
        let w = split("stack s -out=\"x.fit\"").unwrap();
        assert!(quote_warning(&w).unwrap().contains("\"-out=x.fit\""));
        assert!(quote_warning(&split("stack s \"-out=x.fit\"").unwrap()).is_none());
    }

    #[test]
    fn options() {
        let a = s(&["-D=2.5", "-human", "-0.5", "R"]);
        assert_eq!(opt(&a, "d"), Some("2.5"));
        assert!(flag(&a, "human"));
        assert!(!flag(&a, "hum"));
        assert_eq!(positionals(&a), vec!["-0.5", "R"]);
        assert!(num("x", "v").is_err());
        assert!(num("inf", "v").is_err());
    }
}
