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
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use std::collections::BTreeMap;
use std::path::Path;

use crate::cfmt::fmt_g;
use crate::meta::{CardValue, Metadata};

/// The mode of the parse (`pathparse_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `PATHPARSE_MODE_READ`: the name is looked for on the disk, the stars are wildcards.
    Read,
    /// `PATHPARSE_MODE_WRITE`: the name is built from the header.
    Write,
    /// `PATHPARSE_MODE_WRITE_NOFAIL`: as the one above, but a key that is missing stops nothing
    /// and is written as it stands, the errors of the parse becoming warnings.
    WriteNofail,
}

/// The status of a parse (`pathparse_errors`): the codes of the engine, the ones between one and
/// twelve stopping the parse and the negative ones being the warnings that let it go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// `PATHPARSE_ERR_OK`
    Ok = 0,
    /// `PATHPARSE_ERR_HEADER_NULL`: the image has no header.
    HeaderNull = 1,
    /// `PATHPARSE_ERR_WRONG_RESERVED_KEYWORD`: `$def` followed by nothing known.
    WrongReservedKeyword = 2,
    /// `PATHPARSE_ERR_LIBRARY_NOTDEFINED`: the library of the preferences is empty.
    LibraryNotDefined = 3,
    /// `PATHPARSE_ERR_KEY_NOT_FOUND`: the keyword is not in the header.
    KeyNotFound = 4,
    /// `PATHPARSE_ERR_WRONG_DATE`: the keyword read as a date is not one.
    WrongDate = 5,
    /// `PATHPARSE_ERR_WRONG_WCS`: the keyword read as coordinates is not any.
    WrongWcs = 6,
    /// `PATHPARSE_ERR_UNSUPPORTED_FORMAT`: the format after the colon is none of the engine's.
    UnsupportedFormat = 7,
    /// `PATHPARSE_ERR_NOSEQLOADED`: `$seqname$` with no sequence loaded.
    NoSeqLoaded = 8,
    /// `PATHPARSE_ERR_BADSTRING`: the value of the keyword cannot be read.
    BadString = 9,
    /// `PATHPARSE_ERR_NO_HIT_FOUND`: no file of the directory answers to the name.
    NoHitFound = 10,
    /// `PATHPARSE_ERR_NO_DIR`: the directory of the name cannot be opened.
    NoDir = 11,
    /// `PATHPARSE_ERR_WILDCARD_SYNTAX`: the star is in the directory part of the name, or there
    /// is more than one date to look for.
    WildcardSyntax = 12,
    /// `PATHPARSE_ERR_MORE_THAN_ONE_HIT`: more than one file answers, the most recent wins.
    MoreThanOneHit = -10,
    /// `PATHPARSE_ERR_HITS_ALL_NEWER`: every file that answers is more recent than the frame.
    HitsAllNewer = -11,
}

impl Status {
    /// The number the engine keeps in its `status`, once the sign of the warnings of the mode that
    /// never fails has been taken into account.
    fn code(self, nofail: bool) -> i32 {
        let c = self as i32;
        if nofail && c > 0 && c <= 9 { -c } else { c }
    }

    /// The text of the error (`display_path_parse_error`).
    fn text(self) -> &'static str {
        match self {
            Self::Ok => "Internal error",
            Self::HeaderNull => "Header is empty",
            Self::WrongReservedKeyword => "Wrong reserved keyword: ",
            Self::LibraryNotDefined => "Library not defined in preferences: ",
            Self::KeyNotFound => "Key not found: ",
            Self::WrongDate => "Wrong date: ",
            Self::WrongWcs => "Wrong coordinates: ",
            Self::UnsupportedFormat => "Unsupported format: ",
            Self::NoSeqLoaded => "No sequence loaded",
            Self::BadString => "Wrongly formatted string: ",
            Self::NoHitFound => "No match found for: ",
            Self::NoDir => "Problem with path: ",
            Self::WildcardSyntax => "Wrong wildcard usage: ",
            Self::MoreThanOneHit => "More than one match for: ",
            Self::HitsAllNewer => "All hits newer than: ",
        }
    }
}

/// What a parse gives back: the name, the status the engine leaves and what it printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// The name with every token replaced, `None` when an error stopped the parse.
    pub out: Option<String>,
    /// The status of the parse, warnings included.
    pub status: Status,
    /// The lines `display_path_parse_error` writes, in their order.
    pub messages: Vec<String>,
}

/// The pattern of a date, `\d{4}-\d{2}-\d{2}` (`DM_PATTERN`).
const DM_PATTERN: &str = "\\d{4}-\\d{2}-\\d{2}";
/// The pattern of a date and a time, `\d{4}-\d{2}-\d{2}T\d{2}-\d{2}-\d{2}` (`DT_PATTERN`).
const DT_PATTERN: &str = "\\d{4}-\\d{2}-\\d{2}T\\d{2}-\\d{2}-\\d{2}";

/// The libraries of the preferences behind the reserved keywords `$defbias`, `$defdark`,
/// `$defflat`, `$defstack` and `$defdisto`, in the order the engine looks for them.
const LIBRARIES: [(&str, &str); 5] = [
    ("bias", "gui_prepro.bias_lib"),
    ("dark", "gui_prepro.dark_lib"),
    ("flat", "gui_prepro.flat_lib"),
    ("stack", "gui_prepro.stack_default"),
    ("disto", "gui_prepro.disto_lib"),
];

/// What the parse holds while it walks the tokens.
struct Parser<'a> {
    meta: Option<&'a Metadata>,
    seqname: Option<&'a str>,
    prefs: &'a BTreeMap<String, String>,
    mode: Mode,
    dir: &'a Path,
    nofail: bool,
    status: Status,
    messages: Vec<String>,
}

