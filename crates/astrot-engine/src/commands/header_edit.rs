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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Card, CardValue, Error, Result};
use serde_json::{Value, json};

use super::de;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// `HeaderEditorDialog`: `m_keyInput->setMaxLength(8)`, upper-cased on apply.
pub(super) fn check_key(key: &str) -> Result<String> {
    let upper = key.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return Err(Error::param("key", "no header keyword given, aborting."));
    }
    if upper.len() > 8 {
        return Err(Error::param("key", format!("the header keyword {upper} is longer than eight characters, aborting.")));
    }
    if !upper.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'-') {
        return Err(Error::param("key", format!("the header keyword {upper} has characters FITS does not allow, aborting.")));
    }
    if astrot_fits::describes_the_data(&upper) {
        return Err(Error::param(
            "key",
            format!("the header keyword {upper} describes the data of the file and cannot be edited, aborting."),
        ));
    }
    Ok(upper)
}

/// The value text of the dialog, typed the way a FITS card is: quoted strings stay strings,
/// `T`/`F` are logical, integers and reals are numbers, anything else is a string card.
fn typed_value(text: &str) -> CardValue {
    let t = text.trim();
    if t.len() >= 2 && ((t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"'))) {
        return CardValue::Str(t[1..t.len() - 1].to_string());
    }
    if t.eq_ignore_ascii_case("T") || t.eq_ignore_ascii_case("TRUE") {
        return CardValue::Logical(true);
    }
    if t.eq_ignore_ascii_case("F") || t.eq_ignore_ascii_case("FALSE") {
        return CardValue::Logical(false);
    }
    if let Ok(i) = t.parse::<i64>() {
        return CardValue::Int(i);
    }
    if let Ok(f) = t.parse::<f64>()
        && f.is_finite()
    {
        return CardValue::Real(f);
    }
    if t.is_empty() {
        return CardValue::None;
    }
    CardValue::Str(t.to_string())
}

/// `header_edit -key=<keyword> [-value=<text>] [-comment=<text>] [-delete]`.
fn parse_header_edit(args: &[String]) -> Result<Value> {
    let mut key: Option<String> = None;
    let mut value = String::new();
    let mut comment = String::new();
    let mut delete = false;
    for a in args {
        if a == "-delete" {
            delete = true;
            continue;
        }
        let Some(opt) = a.strip_prefix('-') else {
            return Err(Error::param("arguments", format!("Unexpected argument {a}, aborting.")));
        };
        let Some((k, v)) = opt.split_once('=') else {
            return Err(Error::param("arguments", format!("{a} needs a value, aborting.")));
        };
        match k {
            "key" => key = Some(v.to_string()),
            "value" => value = v.to_string(),
            "comment" => comment = v.to_string(),
            _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
        }
    }
    let key = key.ok_or_else(|| Error::param("key", "usage: header_edit -key=<keyword> [-value=<text>] [-comment=<text>] [-delete]"))?;
    if delete && (!value.is_empty() || !comment.is_empty()) {
        return Err(Error::param("arguments", "-delete takes no value or comment, aborting.".to_string()));
    }
    Ok(json!({ "key": key, "value": value, "comment": comment, "delete": delete }))
}

#[derive(serde::Deserialize)]
struct HeaderEditParams {
    key: String,
    value: String,
    comment: String,
    delete: bool,
}

fn exec_header_edit(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: HeaderEditParams = de(v)?;
    let key = check_key(&p.key)?;
    let img = e.image_mut()?;
    if p.delete {
        let before = img.meta.cards.len();
        if let Some(i) = img.meta.cards.iter().position(|c| c.key.eq_ignore_ascii_case(&key)) {
            let _ = img.meta.cards.remove(i);
        }
        if img.meta.cards.len() == before {
            return Err(Error::param("key", format!("the header has no {key} card, aborting.")));
        }
        let mut out = Outcome::msg(format!("Header card {key} deleted"));
        out.data = Some(json!({ "key": key, "action": "deleted" }));
        return Ok(out);
    }
    // The reference replaces the value and the comment of the first card with that keyword, even when
    // the new comment is empty, and appends a card when the keyword is not there.
    let mut action = "added";
    if let Some(c) = img.meta.cards.iter_mut().find(|c| c.key == key) {
        c.value = typed_value(&p.value);
        c.comment = p.comment;
        action = "updated";
    } else {
        img.meta.cards.push(Card::new(key.clone(), typed_value(&p.value), p.comment));
    }
    let mut out = Outcome::msg(format!("Header card {key} {action}"));
    out.data = Some(json!({ "key": key, "action": action }));
    Ok(out)
}

/// `header_import -from=<file>`: the cards of another image, as the Import button does.
fn parse_header_import(args: &[String]) -> Result<Value> {
    let mut from = None;
    for a in args {
        let Some(opt) = a.strip_prefix('-') else {
            return Err(Error::param("arguments", format!("Unexpected argument {a}, aborting.")));
        };
        let Some((k, v)) = opt.split_once('=') else {
            return Err(Error::param("arguments", format!("{a} needs a value, aborting.")));
        };
        match k {
            "from" => from = Some(v.to_string()),
            _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
        }
    }
    let from = from.ok_or_else(|| Error::param("from", "usage: header_import -from=<image file with the header to copy>"))?;
    Ok(json!({ "from": from }))
}

#[derive(serde::Deserialize)]
struct HeaderImportParams {
    from: String,
}

fn exec_header_import(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: HeaderImportParams = de(v)?;
    if p.from.trim().is_empty() {
        return Err(Error::param("from", "no image to import the header from, aborting."));
    }
    let source = astrot_io::load(super::io::find_input(e, &super::io::expand_home(p.from.trim()))?)?;
    let cards = source.meta.cards.clone();
    let n = cards.len();
    let img = e.image_mut()?;
    img.meta.cards = cards;
    let mut out = Outcome::msg(format!("Header imported from {}: {n} cards", p.from));
    out.data = Some(json!({ "from": p.from, "cards": n }));
    Ok(out)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "header_edit",
            aliases: &["header_set"],
            usage: "header_edit -key=<keyword> [-value=<text>] [-comment=<text>] [-delete]",
            summary: "FITS Header Editor: set or replace a header card, or delete the first card with a keyword",
            origins: &[Origin::Application],
            needs_image: true,
            records_history: false,
            parse: parse_header_edit,
            exec: exec_header_edit,
            params: &[],
        },
        CommandSpec {
            name: "header_import",
            aliases: &[],
            usage: "header_import -from=<file>",
            summary: "FITS Header Editor: replace the header cards with the ones of another image",
            origins: &[Origin::Application],
            needs_image: true,
            records_history: false,
            parse: parse_header_import,
            exec: exec_header_import,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_a_set_and_a_delete() {
        let v = parse_header_edit(&args(&["-key=object", "-value=M 31", "-comment=target"])).unwrap_or_default();
        assert_eq!(v["key"], "object");
        assert_eq!(v["value"], "M 31");
        assert_eq!(v["delete"], false);
        let d = parse_header_edit(&args(&["-key=OBJECT", "-delete"])).unwrap_or_default();
        assert_eq!(d["delete"], true);
    }

    #[test]
    fn rejects_bad_keys_and_options() {
        assert!(parse_header_edit(&args(&["-value=1"])).is_err());
        assert!(parse_header_import(&args(&[])).is_err());
        assert!(parse_header_edit(&args(&["-key=K", "-bogus=1"])).is_err());
        assert!(parse_header_edit(&args(&["-key=K", "-delete", "-value=1"])).is_err());
        assert!(check_key("TOOLONGKEY").is_err());
        assert!(check_key("BAD KEY").is_err());
        assert!(check_key("").is_err());
        assert_eq!(check_key("object").unwrap_or_default(), "OBJECT");
    }

    #[test]
    fn types_the_value_like_a_card() {
        assert_eq!(typed_value("42"), CardValue::Int(42));
        assert_eq!(typed_value("1.5"), CardValue::Real(1.5));
        assert_eq!(typed_value("T"), CardValue::Logical(true));
        assert_eq!(typed_value("M 31"), CardValue::Str("M 31".into()));
        assert_eq!(typed_value("'M 31'"), CardValue::Str("M 31".into()));
        assert_eq!(typed_value("nan"), CardValue::Str("nan".into()));
        assert_eq!(typed_value(""), CardValue::None);
    }

    #[test]
    fn sets_updates_and_deletes_in_place() {
        use astrot_core::Image;
        let mut e = Engine::new();
        let mut img = Image::new(4, 3, 1).unwrap_or_else(|_| Image::filled(1, 1, 1, 0.0).unwrap_or_else(|_| unreachable!()));
        img.meta.cards.push(Card::new("OBJECT", CardValue::Str("old".into()), "first"));
        img.meta.cards.push(Card::new("OBJECT", CardValue::Str("second".into()), "dup"));
        img.meta.cards.push(Card::new("EXPTIME", CardValue::Real(10.0), "s"));
        e.image = Some(img);
        let set = |e: &mut Engine, k: &str, v: &str, c: &str| {
            exec_header_edit(e, &serde_json::json!({"key": k, "value": v, "comment": c, "delete": false}))
        };
        // A new keyword is appended with a typed value.
        assert!(set(&mut e, "gain", "1.5", "e-/ADU").is_ok());
        let cards = &e.image().map(|i| i.meta.cards.clone()).unwrap_or_default();
        assert_eq!(cards.iter().filter(|c| c.key == "GAIN").count(), 1);
        assert_eq!(cards.last().map(|c| c.value.clone()), Some(CardValue::Real(1.5)));
        // An existing keyword updates the first card only, comment included.
        assert!(set(&mut e, "object", "M 31", "").is_ok());
        let cards = &e.image().map(|i| i.meta.cards.clone()).unwrap_or_default();
        assert_eq!(cards.iter().filter(|c| c.key == "OBJECT").count(), 2);
        assert_eq!(cards.first().map(|c| c.value.clone()), Some(CardValue::Str("M 31".into())));
        assert_eq!(cards.first().map(|c| c.comment.clone()), Some(String::new()));
        assert_eq!(cards.get(1).map(|c| c.value.clone()), Some(CardValue::Str("second".into())));
        // Delete drops the first card with the keyword and refuses a missing one.
        assert!(exec_header_edit(&mut e, &serde_json::json!({"key": "OBJECT", "value": "", "comment": "", "delete": true})).is_ok());
        let cards = &e.image().map(|i| i.meta.cards.clone()).unwrap_or_default();
        assert_eq!(cards.iter().filter(|c| c.key == "OBJECT").count(), 1);
        assert!(exec_header_edit(&mut e, &serde_json::json!({"key": "NOPE", "value": "", "comment": "", "delete": true})).is_err());
        assert!(exec_header_edit(&mut e, &serde_json::json!({"key": "", "value": "x", "comment": "", "delete": false})).is_err());
    }
}
