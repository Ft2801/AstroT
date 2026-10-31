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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use astrot_ops::narrowband::{HUE_HA, HUE_OIII, HUE_SII, NbLayer, integrate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The parameters of the command: the three frames and the controls of their layers.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct NbParams {
    ha: Option<String>,
    sii: Option<String>,
    oiii: Option<String>,
    ha_hue: f64,
    sii_hue: f64,
    oiii_hue: f64,
    ha_amount: f64,
    sii_amount: f64,
    oiii_amount: f64,
    ha_sat: f64,
    sii_sat: f64,
    oiii_sat: f64,
    ha_levels: String,
    sii_levels: String,
    oiii_levels: String,
}

impl NbParams {
    /// The layer of one label, when its frame was given.
    fn layer(&self, label: &str) -> Result<Option<(String, NbLayer)>> {
        let (file, hue, amount, saturation, levels) = match label {
            "ha" => (&self.ha, self.ha_hue, self.ha_amount, self.ha_sat, &self.ha_levels),
            "sii" => (&self.sii, self.sii_hue, self.sii_amount, self.sii_sat, &self.sii_levels),
            _ => (&self.oiii, self.oiii_hue, self.oiii_amount, self.oiii_sat, &self.oiii_levels),
        };
        let Some(file) = file.as_ref().filter(|f| !f.is_empty()) else { return Ok(None) };
        if !(0.0..=360.0).contains(&hue) {
            return Err(Error::param("nb_integration", format!("The hue of {label} must be within 0 and 360 degrees")));
        }
        if amount < 0.0 || !(0.0..=1.0).contains(&saturation) {
            return Err(Error::param("nb_integration", "The amount must not be negative and the saturation within 0 and 1"));
        }
        let [black, mid, white] = parse_levels(levels, "nb_integration")?;
        Ok(Some((
            file.clone(),
            NbLayer {
                hue: hue as f32,
                amount: amount as f32,
                saturation: saturation as f32,
                black: black as f32,
                mid: mid as f32,
                white: white as f32,
            },
        )))
    }
}

/// The keys a layer may be given, and the hue it takes when none is named.
fn labels() -> [&'static str; 3] {
    ["ha", "sii", "oiii"]
}

fn default_hue(label: &str) -> f64 {
    match label {
        "ha" => f64::from(HUE_HA),
        "sii" => f64::from(HUE_SII),
        _ => f64::from(HUE_OIII),
    }
}

fn parse_levels(text: &str, command: &str) -> Result<[f64; 3]> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 3 {
        return Err(Error::param(command, "-levels takes black, mid and white separated by commas"));
    }
    let mut out = [0.0_f64; 3];
    for (i, p) in parts.iter().enumerate() {
        out[i] = p.trim().parse().map_err(|_| Error::param(command, format!("Bad number in -levels: {p}")))?;
    }
    if !(0.0..=1.0).contains(&out[0]) || !(0.0..=1.0).contains(&out[2]) || out[2] <= out[0] {
        return Err(Error::param(command, "The black level must be within 0 and the white one, both within 0 and 1"));
    }
    if !(0.0..1.0).contains(&out[1]) || out[1] <= 0.0 {
        return Err(Error::param(command, "The midtone level must be within 0 and 1"));
    }
    Ok(out)
}

