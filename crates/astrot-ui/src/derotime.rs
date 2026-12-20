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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera).
// -----------------------------------------------------------------------------

//! The rotation of the Planet Derotation window from the times of two frames: the planet turns
//! by 360 degrees in one rotation period, so the time between the frame and a reference frame
//! gives the longitude shift.

use egui::{Color32, RichText};
use serde_json::{Value, json};

use crate::app::AstroTApp;
use crate::qt;

/// The planets and their systems of longitude, with their rotation periods in seconds.
pub(crate) const PLANETS: [(&str, f64); 5] = [
    // 9 h 50 min 30.0034 s
    ("Jupiter, System I (equator)", 35_430.003_4),
    // 9 h 55 min 40.6322 s
    ("Jupiter, System II (temperate belts)", 35_740.632_2),
    // 9 h 55 min 29.711 s
    ("Jupiter, System III (radio)", 35_729.711),
    // 10 h 39 min 22.4 s
    ("Saturn, System III", 38_362.4),
    // 24 h 37 min 22.663 s
    ("Mars", 88_642.663),
];

/// The time of a frame in seconds from 1970: `DATE-AVG` (the middle of the exposure) when it is
/// given, `DATE-OBS` otherwise.
pub(crate) fn frame_time(meta: &astrot_core::Metadata) -> Option<f64> {
    ["DATE-AVG", "DATE-OBS"].iter().find_map(|k| meta.get_str(k).and_then(parse_time))
}

/// A FITS date and time (`2024-03-01T21:14:05.250`, with or without `Z`).
pub(crate) fn parse_time(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches('Z');
    let dt = chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    let utc = dt.and_utc();
    Some(utc.timestamp() as f64 + f64::from(utc.timestamp_subsec_nanos()) * 1e-9)
}

/// How many degrees the planet of `period` seconds turned in `seconds`, brought to -180..180.
pub(crate) fn rotation_deg(seconds: f64, period: f64) -> f64 {
    let turned = 360.0 * seconds / period;
    (turned + 180.0).rem_euclid(360.0) - 180.0
}

