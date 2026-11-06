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
//
// This file reproduces the behaviour of NumPy, SciPy and Astropy (hosted at
// https://numpy.org, https://scipy.org, https://www.astropy.org), which are
// licensed under BSD-3-Clause.  Original copyright their respective authors.
// -----------------------------------------------------------------------------

use astrot_core::{Card, CardValue};

fn commentary(key: &str) -> bool {
    matches!(key, "COMMENT" | "HISTORY" | "")
}

/// Parse one 80-character card. Returns `None` for blank padding cards.
pub fn parse_card(text: &str) -> Option<Card> {
    let text: String = text.chars().take(80).collect();
    if text.trim().is_empty() {
        return None;
    }
    // ESO HIERARCH convention: "HIERARCH LONG KEY NAME = value / comment"
    if let Some(rest) = text.strip_prefix("HIERARCH ") {
        let eq = rest.find('=')?;
        let key = rest[..eq].trim().to_string();
        let (value, comment) = parse_value_field(&rest[eq + 1..]);
        return Some(Card { key, value, comment });
    }
    let key: String = text.chars().take(8).collect::<String>().trim_end().to_ascii_uppercase();
    let rest: String = text.chars().skip(8).collect();
    if key == "CONTINUE" {
        let (value, comment) = parse_value_field(&rest);
        return Some(Card { key, value, comment });
    }
    if commentary(&key) || !rest.starts_with("= ") && !rest.starts_with("=") {
        return Some(Card { key, value: CardValue::None, comment: rest.trim_end().to_string() });
    }
    let field: String = rest.chars().skip(1).collect();
    let (value, comment) = parse_value_field(&field);
    Some(Card { key, value, comment })
}

/// cfitsio `ffpsvc`: the value string of a raw header record as `fits_read_keyword` returns
/// it (quoted strings keep their quotes and inner spacing, other values are the token up to a
/// blank or `/`; empty for records without a value).
pub fn record_value_string(card: &str) -> String {
    let card: Vec<u8> = card.bytes().take(80).collect();
    let len = card.len();
    let starts = |p: &str| card.len() >= p.len() && &card[..p.len()] == p.as_bytes();
    let valpos = if starts("HIERARCH ") {
        match card.iter().position(|&b| b == b'=') {
            Some(p) => p + 1,
            None => return String::new(),
        }
    } else if len < 9 || starts("COMMENT ") || starts("HISTORY ") || starts("END     ") || starts("CONTINUE") || starts("        ") {
        return String::new();
    } else if &card[8..10] == b"= " {
        10
    } else {
        match card.iter().position(|&b| b == b'=') {
            Some(p) => p + 1,
            None => return String::new(),
        }
    };
    let mut ii = valpos + card[valpos..].iter().take_while(|&&b| b == b' ').count();
    if ii >= len {
        return String::new();
    }
    let mut value = Vec::new();
    match card[ii] {
        b'/' => {}
        b'\'' => {
            value.push(b'\'');
            ii += 1;
            let mut closed = false;
            while ii < len {
                if card[ii] == b'\'' {
                    if ii + 1 < len && card[ii + 1] == b'\'' {
                        value.push(b'\'');
                        ii += 1;
                    } else {
                        value.push(b'\'');
                        closed = true;
                        break;
                    }
                }
                value.push(card[ii]);
                ii += 1;
            }
            if !closed {
                value.truncate(69);
                value.push(b'\'');
            }
        }
        b'(' => {
            if let Some(n) = card[ii..].iter().position(|&b| b == b')') {
                value.extend_from_slice(&card[ii..ii + n + 1]);
            }
        }
        _ => {
            let n = card[ii..].iter().take_while(|&&b| b != b' ' && b != b'/').count();
            value.extend_from_slice(&card[ii..ii + n]);
        }
    }
    String::from_utf8_lossy(&value).into_owned()
}