impl Parser<'_> {
    /// `display_path_parse_error`: one line for the log, an error aborting and a warning going on.
    fn report(&mut self, what: Status, add: &str) -> bool {
        let code = what.code(self.nofail);
        let (start, end) = if code < 0 { ("Warning code:", "going on") } else { ("Error code:", "aborting") };
        self.messages.push(format!("{start} {code} - {}{add} - {end}", what.text()));
        self.status = what;
        code > 0
    }

    /// `read_key_from_header_text`: the value of a keyword, as text or as a number.
    fn key(&self, key: &str) -> Result<CardValue, Status> {
        let Some(meta) = self.meta else { return Err(Status::HeaderNull) };
        match meta.card(key) {
            Some(c) => Ok(c.value.clone()),
            None => Err(Status::KeyNotFound),
        }
    }

    /// The value of a keyword read as a number (`g_ascii_strtod` of the text of the card).
    fn key_number(&self, key: &str) -> Result<f64, Status> {
        match self.key(key)? {
            CardValue::Real(v) => Ok(v),
            CardValue::Int(v) => Ok(v as f64),
            CardValue::Logical(t) => Ok(if t { 1.0 } else { 0.0 }),
            CardValue::Str(s) => s.trim().parse::<f64>().map_err(|_| Status::BadString),
            CardValue::None => Err(Status::BadString),
        }
    }

    /// The value of a keyword read as text, the numbers being written as the header writes them.
    fn key_text(&self, key: &str) -> Result<String, Status> {
        match self.key(key)? {
            CardValue::Str(s) => Ok(s),
            CardValue::Real(v) => Ok(fmt_g(v)),
            CardValue::Int(v) => Ok(v.to_string()),
            CardValue::Logical(t) => Ok(if t { "T".to_string() } else { "F".to_string() }),
            CardValue::None => Err(Status::BadString),
        }
    }
}

/// A date and a time, as the `GDateTime` of the engine holds them, in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DateTime {
    y: i64,
    m: i64,
    d: i64,
    h: i64,
    min: i64,
    s: i64,
}

/// The days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - (m <= 2) as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a number of days since 1970-01-01.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + (m <= 2) as i64, m, d)
}

impl DateTime {
    /// `FITS_date_to_date_time`: the date of a FITS keyword, `2024-03-11T01:02:03` or the same
    /// with dashes where the colons are, `None` when the text is neither.
    fn parse(text: &str) -> Option<Self> {
        let t = text.trim();
        let date = t.get(..10)?;
        let (y, m, d) = (date.get(0..4)?.parse().ok()?, date.get(5..7)?.parse().ok()?, date.get(8..10)?.parse().ok()?);
        if date.as_bytes().get(4) != Some(&b'-') || date.as_bytes().get(7) != Some(&b'-') {
            return None;
        }
        let (mut h, mut mi, mut s) = (0, 0, 0);
        let rest = t.get(10..).unwrap_or("");
        if !rest.is_empty() {
            if !rest.starts_with('T') {
                return None;
            }
            let time = rest.get(1..)?;
            h = time.get(0..2)?.parse().ok()?;
            mi = time.get(3..5)?.parse().ok()?;
            s = time.get(6..8)?.parse().ok()?;
            if time.as_bytes().get(2) != Some(&b':') && time.as_bytes().get(2) != Some(&b'-') {
                return None;
            }
        }
        Some(Self { y, m, d, h, min: mi, s })
    }

    /// The seconds since 1970-01-01, which is all a comparison and a shift need.
    fn secs(self) -> i64 {
        days_from_civil(self.y, self.m, self.d) * 86_400 + self.h * 3600 + self.min * 60 + self.s
    }

    /// The date and the time of a number of seconds since 1970-01-01.
    fn from_secs(t: i64) -> Self {
        let (days, rest) = (t.div_euclid(86_400), t.rem_euclid(86_400));
        let (y, m, d) = civil_from_days(days);
        Self { y, m, d, h: rest / 3600, min: rest % 3600 / 60, s: rest % 60 }
    }

    /// `date_time_to_date`: `%Y-%m-%d`.
    fn date(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }

    /// `date_time_to_date_time`: `%Y-%m-%dT%H-%M-%S`.
    fn datetime(self) -> String {
        format!("{:04}-{:02}-{:02}T{:02}-{:02}-{:02}", self.y, self.m, self.d, self.h, self.min, self.s)
    }

    /// `g_date_time_add_hours`.
    fn add_hours(self, hours: f64) -> Self {
        Self::from_secs(self.secs() + (hours * 3600.0).round() as i64)
    }
}

/// Right ascension or declination, as `world_cs_alpha_format` and `_delta_format` print
/// them: `%02dh%02dm%02ds` and `%c%02dd%02dm%02ds`.
fn format_ra(hours: f64) -> String {
    let total = (hours % 24.0 + 24.0) % 24.0 * 3600.0;
    let h = (total / 3600.0).floor() as i64;
    let m = ((total - h as f64 * 3600.0) / 60.0).floor() as i64;
    let s = (total - h as f64 * 3600.0 - m as f64 * 60.0).round() as i64;
    format!("{:02}h{:02}m{:02}s", h, m, s)
}

fn format_dec(deg: f64) -> String {
    let sign = if deg < 0.0 { '-' } else { '+' };
    let total = deg.abs() * 3600.0;
    let d = (total / 3600.0).floor() as i64;
    let m = ((total - d as f64 * 3600.0) / 60.0).floor() as i64;
    let s = (total - d as f64 * 3600.0 - m as f64 * 60.0).round() as i64;
    format!("{sign}{:02}d{:02}m{:02}s", d, m, s)
}

