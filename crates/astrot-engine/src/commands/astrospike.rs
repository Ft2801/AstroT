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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use astrot_ops::spikes::SpikeConfig;
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// One point of the canvas (`-add_star=x,y` or `-erase_star=x,y`).
fn parse_point(v: &str, key: &str) -> Result<[f32; 2]> {
    let (x, y) = v.split_once(',').ok_or_else(|| Error::param(key, format!("{key} needs x,y pixels, aborting.")))?;
    Ok([words::num(x, key)? as f32, words::num(y, key)? as f32])
}

/// The points of the canvas of the dialog: the stars placed by hand and the ones brushed away,
/// with the radius of a hand-placed star and the radius of the eraser.
#[derive(Debug, Clone, Copy)]
struct SpikeEdits {
    star_size: f32,
    erase_radius: f32,
}

impl Default for SpikeEdits {
    fn default() -> Self {
        // AstroSpikeDialog: the "Size" spin box starts at 4 and the "Erase" one at 20.
        Self { star_size: 4.0, erase_radius: 20.0 }
    }
}

/// The `[x, y]` pairs of a canvas list (`add_stars` / `erase_stars`), in image pixels.
fn point_list(v: &Value, key: &str) -> Result<Vec<[f32; 2]>> {
    let mut out = Vec::new();
    let Some(list) = v.get(key) else { return Ok(out) };
    let Some(items) = list.as_array() else { return Ok(out) };
    for item in items {
        let pair = match item {
            Value::Array(a) if a.len() >= 2 => {
                let x = a[0].as_f64().ok_or_else(|| Error::param(key, format!("{key} needs x,y pixels, aborting.")))?;
                let y = a[1].as_f64().ok_or_else(|| Error::param(key, format!("{key} needs x,y pixels, aborting.")))?;
                [x as f32, y as f32]
            }
            Value::Object(_) => {
                let get = |k: &str| item.get(k).and_then(Value::as_f64);
                let (x, y) = (get("x"), get("y"));
                match (x, y) {
                    (Some(x), Some(y)) => [x as f32, y as f32],
                    _ => return Err(Error::param(key, format!("{key} needs x,y pixels, aborting."))),
                }
            }
            _ => return Err(Error::param(key, format!("{key} needs x,y pixels, aborting."))),
        };
        out.push(pair);
    }
    Ok(out)
}

/// `-key=value` options of the dialog; unknown keys are rejected.
fn parse_astrospike(args: &[String]) -> Result<Value> {
    let mut p = SpikeConfig::default();
    let mut edits = SpikeEdits::default();
    let mut add: Vec<[f32; 2]> = Vec::new();
    let mut erase: Vec<[f32; 2]> = Vec::new();
    for a in args {
        let Some(opt) = a.strip_prefix('-') else {
            return Err(Error::param("arguments", format!("Unexpected argument {a}, aborting.")));
        };
        let (key, val) = opt.split_once('=').ok_or_else(|| Error::param("arguments", format!("{a} needs a value, aborting.")))?;
        let fin = |v: f64| -> Result<f32> {
            if !v.is_finite() {
                return Err(Error::param(key, format!("{key} must be a finite number, aborting.")));
            }
            Ok(v as f32)
        };
        match key {
            "threshold" => p.threshold = fin(words::num(val, key)?)?,
            "star_amount" => p.star_amount = fin(words::num(val, key)?)?,
            "min_star_size" => p.min_star_size = fin(words::num(val, key)?)?,
            "max_star_size" => p.max_star_size = fin(words::num(val, key)?)?,
            "quantity" => p.quantity = fin(words::num(val, key)?)?,
            "length" => p.length = fin(words::num(val, key)?)?,
            "global_scale" => p.global_scale = fin(words::num(val, key)?)?,
            "angle" => p.angle = fin(words::num(val, key)?)?,
            "intensity" => p.intensity = fin(words::num(val, key)?)?,
            "spike_width" => p.spike_width = fin(words::num(val, key)?)?,
            "color_saturation" => p.color_saturation = fin(words::num(val, key)?)?,
            "hue_shift" => p.hue_shift = fin(words::num(val, key)?)?,
            "secondary_intensity" => p.secondary_intensity = fin(words::num(val, key)?)?,
            "secondary_length" => p.secondary_length = fin(words::num(val, key)?)?,
            "secondary_offset" => p.secondary_offset = fin(words::num(val, key)?)?,
            "soft_flare_intensity" => p.soft_flare_intensity = fin(words::num(val, key)?)?,
            "soft_flare_size" => p.soft_flare_size = fin(words::num(val, key)?)?,
            "halo" => p.enable_halo = words::boolean(val, key)?,
            "halo_intensity" => p.halo_intensity = fin(words::num(val, key)?)?,
            "halo_scale" => p.halo_scale = fin(words::num(val, key)?)?,
            "halo_width" => p.halo_width = fin(words::num(val, key)?)?,
            "halo_blur" => p.halo_blur = fin(words::num(val, key)?)?,
            "halo_saturation" => p.halo_saturation = fin(words::num(val, key)?)?,
            "rainbow" => p.enable_rainbow = words::boolean(val, key)?,
            "rainbow_spikes" => p.rainbow_spikes = words::boolean(val, key)?,
            "rainbow_intensity" => p.rainbow_intensity = fin(words::num(val, key)?)?,
            "rainbow_frequency" => p.rainbow_frequency = fin(words::num(val, key)?)?,
            "rainbow_length" => p.rainbow_length = fin(words::num(val, key)?)?,
            "star_size" => edits.star_size = fin(words::num(val, key)?)?,
            "erase_radius" => edits.erase_radius = fin(words::num(val, key)?)?,
            "add_star" => add.push(parse_point(val, key)?),
            "erase_star" => erase.push(parse_point(val, key)?),
            _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
        }
    }
    let mut v = ser(&p)?;
    if let Some(map) = v.as_object_mut() {
        map.insert("add_stars".into(), serde_json::json!(add));
        map.insert("erase_stars".into(), serde_json::json!(erase));
        map.insert("star_size".into(), serde_json::json!(edits.star_size));
        map.insert("erase_radius".into(), serde_json::json!(edits.erase_radius));
    }
    Ok(v)
}