/// Parse `value [/ comment]`.
fn parse_value_field(field: &str) -> (CardValue, String) {
    let trimmed = field.trim_start();
    if let Some(body) = trimmed.strip_prefix('\'') {
        let mut s = String::new();
        let mut chars = body.chars().peekable();
        let mut closed = false;
        while let Some(c) = chars.next() {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    s.push('\'');
                    chars.next();
                } else {
                    closed = true;
                    break;
                }
            } else {
                s.push(c);
            }
        }
        let rest: String = if closed { chars.collect() } else { String::new() };
        let comment = rest.split_once('/').map(|(_, c)| c.trim().to_string()).unwrap_or_default();
        return (CardValue::Str(s.trim_end().to_string()), comment);
    }
    let (v, comment) = match trimmed.split_once('/') {
        Some((v, c)) => (v.trim(), c.trim().to_string()),
        None => (trimmed.trim(), String::new()),
    };
    let value = if v.is_empty() {
        CardValue::None
    } else if v == "T" {
        CardValue::Logical(true)
    } else if v == "F" {
        CardValue::Logical(false)
    } else if let Ok(i) = v.parse::<i64>() {
        CardValue::Int(i)
    } else if let Ok(f) = v.replace(['D', 'd'], "E").parse::<f64>() {
        CardValue::Real(f)
    } else {
        CardValue::Str(v.to_string())
    };
    (value, comment)
}

/// Merge `CONTINUE` cards into the preceding long-string card.
pub(crate) fn push_with_continue(cards: &mut Vec<Card>, card: Card) {
    if card.key == "CONTINUE" {
        if let (Some(last), CardValue::Str(more)) = (cards.last_mut(), &card.value) {
            if let CardValue::Str(s) = &mut last.value {
                if let Some(stripped) = s.strip_suffix('&') {
                    *s = format!("{stripped}{more}");
                    if !card.comment.is_empty() {
                        last.comment = card.comment.clone();
                    }
                    return;
                }
            }
        }
    }
    cards.push(card);
}

/// FITS fixed-format real: always contains `.` or `E`, uppercase exponent.
/// FITS-003: cfitsio `ffd2e(value, -15, ...)`, the formatting of `fits_update_key(TDOUBLE)` that the engine
/// uses: `%.15G` (`%.15E` beyond 1E99), `%.1E` when the exponent form has no decimal point,
/// a trailing `.` when the value has neither point nor exponent.
fn format_real(v: f64) -> String {
    use astrot_core::cfmt::{fmt_e_card, fmt_g_prec};
    let a = v.abs();
    let mut s =
        if v != 0.0 && !(1.0e-99..=1.0e99).contains(&a) { fmt_e_card(v, 15).to_uppercase() } else { fmt_g_prec(v, 15).to_uppercase() };
    if !s.contains('.') && s.contains('E') {
        return fmt_e_card(v, 1).to_uppercase();
    }
    if !s.contains('.') && !s.contains('E') && !s.contains('N') {
        s.push('.');
    }
    s
}

fn pad80(mut s: String) -> String {
    if s.len() > 80 {
        let mut cut = 80;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
    }
    format!("{s:<80}")
}

/// Header text is printable ASCII: control characters become spaces, as cfitsio `ffprec`
/// silently does (the engine writes some HISTORY lines ending with a newline), and other
/// non-ASCII characters become `?`.
fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_control() {
                ' '
            } else if c.is_ascii() {
                c
            } else {
                '?'
            }
        })
        .collect()
}

/// Format a card as one or more 80-character lines.
pub fn format_card(card: &Card) -> Vec<String> {
    let key = ascii(&card.key.to_ascii_uppercase());
    let comment = ascii(&card.comment);
    if matches!(card.value, CardValue::None) {
        // Commentary card: wrap long text over several cards.
        let text: Vec<char> = comment.chars().collect();
        if text.is_empty() {
            return vec![pad80(format!("{key:<8}"))];
        }
        return text.chunks(72).map(|ch| pad80(format!("{key:<8}{}", ch.iter().collect::<String>()))).collect();
    }
    let prefix = if key.len() > 8 { format!("HIERARCH {key} = ") } else { format!("{key:<8}= ") };
    let value = match &card.value {
        CardValue::Logical(b) => format!("{:>20}", if *b { "T" } else { "F" }),
        CardValue::Int(i) => format!("{i:>20}"),
        CardValue::Real(f) if f.is_finite() => format!("{:>20}", format_real(*f)),
        CardValue::Real(f) => format!("'{f}'"),
        CardValue::Str(s) => {
            let esc = ascii(s).replace('\'', "''");
            let room = 80usize.saturating_sub(prefix.len()).saturating_sub(2);
            if esc.len() <= room {
                format!("'{esc:<8}'")
            } else {
                return format_long_string(&prefix, &esc, &comment);
            }
        }
        CardValue::None => String::new(),
    };
    let mut line = format!("{prefix}{value}");
    if matches!(card.value, CardValue::Str(_)) && line.len() < 30 {
        // cfitsio `ffmkky` (and astropy) left-justify strings and pad the card to column 30
        // before the comment; astropy re-serialises CHECKSUM this way when verifying it.
        line = format!("{line:<30}");
    }
    if !comment.is_empty() && line.len() + 3 < 80 {
        line.push_str(" / ");
        line.push_str(&comment);
    }
    vec![pad80(line)]
}