/// `world_cs_new_from_objct_ra_dec`: the coordinates of a keyword written as hours,
/// minutes and seconds or as degrees, minutes and seconds.
fn parse_sexagesimal(text: &str) -> Option<f64> {
    let mut parts = text.split([' ', ':']).filter(|p| !p.is_empty());
    let sign = match text.trim_start().chars().next()? {
        '-' => -1.0,
        _ => 1.0,
    };
    let a: f64 = parts.next()?.trim_start_matches('+').parse().ok()?;
    let b: f64 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0.0);
    let c: f64 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0.0);
    Some(sign * (a.abs() + b / 60.0 + c / 3600.0))
}

/// The characters no file name may hold (`forbidden_char` of `core/utils.c`), which the string
/// of a keyword leaves to an underscore.
fn is_forbidden(c: char) -> bool {
    matches!(c, '/' | '\\' | '"' | '\'' | '?' | '%' | '*' | ':' | '|' | '<' | '>' | ';' | '=')
}

/// `replace_spaces_from_str` and `replace_invalid_chars`, the way of `%s`.
fn clean_string(s: &str) -> String {
    s.trim().replace(char::is_whitespace, "_").replace(is_forbidden, "_")
}

/// A format of the C library, `%[flags][width][.precision]conversion`.
#[derive(Debug, Clone, PartialEq)]
struct CFormat {
    zero: bool,
    left: bool,
    plus: bool,
    width: usize,
    precision: Option<usize>,
    conv: char,
}

/// What `sprintf` is given: a number, a string or a percentage.
enum Value<'a> {
    Int(i64),
    Float(f64),
    Str(&'a str),
}

impl CFormat {
    /// The flags, the width, the precision and the conversion of a C format, `None` when the
    /// string is not one (`PATHPARSE_ERR_UNSUPPORTED_FORMAT`).
    fn parse(s: &str) -> Option<Self> {
        let mut b = s.bytes();
        if b.next()? != b'%' {
            return None;
        }
        let (mut zero, mut left, mut plus) = (false, false, false);
        loop {
            match b.clone().next() {
                Some(b'0') => zero = true,
                Some(b'-') => left = true,
                Some(b'+') => plus = true,
                Some(b' ') | Some(b'#') => {}
                _ => break,
            }
            b.next();
        }
        let mut width = String::new();
        while let Some(c @ b'0'..=b'9') = b.clone().next() {
            width.push(char::from(c));
            b.next();
        }
        let mut precision = None;
        if b.clone().next() == Some(b'.') {
            b.next();
            let mut p = String::new();
            while let Some(c @ b'0'..=b'9') = b.clone().next() {
                p.push(char::from(c));
                b.next();
            }
            precision = Some(p.parse().unwrap_or(0));
        }
        let conv = char::from(b.next()?);
        if b.next().is_some() {
            return None;
        }
        if !matches!(conv, 'd' | 'i' | 'u' | 'x' | 'X' | 'f' | 'F' | 'e' | 'E' | 'g' | 'G' | 's') {
            return None;
        }
        Some(Self { zero, left, plus, width: width.parse().unwrap_or(0), precision, conv })
    }

    /// `sprintf`, `None` when the conversion is not one AstroT knows.
    fn apply(&self, v: &Value) -> Option<String> {
        let body = match (self.conv, v) {
            ('d' | 'i', Value::Int(n)) => {
                let neg = *n < 0;
                let mut s = n.abs().to_string();
                if let Some(p) = self.precision {
                    while s.len() < p {
                        s.insert(0, '0');
                    }
                }
                if neg {
                    s.insert(0, '-');
                }
                s
            }
            ('x' | 'X', Value::Int(n)) => {
                let mut s = if *n < 0 { format!("{:x}", n.unsigned_abs()) } else { format!("{:x}", n) };
                if self.conv == 'X' {
                    s = s.to_uppercase();
                }
                if let Some(p) = self.precision {
                    while s.len() < p {
                        s.insert(0, '0');
                    }
                }
                s
            }
            ('f' | 'F', Value::Float(x)) => format!("{:.*}", self.precision.unwrap_or(6), x),
            ('e' | 'E', Value::Float(x)) => {
                let s = format!("{:.*e}", self.precision.unwrap_or(6), x);
                if self.conv == 'E' { s.to_uppercase() } else { s }
            }
            ('g' | 'G', Value::Float(x)) => format_g(*x, self.precision.unwrap_or(6), self.conv == 'G'),
            ('s', Value::Str(s)) => match self.precision {
                Some(p) => s.chars().take(p).collect(),
                None => (*s).to_string(),
            },
            _ => return None,
        };
        let fill = if self.zero && !self.left && matches!(self.conv, 'd' | 'i' | 'u' | 'x' | 'X' | 'f' | 'F' | 'e' | 'E' | 'g' | 'G') {
            '0'
        } else {
            ' '
        };
        let mut out = body;
        if let Value::Int(n) = v {
            if self.plus && *n >= 0 && (self.conv == 'd' || self.conv == 'i') {
                out.insert(0, '+');
            }
        }
        if let Value::Float(x) = v {
            if self.plus && *x >= 0.0 {
                out.insert(0, '+');
            }
        }
        while out.chars().count() < self.width {
            if self.left {
                out.push(' ');
            } else if fill == '0' && (out.starts_with('-') || out.starts_with('+')) {
                out.insert(1, '0');
            } else if fill == '0' {
                out.insert(0, '0');
            } else {
                out.insert(0, ' ');
            }
        }
        Some(out)
    }
}

/// `%g` of the C library: the shorter of `%e` and `%f`, its zeros falling away.
fn format_g(x: f64, precision: usize, upper: bool) -> String {
    let p = precision.max(1);
    let exp = if x == 0.0 { 0 } else { x.abs().log10().floor() as i32 };
    if exp < -4 || exp >= p as i32 {
        let s = format!("{:.*e}", p - 1, x);
        let mut s = if upper { s.to_uppercase() } else { s };
        if let Some(position) = s.find('e') {
            let (m, e) = s.split_at(position);
            let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
            if m.is_empty() {
                s = format!("0{e}");
            } else {
                s = format!("{m}{e}");
            }
        }
        s
    } else {
        let prec = (p as i32 - 1 - exp).max(0) as usize;
        let mut s = format!("{:.*}", prec, x);
        if s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        s
    }
}

