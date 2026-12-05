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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The frame as the reference of a command holds it. Siril keeps a FITS frame bottom up (its
//! first row is the bottom of the picture), and so does the engine; the reference of the ported
//! tools works on the picture top down: its loader turns a frame stored bottom up over, with its
//! world coordinates (`_apply_roworder_flip` + `_flip_vertical_wcs_header`). A command whose
//! result depends on where a pixel is (a scan for a box, a background mesh, a sum taken row by
//! row, noise drawn in row order) is run on the frame turned over the same way, and turned back
//! afterwards.

use astrot_core::{Card, CardValue, Image};
use serde_json::{Value, json};

/// The commands run on the frame top down (canonical names).
pub(crate) const TOP_DOWN_VIEW: &[&str] = &[
    "banding_reduction",
    "classical_denoise",
    "convo",
    "derotate",
    "focal_plane",
    "freqsep",
    "isophote",
    "larsen",
    "linear_defect",
    "planetproj",
    "psf_viewer",
    "signature_insert",
    "spot_heal",
    "star_spikes",
    "tilt_analysis",
    "whitebalance",
];

/// The parameters of those commands that hold a place on the frame. The application counts the
/// rows as the frame is held (the status bar, the canvases of the windows): the place is turned
/// over with the frame.
pub(crate) fn turn_points(canon: &str, params: &Value, h: usize) -> Option<Value> {
    let turned = |y: f64| (h as f64 - 1.0 - y).max(0.0);
    let mut p = params.clone();
    let o = p.as_object_mut()?;
    // a number of its own; `0, 0` stands for "no point"
    let mut number = |x: &str, y: &str| {
        let (px, py) = (o.get(x).and_then(Value::as_f64), o.get(y).and_then(Value::as_f64));
        if let Some(v) = py
            && (v != 0.0 || px.is_some_and(|x| x != 0.0))
        {
            let int = o.get(y).is_some_and(|n| n.is_i64() || n.is_u64());
            o.insert(y.into(), if int { json!(turned(v) as i64) } else { json!(turned(v)) });
        }
    };
    match canon {
        "derotate" | "isophote" => number("cx", "cy"),
        "spot_heal" => {
            number("x", "y");
            for key in ["target", "source"] {
                turn_text(o, key, &turned);
            }
        }
        "linear_defect" => {
            for key in ["p0", "p1", "mid"] {
                turn_text(o, key, &turned);
            }
        }
        "larsen" | "planetproj" => {
            let key = if canon == "larsen" { "center" } else { "disk" };
            match o.get_mut(key) {
                Some(Value::Array(a)) => {
                    if let Some(y) = a.get_mut(1) {
                        *y = json!(turned(y.as_f64()?));
                    }
                }
                _ => turn_text(o, key, &turned),
            }
        }
        _ => return None,
    }
    Some(p)
}

/// A place given as the text `x,y` (more values may follow).
fn turn_text(o: &mut serde_json::Map<String, Value>, key: &str, turned: &dyn Fn(f64) -> f64) {
    let Some(text) = o.get(key).and_then(Value::as_str) else { return };
    let mut parts: Vec<String> = text.split(',').map(|s| s.trim().to_string()).collect();
    if let Some(y) = parts.get(1).and_then(|s| s.parse::<f64>().ok()) {
        parts[1] = format!("{}", turned(y));
        let joined = parts.join(",");
        o.insert(key.into(), Value::String(joined));
    }
}

/// What `enter` changed in the header: each card with its value before and the value it set.
pub(crate) struct View {
    cards: Vec<(String, CardValue, CardValue)>,
    mask_width: usize,
}

fn real(v: &CardValue) -> Option<f64> {
    v.as_f64()
}

fn negated(v: &CardValue) -> Option<CardValue> {
    match v {
        CardValue::Int(i) => Some(CardValue::Int(-i)),
        CardValue::Real(r) => Some(CardValue::Real(-r)),
        _ => None,
    }
}

/// The value `_flip_vertical_wcs_header` gives a card of a frame `h` rows high, or `None` when
/// it leaves the card alone.
fn flipped(cards: &[Card], card: &Card, h: usize) -> Option<CardValue> {
    let has = |k: &str| cards.iter().any(|c| c.key == k);
    let key = card.key.as_str();
    if key == "CRPIX2" {
        return real(&card.value).map(|v| CardValue::Real((h as f64 + 1.0) - v));
    }
    let has_cd = ["CD1_1", "CD1_2", "CD2_1", "CD2_2"].iter().any(|k| has(k));
    let has_pc = ["PC1_1", "PC1_2", "PC2_1", "PC2_2"].iter().any(|k| has(k));
    if matches!(key, "CD1_2" | "CD2_2" | "PC1_2" | "PC2_2") {
        return negated(&card.value);
    }
    if key == "CDELT2" && !has_cd && !has_pc {
        return negated(&card.value);
    }
    // SIP: the parity of the power of v flips A and AP; B and BP are negated as well, each set
    // only when its `_ORDER` card is there
    for (prefix, negate) in [("A_", false), ("AP_", false), ("B_", true), ("BP_", true)] {
        let Some(rest) = key.strip_prefix(prefix) else { continue };
        if rest == "ORDER" || !has(&format!("{prefix}ORDER")) {
            return None;
        }
        let mut parts = rest.split('_');
        let (Some(_i), Some(j), None) = (parts.next(), parts.next(), parts.next()) else { return None };
        let Ok(j) = j.parse::<u32>() else { return None };
        let v = real(&card.value)?;
        let v = if j % 2 == 1 { -v } else { v };
        return Some(CardValue::Real(if negate { -v } else { v }));
    }
    None
}

fn flip_mask(mask: &mut [f32], w: usize) {
    if w == 0 {
        return;
    }
    let h = mask.len() / w;
    for y in 0..h / 2 {
        let (top, bottom) = mask.split_at_mut((h - 1 - y) * w);
        top[y * w..y * w + w].swap_with_slice(&mut bottom[..w]);
    }
}

/// The commands of [`TOP_DOWN_VIEW`] that draw something with an up and a down (a signature, the
/// spikes): they run turned over whenever the application shows the frame with its first row
/// at the bottom, so what they draw stands upright on the screen.
pub(crate) const DISPLAY_BOUND: &[&str] = &["signature_insert", "star_spikes"];

/// Whether a command of [`TOP_DOWN_VIEW`] runs on the frame turned over: the drawing ones as the
/// frame is shown, the others as the reference holds it ([`reference_flips`]).
pub(crate) fn runs_turned(canon: &str, img: &Image) -> bool {
    !img.meta.display_top_down && (DISPLAY_BOUND.contains(&canon) || reference_flips(img))
}

/// Whether the reference turns the frame over when it loads it (`_apply_roworder_flip` of
/// `legacy/image_manager.py`): `ROWORDER = BOTTOM-UP`, or no `ROWORDER` and a file written by
/// Siril or IRIS (`PROGRAM`, `CREATOR`, `SWCREATE`). A frame tagged `TOP-DOWN`, or untagged from
/// another writer, is used as it is stored.
pub(crate) fn reference_flips(img: &Image) -> bool {
    match img.meta.get_str("ROWORDER").map(|s| s.trim().to_ascii_uppercase()) {
        Some(order) if !order.is_empty() => order == "BOTTOM-UP",
        _ => ["PROGRAM", "CREATOR", "SWCREATE"].iter().any(|k| {
            img.meta.get_str(k).is_some_and(|v| {
                let v = v.trim().to_ascii_uppercase();
                v.starts_with("SIRIL") || v.starts_with("IRIS")
            })
        }),
    }
}

/// Turns a frame held bottom up over, with its world coordinates and its mask.
pub(crate) fn enter(img: &mut Image, mask: Option<&mut Vec<f32>>) -> View {
    let h = img.height();
    let snapshot = img.meta.cards.clone();
    let mut changed = Vec::new();
    for card in &mut img.meta.cards {
        if let Some(v) = flipped(&snapshot, card, h) {
            changed.push((card.key.clone(), card.value.clone(), v.clone()));
            card.value = v;
        }
    }
    astrot_ops::mirror_x(img);
    img.meta.display_top_down = true;
    let mask_width = img.width();
    if let Some(m) = mask {
        flip_mask(m, mask_width);
    }
    View { cards: changed, mask_width }
}

/// Turns the result back: the rows, and every card `enter` set and the command left as it was
/// gets its value back; a card the command rewrote is turned like the others.
pub(crate) fn leave(img: &mut Image, mask: Option<&mut Vec<f32>>, view: View) {
    let h = img.height();
    let snapshot = img.meta.cards.clone();
    for card in &mut img.meta.cards {
        if let Some((_, before, set)) = view.cards.iter().find(|(k, ..)| *k == card.key)
            && card.value == *set
        {
            card.value = before.clone();
        } else if let Some(v) = flipped(&snapshot, card, h) {
            card.value = v;
        }
    }
    astrot_ops::mirror_x(img);
    img.meta.display_top_down = false;
    if let Some(m) = mask {
        flip_mask(m, view.mask_width);
    }
}

/// Converts a top-down image produced by a command back to the orientation and
/// WCS convention of its source image.
pub(crate) fn like_source(e: &crate::Engine, img: &Image) -> Image {
    let mut out = img.clone();
    if !e.turned {
        return out;
    }
    let h = out.height();
    let snapshot = out.meta.cards.clone();
    for card in &mut out.meta.cards {
        if let Some(v) = flipped(&snapshot, card, h) {
            card.value = v;
        }
    }
    astrot_ops::mirror_x(&mut out);
    out.meta.display_top_down = false;
    out
}

/// Saves a frame a command made, in the order the rows of its source are held.
pub(crate) fn save_like_source(e: &crate::Engine, name: &str, img: &Image) -> astrot_core::Result<()> {
    let options = astrot_io::SaveOptions::default();
    if !e.turned {
        return astrot_io::save(e.resolve(name), img, &options);
    }
    let out = like_source(e, img);
    astrot_io::save(e.resolve(name), &out, &options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_turn_over_with_the_frame() {
        let turn = |c: &str, v: Value| turn_points(c, &v, 100).expect("points");
        assert_eq!(turn("derotate", json!({ "cx": 10.0, "cy": 20.0 }))["cy"], json!(79.0));
        assert_eq!(turn("isophote", json!({ "cx": 0.0, "cy": 0.0 }))["cy"], json!(0.0));
        assert_eq!(turn("spot_heal", json!({ "x": 3, "y": 9 }))["y"], json!(90));
        assert_eq!(turn("linear_defect", json!({ "p0": "1,2", "p1": "3,99", "mid": "" }))["p1"], json!("3,0"));
        assert_eq!(turn("larsen", json!({ "center": [5.0, 1.0] }))["center"], json!([5.0, 98.0]));
        assert_eq!(turn("larsen", json!({ "center": null }))["center"], Value::Null);
        assert!(turn_points("freqsep", &json!({}), 100).is_none());
    }

    #[test]
    fn the_round_trip_gives_the_frame_and_its_header_back() {
        let mut img = Image::from_planar(3, 4, 1, (0..12).map(|v| v as f32).collect()).expect("the frame");
        for (k, v) in [
            ("CRPIX2", 2.25),
            ("CD1_2", 1e-4),
            ("CD2_2", 2e-4),
            ("CD1_1", 3e-4),
            ("A_ORDER", 2.0),
            ("A_1_1", 5e-6),
            ("A_2_0", 7e-6),
            ("B_ORDER", 2.0),
            ("B_0_2", -3e-6),
        ] {
            img.meta.cards.push(Card::new(k, CardValue::Real(v), ""));
        }
        let before = img.clone();
        let mut mask = vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0];
        let view = enter(&mut img, Some(&mut mask));
        assert_eq!(&img.data()[..3], &[9.0, 10.0, 11.0], "the bottom row of the store is the top of the picture");
        let get = |img: &Image, k: &str| img.meta.cards.iter().find(|c| c.key == k).and_then(|c| c.value.as_f64());
        assert_eq!(get(&img, "CRPIX2"), Some(5.0 - 2.25));
        assert_eq!(get(&img, "CD2_2"), Some(-2e-4));
        assert_eq!(get(&img, "CD1_1"), Some(3e-4));
        assert_eq!(get(&img, "A_1_1"), Some(-5e-6));
        assert_eq!(get(&img, "A_2_0"), Some(7e-6));
        assert_eq!(get(&img, "B_0_2"), Some(3e-6));
        assert_eq!(&mask[..3], &[9.0, 10.0, 11.0]);
        leave(&mut img, Some(&mut mask), view);
        assert_eq!(img.data(), before.data());
        assert_eq!(img.meta.cards, before.meta.cards);
        assert!(!img.meta.display_top_down);
        assert_eq!(mask[0], 0.0);
    }
}