/// Split an escaped string over CONTINUE cards (each fragment ends with `&`).
fn format_long_string(prefix: &str, esc: &str, comment: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = esc.chars().collect();
    let first_room = 80usize.saturating_sub(prefix.len()).saturating_sub(3).max(1);
    let cont_room = 80 - 10 - 3; // "CONTINUE  '" + "&'"
    let mut pos = 0usize;
    let mut first = true;
    while pos < chars.len() {
        let room = if first { first_room } else { cont_room };
        let mut end = (pos + room).min(chars.len());
        // never split an escaped quote pair
        if end < chars.len() && end > pos + 1 && chars[end - 1] == '\'' && chars[end] == '\'' {
            end -= 1;
        }
        let frag: String = chars[pos..end].iter().collect();
        let last = end >= chars.len();
        let body = if last { format!("'{frag}'") } else { format!("'{frag}&'") };
        let line = if first { format!("{prefix}{body}") } else { format!("CONTINUE  {body}") };
        let line = if last && !comment.is_empty() && line.len() + 3 < 80 { format!("{line} / {comment}") } else { line };
        out.push(pad80(line));
        pos = end;
        first = false;
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_padded_to_column_30_like_cfitsio() {
        let c = Card::new("DATASUM", CardValue::Str("3585102557".into()), "data unit checksum");
        assert_eq!(format_card(&c)[0].trim_end(), "DATASUM = '3585102557'         / data unit checksum");
        let c = Card::new("OBJECT", CardValue::Str("M31".into()), "");
        assert_eq!(format_card(&c)[0].trim_end(), "OBJECT  = 'M31     '");
    }

    #[test]
    fn parses_common_cards() {
        let c = parse_card("EXPTIME =                300.0 / [s] Exposure time").unwrap();
        assert_eq!((c.key.as_str(), c.value.as_f64(), c.comment.as_str()), ("EXPTIME", Some(300.0), "[s] Exposure time"));
        let c = parse_card("OBJECT  = 'M 42 / Orion'          / target").unwrap();
        assert_eq!(c.value.as_str(), Some("M 42 / Orion"));
        assert_eq!(c.comment, "target");
        let c = parse_card("BAYERPAT= 'RGGB    '").unwrap();
        assert_eq!(c.value.as_str(), Some("RGGB"));
        let c = parse_card("SIMPLE  =                    T").unwrap();
        assert_eq!(c.value, CardValue::Logical(true));
        let c = parse_card("CDELT1  =       -2.7777778D-04").unwrap();
        assert!((c.value.as_f64().unwrap() + 2.7777778e-4).abs() < 1e-12);
        let c = parse_card("HISTORY Calibrated with master dark").unwrap();
        assert_eq!(c.comment, "Calibrated with master dark");
        let c = parse_card("HIERARCH ESO DET TEMP = -10.5 / detector").unwrap();
        assert_eq!(c.key, "ESO DET TEMP");
        assert!(parse_card(&" ".repeat(80)).is_none());
    }

    #[test]
    fn format_parse_roundtrip_including_long_strings() {
        let long = "x".repeat(150) + "'quoted'" + &"y".repeat(40);
        for card in [
            Card::new("EXPTIME", CardValue::Real(1e-7), "tiny"),
            Card::new("GAIN", CardValue::Int(-120), ""),
            Card::new("FOCRATIO", CardValue::Real(5.0), ""),
            Card::new("NOTE", CardValue::Str(long.clone()), "long"),
            Card::new("SWCREATE", CardValue::Str("AstroT 'rs'".into()), ""),
        ] {
            let lines = format_card(&card);
            assert!(lines.iter().all(|l| l.len() == 80));
            let mut cards = Vec::new();
            for l in &lines {
                if let Some(c) = parse_card(l) {
                    push_with_continue(&mut cards, c);
                }
            }
            assert_eq!(cards.len(), 1, "{lines:?}");
            assert_eq!(cards[0].value, card.value, "{lines:?}");
        }
        // cfitsio ffd2e(-15), as the engine writes double keywords
        assert_eq!(format_real(30.0), "30.");
        assert_eq!(format_real(1.5e20), "1.5E+20");
        assert_eq!(format_real(3.76 / 1.5), "2.50666666666667");
        assert_eq!(format_real(1e-7), "1.0E-07");
        assert_eq!(format_real(-0.25), "-0.25");
    }
}