/// One piece of the name a file is looked for by.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    /// Characters that must be there as they are.
    Lit(String),
    /// `*`: any run of characters, none of them being a separator.
    Star,
    /// `?`: one character.
    Any,
    /// `\d{N}` of the patterns of a date: that many digits.
    Digits(usize),
}

/// The name of a file, cut into the pieces of a pattern. the engine hands the pattern to a regular
/// expression, which reads the `*` of `bias*.fit` as the `*` of `bia` and not as the star every
/// user means: AstroT reads it as the star, and keeps the digits of the two patterns of a date.
fn pieces(pattern: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => {
                if !lit.is_empty() {
                    out.push(Piece::Lit(std::mem::take(&mut lit)));
                }
                out.push(Piece::Star);
            }
            '?' => {
                if !lit.is_empty() {
                    out.push(Piece::Lit(std::mem::take(&mut lit)));
                }
                out.push(Piece::Any);
            }
            '\\' => match chars.peek() {
                Some('d') => {
                    chars.next();
                    let mut n = String::new();
                    if chars.peek() == Some(&'{') {
                        chars.next();
                        while let Some(&d) = chars.peek() {
                            if d == '}' {
                                chars.next();
                                break;
                            }
                            n.push(d);
                            chars.next();
                        }
                    }
                    if let Ok(count) = n.parse::<usize>() {
                        if !lit.is_empty() {
                            out.push(Piece::Lit(std::mem::take(&mut lit)));
                        }
                        out.push(Piece::Digits(count));
                    } else {
                        lit.push('\\');
                        lit.push('d');
                    }
                }
                _ => lit.push(c),
            },
            _ => lit.push(c),
        }
    }
    if !lit.is_empty() {
        out.push(Piece::Lit(lit));
    }
    out
}

/// Whether the name of a file answers to a pattern, a star standing for any run of characters
/// that holds no separator.
fn matches(pieces: &[Piece], name: &str) -> bool {
    let Some((head, tail)) = pieces.split_first() else {
        return name.is_empty();
    };
    match head {
        Piece::Lit(s) => name.starts_with(s.as_str()) && matches(tail, &name[s.len()..]),
        Piece::Any => !name.is_empty() && matches(tail, &name[1..]),
        Piece::Digits(n) => name.chars().take(*n).all(|c| c.is_ascii_digit()) && name.chars().count() >= *n && matches(tail, &name[*n..]),
        Piece::Star => {
            // The star takes as much of the name as it can, but never a separator.
            let limit = name.find(['/', '\\']).unwrap_or(name.len());
            let (head, _) = name.split_at(limit);
            (0..=head.chars().count()).map(|i| head.chars().take(i).collect::<String>()).any(|taken| {
                let rest = &head[taken.len()..];
                matches(tail, rest)
            })
        }
    }
}

/// The date of a name of a file, `2024-03-11` or `2024-03-11T01-02-03`, `None` when it holds
/// none: what the expression of a date captures in the names of the directory.
fn date_of_name(name: &str, isdatetime: bool) -> Option<DateTime> {
    let len = if isdatetime { 19 } else { 10 };
    let at = |i: usize| name.as_bytes().get(i).copied();
    (0..name.len().saturating_sub(len - 1)).find_map(|start| {
        let end = start + len;
        if end > name.len() {
            return None;
        }
        let digit = |i: usize| at(start + i).is_some_and(|c| c.is_ascii_digit());
        let dash = |i: usize| at(start + i) == Some(b'-');
        let ok = (0..4).all(digit)
            && dash(4)
            && (5..7).all(digit)
            && dash(7)
            && (8..10).all(digit)
            && (!isdatetime
                || (at(start + 10) == Some(b'T')
                    && (11..13).all(digit)
                    && dash(13)
                    && (14..16).all(digit)
                    && dash(16)
                    && (17..19).all(digit)));
        if ok { DateTime::parse(&name[start..end]) } else { None }
    })
}

/// The tokens of an expression, the ones between two dollars being the keywords and the others
/// the text that is left as it stands.
fn split_tokens(s: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut lit = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' {
            let rest: String = chars.clone().collect();
            if let Some(end) = rest.find('$').filter(|&e| e > 0) {
                if !lit.is_empty() {
                    out.push((false, std::mem::take(&mut lit)));
                }
                out.push((true, rest.chars().take(end).collect()));
                for _ in 0..=end {
                    chars.next();
                }
                continue;
            }
        }
        lit.push(c);
    }
    if !lit.is_empty() {
        out.push((false, lit));
    }
    out
}

/// How many times a text holds another (`count_pattern_occurence`).
fn count_occurrences(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut n = 0;
    let mut rest = haystack;
    while let Some(i) = rest.find(needle) {
        n += 1;
        rest = &rest[i + needle.len()..];
    }
    n
}