impl AstroTApp {
    /// The box of the Planet Derotation window that fills the rotation from the times of the frame
    /// and of a reference frame. True when it changed the values.
    pub(crate) fn derotate_times_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &mut Value) -> bool {
        let mut changed = false;
        let planets: Vec<(String, String)> = PLANETS.iter().enumerate().map(|(i, (n, _))| (i.to_string(), (*n).to_string())).collect();
        let docs: Vec<(String, String)> = self
            .session
            .docs
            .iter()
            .filter(|d| Some(d.id) != target)
            .map(|d| (d.id.to_string(), d.title.trim_end_matches('*').to_string()))
            .collect();
        let mut planet = values.get("_planet").and_then(Value::as_u64).unwrap_or(1).min(PLANETS.len() as u64 - 1).to_string();
        let mut reference = values.get("_reference").and_then(Value::as_u64).map(|d| d.to_string()).unwrap_or_default();
        if !docs.iter().any(|(d, _)| *d == reference) {
            reference = docs.first().map(|(d, _)| d.clone()).unwrap_or_default();
        }
        let mut compute = false;
        qt::group(ui, crate::l10n::t("Rotation from the times of the frames"), |ui| {
            qt::row(ui, |ui| qt::label(ui, "Planet:"));
            if qt::combo(ui, ("derotate.planet", id), &mut planet, &planets, 300.0) {
                changed = true;
            }
            qt::row(ui, |ui| qt::label(ui, "Reference image:"));
            if docs.is_empty() {
                ui.label(RichText::new(crate::l10n::t("Open the image whose face the frame must show.")).color(Color32::WHITE));
            } else if qt::combo(ui, ("derotate.reference", id), &mut reference, &docs, 300.0) {
                changed = true;
            }
            let r =
                ui.add_enabled(!docs.is_empty() && target.is_some(), egui::Button::new(crate::l10n::t("Compute Rotation"))).on_hover_text(
                    crate::l10n::t("Reads DATE-AVG, or DATE-OBS, of the two images and sets the rotation the planet made between them"),
                );
            self.note_rect(&format!("window.{id}.compute_rotation"), r.rect);
            compute = r.clicked();
            if let Some(note) = values.get("_rotation_note").and_then(Value::as_array) {
                let args: Vec<String> = note.iter().filter_map(Value::as_str).map(str::to_string).collect();
                if let Some((text, rest)) = args.split_first() {
                    let mut line = crate::l10n::t(text).to_string();
                    for (i, a) in rest.iter().enumerate().rev() {
                        line = line.replace(&format!("%{}", i + 1), a);
                    }
                    let error = values.get("_rotation_error").and_then(Value::as_bool).unwrap_or(false);
                    ui.label(RichText::new(line).color(if error { qt::HIGHLIGHT } else { Color32::WHITE }));
                }
            }
        });
        values["_planet"] = json!(planet.parse::<u64>().unwrap_or(1));
        if let Ok(r) = reference.parse::<u64>() {
            values["_reference"] = json!(r);
        }
        if compute {
            let time_of = |d: Option<u64>| {
                d.and_then(|d| self.session.doc(d)).map(|d| (d.title.trim_end_matches('*').to_string(), frame_time(&d.image.meta)))
            };
            let frame = time_of(target);
            let refr = time_of(reference.parse().ok());
            let (note, error): (Vec<String>, bool) = match (frame, refr) {
                (Some((_, Some(t))), Some((_, Some(t0)))) => {
                    let period = PLANETS[planet.parse::<usize>().unwrap_or(1).min(PLANETS.len() - 1)].1;
                    let deg = rotation_deg(t - t0, period);
                    values["dlon"] = json!((deg * 100.0).round() / 100.0);
                    let minutes = format!("{:.2}", (t - t0) / 60.0);
                    (
                        vec!["The frame is %1 min after the reference: the planet turned %2 degrees.".into(), minutes, format!("{deg:.2}")],
                        false,
                    )
                }
                (Some((name, None)), _) | (_, Some((name, None))) => (vec!["%1 has no DATE-OBS in its header.".into(), name], true),
                _ => (vec!["Choose the image and the reference image.".into()], true),
            };
            values["_rotation_note"] = json!(note);
            values["_rotation_error"] = json!(error);
            changed = true;
        }
        ui.add_space(4.0);
        changed
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_full_period_is_a_full_turn_and_ten_minutes_of_jupiter_are_six_degrees() {
        assert!(rotation_deg(PLANETS[1].1, PLANETS[1].1).abs() < 1e-9);
        // System II: 870.27 degrees a day, 6.04 degrees in ten minutes
        let d = rotation_deg(600.0, PLANETS[1].1);
        assert!((d - 6.0436).abs() < 1e-3, "{d}");
        // an earlier frame turns the other way, and the result stays within -180..180
        assert!((rotation_deg(-600.0, PLANETS[1].1) + d).abs() < 1e-9);
        assert!((rotation_deg(PLANETS[4].1 * 0.75, PLANETS[4].1) + 90.0).abs() < 1e-9);
    }

    #[test]
    fn the_time_of_a_frame_prefers_the_middle_of_the_exposure() {
        let a = parse_time("2024-03-01T21:14:05.250").unwrap();
        let b = parse_time("2024-03-01T21:24:05.250Z").unwrap();
        assert!((b - a - 600.0).abs() < 1e-6);
        assert!(parse_time("2024-03-01").is_none());
        let mut meta = astrot_core::Metadata::default();
        meta.cards.push(astrot_core::Card::new("DATE-OBS", astrot_core::CardValue::Str("2024-03-01T21:14:05".into()), ""));
        assert_eq!(frame_time(&meta), parse_time("2024-03-01T21:14:05"));
        meta.cards.push(astrot_core::Card::new("DATE-AVG", astrot_core::CardValue::Str("2024-03-01T21:16:05".into()), ""));
        assert_eq!(frame_time(&meta), parse_time("2024-03-01T21:16:05"));
    }
}