fn exec_astrospike(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SpikeConfig = de(v)?;
    let mut edits = SpikeEdits::default();
    if let Some(size) = v.get("star_size").and_then(Value::as_f64) {
        edits.star_size = size as f32;
    }
    if let Some(r) = v.get("erase_radius").and_then(Value::as_f64) {
        edits.erase_radius = r as f32;
    }
    let add = point_list(v, "add_stars")?;
    let erase = point_list(v, "erase_stars")?;
    let placed: Vec<(f32, f32, f32)> = crate::parx::map_collect(&add[..], |[x, y]| (*x, *y, edits.star_size));
    let erased: Vec<(f32, f32)> = crate::parx::map_collect(&erase[..], |[x, y]| (*x, *y));
    let drawn = astrot_ops::spikes::apply_with_edits(e.image_mut()?, &p, &placed, &erased, edits.erase_radius)?;
    if drawn == 0 {
        if add.is_empty() {
            return Err(Error::param("astrospike", "no star passed the threshold and size filters; the image is unchanged, aborting."));
        }
        return Err(Error::param("astrospike", "no star left to draw: the placed stars were erased or fall outside the image, aborting."));
    }
    Ok(Outcome::msg(format!("AstroSpike: diffraction spikes drawn on {drawn} star(s)")))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "astrospike",
        aliases: &["spikes", "diffraction"],
        usage: "astrospike [-threshold=1..100] [-star_amount=] [-min_star_size=] [-max_star_size=] [-add_star=x,y] [-erase_star=x,y] [-star_size=] [-erase_radius=] \
                [-quantity=] [-length=] [-global_scale=] [-angle=] [-intensity=] [-spike_width=] \
                [-color_saturation=] [-hue_shift=] \
                [-secondary_intensity=] [-secondary_length=] [-secondary_offset=] \
                [-soft_flare_intensity=] [-soft_flare_size=] \
                [-halo=on|off] [-halo_intensity=] [-halo_scale=] [-halo_width=] [-halo_blur=] [-halo_saturation=] \
                [-rainbow=on|off] [-rainbow_spikes=on|off] [-rainbow_intensity=] [-rainbow_frequency=] [-rainbow_length=]",
        summary: "AstroT AstroSpike: detect the stars and draw diffraction spikes, glow, halo and rainbow over the image",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_astrospike,
        exec: exec_astrospike,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_the_dialog_options() {
        let v = parse_astrospike(&args(&["-quantity=6", "-length=250", "-angle=30", "-halo=on", "-rainbow=off", "-star_amount=40"]))
            .unwrap_or_default();
        let p: SpikeConfig = serde_json::from_value(v).unwrap_or_default();
        assert_eq!(p.quantity, 6.0);
        assert_eq!(p.length, 250.0);
        assert_eq!(p.angle, 30.0);
        assert!(p.enable_halo);
        assert!(!p.enable_rainbow);
        assert_eq!(p.star_amount, 40.0);
    }

    #[test]
    fn defaults_match_the_tstar_dialog() {
        let v = parse_astrospike(&args(&[])).unwrap_or_default();
        let p: SpikeConfig = serde_json::from_value(v).unwrap_or_default();
        assert_eq!(p, SpikeConfig::default());
        assert_eq!(p.threshold, 80.0);
        assert_eq!(p.quantity, 4.0);
        assert_eq!(p.angle, 45.0);
        assert_eq!(p.secondary_offset, 45.0);
    }

    /// The canvas of the dialog: `-add_star=` / `-erase_star=` are parsed into the lists the
    /// renderer takes, with the size of a hand-placed star and the eraser radius.
    #[test]
    fn the_canvas_points_are_parsed_into_the_renderer_lists() {
        let v = parse_astrospike(&args(&["-add_star=12,34", "-add_star=5.5,6.5", "-erase_star=40,20", "-star_size=7", "-erase_radius=33"]))
            .expect("the canvas options");
        assert_eq!(v["add_stars"], serde_json::json!([[12.0, 34.0], [5.5, 6.5]]));
        assert_eq!(v["erase_stars"], serde_json::json!([[40.0, 20.0]]));
        assert_eq!(v["star_size"], serde_json::json!(7.0));
        assert_eq!(v["erase_radius"], serde_json::json!(33.0));
        // The defaults are the spin boxes of the reference dialog (Size 4, Erase 20).
        let v = parse_astrospike(&args(&[])).expect("the defaults");
        assert_eq!(v["star_size"], serde_json::json!(4.0));
        assert_eq!(v["erase_radius"], serde_json::json!(20.0));
        // A malformed point is an argument error, not a silent skip.
        assert!(parse_astrospike(&args(&["-add_star=12"])).is_err());
        assert!(parse_astrospike(&args(&["-add_star=a,b"])).is_err());
    }

    /// A star placed on the canvas is drawn even when the detection finds nothing, and erasing
    /// the only star of the frame leaves the image unchanged (the command says so).
    #[test]
    fn the_edits_of_the_canvas_reach_the_renderer() {
        let dir = std::env::temp_dir().join(format!("astrot_astrospike_edits_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let img = astrot_core::Image::filled(64, 64, 3, 0.02).unwrap_or_else(|_| unreachable!());
        astrot_io::save(dir.join("flat.fit"), &img, &astrot_io::SaveOptions::default()).expect("the flat frame");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.exec_line("load flat").expect("the frame loads");
        let p = serde_json::json!({ "add_stars": [[32.0, 32.0]], "star_size": 3.0, "intensity": 1.0, "soft_flare_intensity": 0.0 });
        let out = e.exec_json("astrospike", &p).expect("the placed star is drawn");
        assert!(out.messages.join("\n").contains("drawn on 1 star"), "{:?}", out.messages);
        // The sprite brightens the ray that leaves the placed star (the whole frame is
        // re-quantised to eight bits on write back, as the dialog does).
        let after = e.image().expect("the document").clone();
        let ray = after.get((32.0f64 + 6.0 * 0.707) as usize, (32.0f64 + 6.0 * 0.707) as usize, 0).unwrap_or(0.0);
        assert!(ray > 0.1, "the ray of the placed star is drawn: {ray}");
        // Erasing is honoured: a frame with no star left aborts instead of drawing nothing.
        e.exec_line("load flat").expect("the frame loads again");
        let p = serde_json::json!({ "add_stars": [[32.0, 32.0]], "erase_stars": [[32.0, 32.0]], "erase_radius": 10.0 });
        let err = e.exec_json("astrospike", &p).expect_err("the eraser removed the placed star");
        assert!(err.to_string().contains("no star left to draw"), "{err}");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    #[test]
    fn rejects_unknown_and_malformed_options() {
        let err = |s: &str| parse_astrospike(&args(&[s])).is_err();
        assert!(err("-nope=1"));
        assert!(err("-angle"));
        assert!(err("-angle=abc"));
        assert!(err("-angle=inf"));
        assert!(err("-halo=maybe"));
        assert!(!err("-halo=on"));
    }
}