impl Parser<'_> {
    /// The walk of the tokens, `None` when an error stopped the parse.
    fn run(&mut self, expression: &str) -> Option<String> {
        let local = if let Some(rest) = expression.strip_prefix("$def") {
            match LIBRARIES.iter().find(|(name, _)| *name == rest) {
                Some((_, pref)) => match self.prefs.get(*pref) {
                    Some(v) if !v.is_empty() => v.clone(),
                    _ => {
                        self.report(Status::LibraryNotDefined, expression);
                        return None;
                    }
                },
                None => {
                    let abort = self.report(Status::WrongReservedKeyword, expression);
                    return if abort { None } else { Some(expression.to_string()) };
                }
            }
        } else {
            expression.to_string()
        };
        if self.meta.is_none() && self.report(Status::HeaderNull, "") {
            return None;
        }
        if count_occurrences(&local, "$*DATE") > 1 && self.report(Status::WildcardSyntax, &local) {
            return None;
        }
        let mut tokens = split_tokens(&local);
        let (mut has_wildcard, mut target_date, mut isdatetime) = (false, None, false);
        for (is_key, text) in &mut tokens {
            let Some((k, f)) = text.split_once(':') else {
                // `g_strv_length(subs) == 1`: only the name of the sequence is known here.
                if text == "seqname" {
                    match self.seqname {
                        Some(name) => {
                            let tail = if name.ends_with('_') || name.ends_with('-') { "" } else { "_" };
                            *text = format!("{name}{tail}");
                        }
                        None => {
                            if self.report(Status::NoSeqLoaded, "") {
                                return None;
                            }
                        }
                    }
                } else if *is_key && self.mode == Mode::Read {
                    // An expression like `$FILTER$` is left as the keyword, without its dollars.
                }
                continue;
            };
            // The drive of a Windows path, `C:\`, is not a keyword.
            if k.len() == 1 && (f.starts_with('\\') || f.starts_with('/')) {
                continue;
            }
            let (mut key, mut buf) = (String::new(), String::new());
            let mut has_wildcard_date = false;
            if let Some(star) = k.strip_prefix('*') {
                if self.mode == Mode::Read {
                    has_wildcard = true;
                    if f.starts_with("dm") {
                        buf = DM_PATTERN.to_string();
                        has_wildcard_date = true;
                        key = star.to_string();
                    } else if f.starts_with("dt") {
                        buf = DT_PATTERN.to_string();
                        has_wildcard_date = true;
                        isdatetime = true;
                        key = star.to_string();
                    } else {
                        buf = "*".to_string();
                    }
                } else {
                    key = star.to_string();
                }
            } else {
                key = k.to_string();
            }
            let (mut date_value, mut is_datetime_value) = (None, false);
            if !buf.starts_with('*') {
                if f.starts_with('%') && (f.ends_with('d') || f.ends_with('f')) {
                    // `sprintf` of the number, the spaces a width may have left falling away.
                    match CFormat::parse(f) {
                        None => {
                            if self.report(Status::UnsupportedFormat, f) {
                                return None;
                            }
                        }
                        Some(_) => {
                            if !self.value(&key, f, &mut buf) {
                                return None;
                            }
                        }
                    }
                } else if f.starts_with('%') && f.ends_with('s') {
                    if !self.value(&key, f, &mut buf) {
                        return None;
                    }
                    buf = clean_string(&buf);
                } else if let Some(remaining) = f.strip_prefix("dm") {
                    let hours: f64 = -remaining.trim().parse().unwrap_or(0.0);
                    match self.key_text(&key) {
                        Ok(t) => match DateTime::parse(&t) {
                            Some(d) => date_value = Some(d.add_hours(hours)),
                            None => {
                                if self.report(Status::WrongDate, &key) {
                                    return None;
                                }
                            }
                        },
                        Err(e) => {
                            if self.report(e, &key) {
                                return None;
                            }
                        }
                    }
                } else if f.starts_with("dt") {
                    is_datetime_value = true;
                    match self.key_text(&key) {
                        Ok(t) => match DateTime::parse(&t) {
                            Some(d) => date_value = Some(d),
                            None => {
                                if self.report(Status::WrongDate, &key) {
                                    return None;
                                }
                            }
                        },
                        Err(e) => {
                            if self.report(e, &key) {
                                return None;
                            }
                        }
                    }
                } else if f.starts_with("ra") || f.starts_with("dec") {
                    let (is_ra, numeric) = (f.starts_with("ra"), f.ends_with('n'));
                    let coords = if numeric {
                        match self.key_number(&key) {
                            Ok(v) => Some(if is_ra { format_ra(v / 15.0) } else { format_dec(v) }),
                            Err(e) => {
                                if self.report(e, &key) {
                                    return None;
                                }
                                None
                            }
                        }
                    } else {
                        match self.key_text(&key) {
                            Ok(t) => match parse_sexagesimal(&t) {
                                Some(v) => Some(if is_ra { format_ra(v) } else { format_dec(v) }),
                                None => {
                                    if self.report(Status::WrongWcs, &key) {
                                        return None;
                                    }
                                    None
                                }
                            },
                            Err(e) => {
                                if self.report(e, &key) {
                                    return None;
                                }
                                None
                            }
                        }
                    };
                    if let Some(c) = coords {
                        buf = c;
                    }
                } else if self.report(Status::UnsupportedFormat, f) {
                    return None;
                }
            }
            if let Some(d) = date_value {
                if has_wildcard_date {
                    target_date = Some(d.date());
                } else {
                    buf = if is_datetime_value { d.datetime() } else { d.date() };
                }
            }
            if buf.is_empty() && self.mode == Mode::WriteNofail {
                buf = key.chars().take(9).collect();
            }
            *text = buf;
        }
        let out = tokens.into_iter().map(|(_, t)| t).collect::<String>();
        if has_wildcard { self.wildcard_check(&out, target_date.as_deref(), isdatetime) } else { Some(out) }
    }

    /// `sprintf` of a keyword read as a number: `false` when the parse must stop.
    fn value(&mut self, key: &str, format: &str, buf: &mut String) -> bool {
        let Some(spec) = CFormat::parse(format) else {
            return !self.report(Status::UnsupportedFormat, format);
        };
        let out = match spec.conv {
            'd' | 'i' | 'u' | 'x' | 'X' => match self.key_number(key) {
                Ok(v) => spec.apply(&Value::Int(v as i64)),
                Err(e) => return !self.report(e, key),
            },
            'f' | 'F' | 'e' | 'E' | 'g' | 'G' => match self.key_number(key) {
                Ok(v) => spec.apply(&Value::Float(v)),
                Err(e) => return !self.report(e, key),
            },
            _ => match self.key_text(key) {
                Ok(t) => spec.apply(&Value::Str(t.trim())),
                Err(e) => return !self.report(e, key),
            },
        };
        // `remove_spaces_from_str`, which the engine only does for a number: a width that was wider
        // than it left spaces behind, and the spaces of a string are left to `clean_string`.
        let mut out = out.unwrap_or_default();
        if spec.conv != 's' {
            out = out.replace(' ', "");
        }
        *buf = out;
        true
    }

    /// `wildcard_check`: the file of the directory the name answers to.
    fn wildcard_check(&mut self, expression: &str, target_date: Option<&str>, isdatetime: bool) -> Option<String> {
        let pattern = if isdatetime { DT_PATTERN } else { DM_PATTERN };
        let masked = expression.replace(pattern, "[DATE]");
        let path = Path::new(&masked);
        // `g_path_get_dirname` calls the directory of a name without one `.`, and the pattern of
        // the date is put back in both parts once the check on the directory is behind us.
        let dirname = match path.parent().unwrap_or(Path::new("")).to_string_lossy().as_ref() {
            "" => ".".to_string(),
            other => other.to_string(),
        };
        let basename = path.file_name().unwrap_or_default().to_string_lossy().replace("[DATE]", pattern);
        if dirname.contains("[DATE]") || dirname.contains('*') {
            self.report(Status::WildcardSyntax, &dirname);
            return None;
        }
        let dir = self.dir.join(&dirname);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            self.report(Status::NoDir, &dirname);
            return None;
        };
        let wanted = pieces(&basename);
        let mut hits: Vec<(DateTime, String)> = Vec::new();
        let (mut out, mut count, mut newest) = (None::<String>, 0usize, None::<std::time::SystemTime>);
        let reference = target_date.and_then(DateTime::parse);
        if let Some(d) = reference {
            hits.push((d, ".".to_string()));
        }
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !matches(&wanted, &name) {
                continue;
            }
            if reference.is_some() {
                if let Some(found) = date_of_name(&name, isdatetime) {
                    hits.push((found, Path::new(&dirname).join(&name).to_string_lossy().to_string()));
                    count += 1;
                }
            } else {
                let time = entry.metadata().and_then(|m| m.modified()).ok();
                let newer = match (newest, time) {
                    (None, _) => true,
                    (Some(was), Some(t)) => t > was,
                    (Some(_), None) => false,
                };
                if newer {
                    newest = time;
                    out = Some(Path::new(&dirname).join(&name).to_string_lossy().to_string());
                }
                count += 1;
            }
        }
        if count > 1 && reference.is_none() {
            self.report(Status::MoreThanOneHit, &basename);
            self.messages.push(format!("Using most recent matching file: {}", out.clone().unwrap_or_default()));
        } else if reference.is_some() && count >= 1 {
            hits.sort_by(|a, b| match a.0.secs().cmp(&b.0.secs()) {
                std::cmp::Ordering::Equal => {
                    if a.1 == "." {
                        std::cmp::Ordering::Greater
                    } else {
                        std::cmp::Ordering::Less
                    }
                }
                o => o,
            });
            let refpos = hits.iter().position(|h| h.1 == ".").unwrap_or(0);
            if refpos == 0 {
                out = hits.get(1).map(|h| h.1.clone());
                self.report(Status::HitsAllNewer, &basename);
                self.messages.push(format!("Using the closest matching file: {}", out.clone().unwrap_or_default()));
            } else {
                out = hits.get(refpos - 1).map(|h| h.1.clone());
            }
        } else if count == 0 {
            self.report(Status::NoHitFound, expression);
            return None;
        }
        out
    }
}