fn parse_nb_integration(args: &[String]) -> Result<Value> {
    let keys: Vec<String> = labels()
        .iter()
        .flat_map(|l| {
            ["".to_string(), "_hue".to_string(), "_amount".to_string(), "_sat".to_string(), "_levels".to_string()]
                .into_iter()
                .map(move |suffix| format!("{l}{suffix}"))
        })
        .collect();
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !keys.iter().any(|k| k == key) {
                return Err(Error::param("nb_integration", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    let mut p = NbParams {
        ha: None,
        sii: None,
        oiii: None,
        ha_hue: default_hue("ha"),
        sii_hue: default_hue("sii"),
        oiii_hue: default_hue("oiii"),
        ha_amount: 1.0,
        sii_amount: 1.0,
        oiii_amount: 1.0,
        ha_sat: 1.0,
        sii_sat: 1.0,
        oiii_sat: 1.0,
        ha_levels: "0,0.5,1".to_string(),
        sii_levels: "0,0.5,1".to_string(),
        oiii_levels: "0,0.5,1".to_string(),
    };
    for label in labels() {
        let file = words::opt(args, label).map(str::to_string);
        let hue = match words::opt(args, &format!("{label}_hue")) {
            Some(v) => v.parse().map_err(|_| Error::param("nb_integration", format!("Bad value for -{label}_hue")))?,
            None => default_hue(label),
        };
        if !(0.0..=360.0).contains(&hue) {
            return Err(Error::param("nb_integration", format!("The hue of {label} must be within 0 and 360 degrees")));
        }
        let amount = match words::opt(args, &format!("{label}_amount")) {
            Some(v) => v.parse().map_err(|_| Error::param("nb_integration", format!("Bad value for -{label}_amount")))?,
            None => 1.0,
        };
        let saturation = match words::opt(args, &format!("{label}_sat")) {
            Some(v) => v.parse().map_err(|_| Error::param("nb_integration", format!("Bad value for -{label}_sat")))?,
            None => 1.0,
        };
        if amount < 0.0 || !(0.0..=1.0).contains(&saturation) {
            return Err(Error::param("nb_integration", "The amount must not be negative and the saturation within 0 and 1"));
        }
        let levels = match words::opt(args, &format!("{label}_levels")) {
            Some(v) => {
                let [b, m, w] = parse_levels(v, "nb_integration")?;
                format!("{b},{m},{w}")
            }
            None => "0,0.5,1".to_string(),
        };
        match label {
            "ha" => {
                p.ha = file;
                p.ha_hue = hue;
                p.ha_amount = amount;
                p.ha_sat = saturation;
                p.ha_levels = levels;
            }
            "sii" => {
                p.sii = file;
                p.sii_hue = hue;
                p.sii_amount = amount;
                p.sii_sat = saturation;
                p.sii_levels = levels;
            }
            _ => {
                p.oiii = file;
                p.oiii_hue = hue;
                p.oiii_amount = amount;
                p.oiii_sat = saturation;
                p.oiii_levels = levels;
            }
        }
    }
    ser(&p)
}

fn exec_nb_integration(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: NbParams = de(v)?;
    if p.ha.is_none() && p.sii.is_none() && p.oiii.is_none() {
        return Err(Error::param(
            "nb_integration",
            "At least one narrowband frame is required: nb_integration -ha=ha.fit [-sii=sii.fit] [-oiii=oiii.fit]",
        ));
    }
    let base = e.image()?.clone();
    if !base.is_rgb() {
        return Err(Error::param("nb_integration", "Load the colour frame first: nb_integration combines the narrowband frames into it"));
    }
    let mut layers = Vec::new();
    let mut names = Vec::new();
    for label in labels() {
        let Some((file, layer)) = p.layer(label)? else { continue };
        let path = e.resolve(&file);
        let mono = astrot_io::load(&path)?;
        if (mono.width(), mono.height()) != (base.width(), base.height()) {
            return Err(Error::param(
                "nb_integration",
                format!(
                    "The {label} frame is {} x {} and the colour frame {} x {}: resample it first",
                    mono.width(),
                    mono.height(),
                    base.width(),
                    base.height()
                ),
            ));
        }
        layers.push((mono, layer));
        names.push(label);
    }
    let out = integrate(&base, &layers)?;
    *e.image_mut()? = out;
    Ok(Outcome {
        messages: vec![format!("Narrowband integration: {} layer(s) screened over the colour frame ({})", layers.len(), names.join(", "))],
        data: Some(json!({
            "layers": names,
            "ha": p.ha.as_deref().map(|f| json!({"file": f, "hue": p.ha_hue, "amount": p.ha_amount, "saturation": p.ha_sat, "levels": p.ha_levels})),
            "sii": p.sii.as_deref().map(|f| json!({"file": f, "hue": p.sii_hue, "amount": p.sii_amount, "saturation": p.sii_sat, "levels": p.sii_levels})),
            "oiii": p.oiii.as_deref().map(|f| json!({"file": f, "hue": p.oiii_hue, "amount": p.oiii_amount, "saturation": p.oiii_sat, "levels": p.oiii_levels})),
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "nb_integration",
        aliases: &["narrowband_integration"],
        usage: "nb_integration -ha=<ha.fit> [-sii=<sii.fit>] [-oiii=<oiii.fit>] [-ha_hue=4] [-ha_amount=1] [-ha_sat=1] [-ha_levels=0,0.5,1]",
        summary: "Narrowband Integration: screen the colourised Ha, SII and OIII frames into the colour frame",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse: parse_nb_integration,
        exec: exec_nb_integration,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-nb-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn save_mono(dir: &std::path::Path, name: &str, value: f32) {
        let img = Image::filled(8, 6, 1, value).expect("the layer");
        astrot_io::save(dir.join(name), &img, &astrot_io::SaveOptions::default()).expect("the layer file");
    }

    #[test]
    fn three_layers_are_screened_into_the_colour_frame() {
        let dir = scratch("screen");
        save_mono(&dir, "ha.fit", 0.4);
        save_mono(&dir, "oiii.fit", 0.3);
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::filled(8, 6, 3, 0.1).expect("the colour frame"));
        let out = e.exec_line("nb_integration -ha=ha.fit -oiii=oiii.fit").expect("the integration");
        assert!(out.messages[0].contains("2 layer(s)"));
        let img = e.image().expect("the frame");
        // Ha is red, so the red channel rises the most.
        let r = img.get(3, 3, 0).expect("a sample");
        let g = img.get(3, 3, 1).expect("a sample");
        let b = img.get(3, 3, 2).expect("a sample");
        assert!(r > g && g > b, "{r} {g} {b}");
        assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_line_is_checked() {
        let dir = scratch("refuse");
        save_mono(&dir, "ha.fit", 0.4);
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::filled(8, 6, 3, 0.1).expect("the colour frame"));
        assert!(e.exec_line("nb_integration").is_err());
        assert!(e.exec_line("nb_integration -ha=ha.fit -model=x").is_err());
        assert!(e.exec_line("nb_integration -ha=ha.fit -ha_hue=400").is_err());
        assert!(e.exec_line("nb_integration -ha=ha.fit -ha_levels=1,0.5,0").is_err());
        assert!(e.exec_line("nb_integration -ha=ha.fit -ha_levels=0,0.5").is_err());
        assert!(e.exec_line("nb_integration -ha=nowhere.fit").is_err());
        // A monochrome base frame is refused: the dialog needs the broadband colour one.
        e.image = Some(Image::filled(8, 6, 1, 0.1).expect("the frame"));
        assert!(e.exec_line("nb_integration -ha=ha.fit").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mismatched_layer_is_refused_with_its_size() {
        let dir = scratch("size");
        let layer = Image::filled(4, 3, 1, 0.4).expect("the layer");
        astrot_io::save(dir.join("ha.fit"), &layer, &astrot_io::SaveOptions::default()).expect("the file");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::filled(8, 6, 3, 0.1).expect("the colour frame"));
        let err = e.exec_line("nb_integration -ha=ha.fit").expect_err("a size mismatch");
        assert!(format!("{err}").contains("4 x 3"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