/// `path_parse`: the name the expression stands for, read on the disk or written from the header
/// of the image. `prefs` holds the libraries of `$defdark` and friends, `dir` the directory a
/// name that is looked for is relative to.
pub fn path_parse(
    meta: Option<&Metadata>,
    seqname: Option<&str>,
    prefs: &BTreeMap<String, String>,
    expression: &str,
    mode: Mode,
    dir: &Path,
) -> Parsed {
    if !expression.contains('$') {
        return Parsed { out: Some(expression.to_string()), status: Status::Ok, messages: Vec::new() };
    }
    let mut p = Parser { meta, seqname, prefs, mode, dir, nofail: mode == Mode::WriteNofail, status: Status::Ok, messages: Vec::new() };
    let out = p.run(expression);
    Parsed { out, status: p.status, messages: p.messages }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    /// A file of the current directory as the parser writes it: `Path::join` uses the separator of
    /// the host, so the expected name is built the same way (`./x` on Unix, `.\x` on Windows).
    fn here(name: &str) -> String {
        Path::new(".").join(name).to_string_lossy().into_owned()
    }

    /// A header with the keywords a file name is usually built of.
    fn meta() -> Metadata {
        let mut m = Metadata::default();
        m.set("IMAGETYP", CardValue::Str("LIGHT Frame".to_string()), "the type of the frame");
        m.set("FILTER", CardValue::Str("Ha".to_string()), "the filter");
        m.set("EXPTIME", CardValue::Real(30.0), "the exposure");
        m.set("DATE-OBS", CardValue::Str("2024-03-11T23:30:00".to_string()), "the date");
        m.set("OBJCTRA", CardValue::Str("05 35 17".to_string()), "the right ascension");
        m.set("OBJCTDEC", CardValue::Str("-05 23 28".to_string()), "the declination");
        m
    }

    /// The name an expression stands for, in the mode of writing.
    fn write(expression: &str) -> Parsed {
        let prefs = BTreeMap::new();
        path_parse(Some(&meta()), Some("m42"), &prefs, expression, Mode::Write, Path::new("."))
    }

    #[test]
    fn a_name_without_a_dollar_is_left_alone() {
        assert_eq!(write("bias.fit").out.as_deref(), Some("bias.fit"));
        assert!(write("bias.fit").messages.is_empty());
    }

    #[test]
    fn a_keyword_becomes_its_value() {
        assert_eq!(write("$FILTER:%s$").out.as_deref(), Some("Ha"));
        assert_eq!(write("$FILTER:%s$_.fit").out.as_deref(), Some("Ha_.fit"));
        assert_eq!(write("light_$IMAGETYP:%s$.fit").out.as_deref(), Some("light_LIGHT_Frame.fit"));
    }

    #[test]
    fn a_number_keeps_the_format_it_is_given() {
        assert_eq!(write("$EXPTIME:%d$").out.as_deref(), Some("30"));
        assert_eq!(write("$EXPTIME:%05.1f$").out.as_deref(), Some("030.0"));
        assert_eq!(write("$EXPTIME:%.2f$").out.as_deref(), Some("30.00"));
        assert_eq!(write("t_$EXPTIME:%04d$s.fit").out.as_deref(), Some("t_0030s.fit"));
    }

    #[test]
    fn a_date_can_be_taken_hours_earlier() {
        assert_eq!(write("$DATE-OBS:dm12$").out.as_deref(), Some("2024-03-11"));
        assert_eq!(write("$DATE-OBS:dm24$").out.as_deref(), Some("2024-03-10"));
        assert_eq!(write("$DATE-OBS:dt$").out.as_deref(), Some("2024-03-11T23-30-00"));
    }

    #[test]
    fn the_coordinates_are_written_as_hours_and_degrees() {
        assert_eq!(write("$OBJCTRA:ra$").out.as_deref(), Some("05h35m17s"));
        assert_eq!(write("$OBJCTDEC:dec$").out.as_deref(), Some("-05d23m28s"));
        let mut m = meta();
        m.set("OBJCTRA", CardValue::Real(83.8208333), "the right ascension");
        let prefs = BTreeMap::new();
        let p = path_parse(Some(&m), None, &prefs, "$OBJCTRA:ran$", Mode::Write, Path::new("."));
        assert_eq!(p.out.as_deref(), Some("05h35m17s"));
        m.set("OBJCTDEC", CardValue::Real(-5.391111), "the declination");
        let p = path_parse(Some(&m), None, &prefs, "$OBJCTDEC:decn$", Mode::Write, Path::new("."));
        assert_eq!(p.out.as_deref(), Some("-05d23m28s"));
    }

    #[test]
    fn the_name_of_the_sequence_takes_an_underscore() {
        assert_eq!(write("$seqname$").out.as_deref(), Some("m42_"));
        let prefs = BTreeMap::new();
        let p = path_parse(Some(&meta()), Some("m42_"), &prefs, "$seqname$", Mode::Write, Path::new("."));
        assert_eq!(p.out.as_deref(), Some("m42_"));
        let p = path_parse(Some(&meta()), None, &prefs, "$seqname$", Mode::Write, Path::new("."));
        assert_eq!(p.out, None);
        assert_eq!(p.status, Status::NoSeqLoaded);
        assert_eq!(p.messages, vec!["Error code: 8 - No sequence loaded - aborting".to_string()]);
    }

    #[test]
    fn the_libraries_of_the_preferences_are_the_master_frames() {
        let mut prefs = BTreeMap::new();
        prefs.insert("gui_prepro.dark_lib".to_string(), "/home/me/dark_master.fit".to_string());
        let p = path_parse(Some(&meta()), None, &prefs, "$defdark", Mode::Write, Path::new("."));
        assert_eq!(p.out.as_deref(), Some("/home/me/dark_master.fit"));
        let p = path_parse(Some(&meta()), None, &prefs, "$defzzz", Mode::Write, Path::new("."));
        assert_eq!(p.out, None);
        assert_eq!(p.status, Status::WrongReservedKeyword);
        prefs.insert("gui_prepro.flat_lib".to_string(), String::new());
        let p = path_parse(Some(&meta()), None, &prefs, "$defflat", Mode::Write, Path::new("."));
        assert_eq!(p.out, None);
        assert_eq!(p.status, Status::LibraryNotDefined);
    }

    #[test]
    fn a_keyword_that_is_not_there_stops_the_parse() {
        let p = write("$NOPE:%s$");
        assert_eq!(p.out, None);
        assert_eq!(p.status, Status::KeyNotFound);
        assert_eq!(p.messages, vec!["Error code: 4 - Key not found: NOPE - aborting".to_string()]);
    }

    #[test]
    fn the_mode_that_never_fails_writes_the_keyword_itself() {
        let prefs = BTreeMap::new();
        let p = path_parse(Some(&meta()), None, &prefs, "$NOPE:%s$", Mode::WriteNofail, Path::new("."));
        assert_eq!(p.out.as_deref(), Some("NOPE"));
        assert_eq!(p.status, Status::KeyNotFound);
        assert_eq!(p.messages, vec!["Warning code: -4 - Key not found: NOPE - going on".to_string()]);
    }

    #[test]
    fn a_format_that_is_not_one_is_refused() {
        let p = write("$FILTER:%q$");
        assert_eq!(p.out, None);
        assert_eq!(p.status, Status::UnsupportedFormat);
        assert_eq!(p.messages, vec!["Error code: 7 - Unsupported format: %q - aborting".to_string()]);
    }

    #[test]
    fn a_header_that_is_not_there_is_refused() {
        let prefs = BTreeMap::new();
        let p = path_parse(None, None, &prefs, "$FILTER:%s$", Mode::Write, Path::new("."));
        assert_eq!(p.out, None);
        assert_eq!(p.status, Status::HeaderNull);
        assert_eq!(p.messages, vec!["Error code: 1 - Header is empty - aborting".to_string()]);
    }

    /// A directory with three masters in it, the names holding the date they were taken on.
    fn masters(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("astrot_parse_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("the directory");
        for day in ["2024-03-10", "2024-03-11", "2024-03-12"] {
            std::fs::write(d.join(format!("bias_{day}.fit")), b"x").expect("the file");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        d
    }

    #[test]
    fn the_master_of_the_frame_is_the_one_of_its_own_date() {
        let d = masters("date");
        let prefs = BTreeMap::new();
        let p = path_parse(Some(&meta()), None, &prefs, "bias_$*DATE-OBS:dm12$.fit", Mode::Read, &d);
        assert_eq!(p.out, Some(here("bias_2024-03-11.fit")));
        assert_eq!(p.status, Status::Ok);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_frame_older_than_every_master_takes_the_oldest() {
        let d = masters("older");
        let mut m = meta();
        m.set("DATE-OBS", CardValue::Str("2024-03-09T10:00:00".to_string()), "the date");
        let prefs = BTreeMap::new();
        let p = path_parse(Some(&m), None, &prefs, "bias_$*DATE-OBS:dm12$.fit", Mode::Read, &d);
        assert_eq!(p.out, Some(here("bias_2024-03-10.fit")));
        assert_eq!(p.status, Status::HitsAllNewer);
        assert!(p.messages[0].starts_with("Warning code: -11 - All hits newer than: "));
        assert_eq!(p.messages[1], format!("Using the closest matching file: {}", here("bias_2024-03-10.fit")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_star_looks_for_the_file_it_stands_for() {
        let d = masters("star");
        let prefs = BTreeMap::new();
        let p = path_parse(Some(&meta()), None, &prefs, "bias_$*FILTER:%s$.fit", Mode::Read, &d);
        assert_eq!(p.out, Some(here("bias_2024-03-12.fit")));
        assert_eq!(p.status, Status::MoreThanOneHit);
        assert_eq!(p.messages[1], format!("Using most recent matching file: {}", here("bias_2024-03-12.fit")));
        let p = path_parse(Some(&meta()), None, &prefs, "dark_$*FILTER:%s$.fit", Mode::Read, &d);
        assert_eq!(p.out, None);
        assert_eq!(p.status, Status::NoHitFound);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_star_in_the_directory_is_not_allowed() {
        let d = masters("dir");
        let prefs = BTreeMap::new();
        let p = path_parse(Some(&meta()), None, &prefs, "$*FILTER:%s$/bias.fit", Mode::Read, &d);
        assert_eq!(p.out, None);
        assert_eq!(p.status, Status::WildcardSyntax);
        let p = path_parse(Some(&meta()), None, &prefs, "b$.fit", Mode::Write, &d);
        assert_eq!(p.out.as_deref(), Some("b$.fit"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_characters_a_name_may_not_hold_become_underscores() {
        let mut m = meta();
        m.set("IMAGETYP", CardValue::Str(" light:frame/1 ".to_string()), "the type");
        let prefs = BTreeMap::new();
        let p = path_parse(Some(&m), None, &prefs, "$IMAGETYP:%s$", Mode::Write, Path::new("."));
        assert_eq!(p.out.as_deref(), Some("light_frame_1"));
    }

    #[test]
    fn the_formats_of_the_c_library_are_the_ones_of_plan() {
        let (d, f, s) = (Value::Int(-12), Value::Float(3.14159), Value::Str("Ha"));
        assert_eq!(CFormat::parse("%05d").expect("the format").apply(&Value::Int(42)).as_deref(), Some("00042"));
        assert_eq!(CFormat::parse("%5.1f").expect("the format").apply(&f).as_deref(), Some("  3.1"));
        assert_eq!(CFormat::parse("%-5d").expect("the format").apply(&Value::Int(7)).as_deref(), Some("7    "));
        assert_eq!(CFormat::parse("%+d").expect("the format").apply(&Value::Int(7)).as_deref(), Some("+7"));
        assert_eq!(CFormat::parse("%.3s").expect("the format").apply(&s).as_deref(), Some("Ha"));
        assert_eq!(CFormat::parse("%d").expect("the format").apply(&d).as_deref(), Some("-12"));
        assert_eq!(CFormat::parse("%08.2f").expect("the format").apply(&d2()).as_deref(), Some("-0003.14"));
        assert!(CFormat::parse("%z").is_none());
        assert!(CFormat::parse("no").is_none());
    }

    fn d2() -> Value<'static> {
        Value::Float(-3.14159)
    }

    #[test]
    fn the_two_patterns_of_a_date_are_read_in_a_name() {
        assert_eq!(date_of_name("bias_2024-03-11.fit", false), Some(DateTime { y: 2024, m: 3, d: 11, h: 0, min: 0, s: 0 }));
        assert_eq!(date_of_name("x_2024-03-11T01-02-03.fit", true), Some(DateTime { y: 2024, m: 3, d: 11, h: 1, min: 2, s: 3 }));
        assert_eq!(date_of_name("bias.fit", false), None);
        assert_eq!(date_of_name("bias_2024-3-11.fit", false), None);
    }

    #[test]
    fn a_date_comes_back_from_the_seconds_it_stands_for() {
        let d = DateTime::parse("2024-03-11T23:30:00").expect("the date");
        assert_eq!(d.date(), "2024-03-11");
        assert_eq!(d.datetime(), "2024-03-11T23-30-00");
        assert_eq!(d.add_hours(-24.0), DateTime::parse("2024-03-10T23:30:00").expect("the date"));
        assert_eq!(DateTime::from_secs(d.secs()), d);
        assert_eq!(DateTime::parse("2024-03-11T23-30-00"), Some(d));
        assert_eq!(DateTime::parse("not a date"), None);
    }
}
