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

//! The native plate solver (`platesolve -solver=native`): the hinted centre and scale of the
//! frame, then the engine's solver of one image (`seq_platesolve::solve_single`).

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::{Engine, Outcome};

/// `platesolve -solver=native`: the frame is solved on the stars of the Gaia catalogue around the
/// hinted centre, with the scale given or read from the header.
/// The options of the solver of the parsed `platesolve` line.
fn extras_of(p: &Value, log: &mut Vec<String>) -> Result<super::seq_platesolve::SolverExtras> {
    let flag = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(false);
    let catalogue = match p.get("catalog").and_then(Value::as_str) {
        Some(name) => super::seq_platesolve::catalogue_named(name, log)?,
        None => None,
    };
    Ok(super::seq_platesolve::SolverExtras {
        catalogue,
        autocrop: !flag("nocrop"),
        downsample: flag("downscale"),
        disto: p.get("disto").and_then(Value::as_str).map(str::to_string),
        asnet: flag("localasnet"),
        blind_pos: flag("blindpos"),
        blind_res: flag("blindres"),
        radius: p.get("radius").and_then(Value::as_f64).unwrap_or(10.0),
    })
}

pub(crate) fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut notes: Vec<String> = p
        .get("notes")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let extras = extras_of(p, &mut notes)?;
    if !extras.asnet {
        e.require_online("platesolve")?;
    }
    let num = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (w, h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    let (mut ra, mut dec, mut scale) = (num("ra"), num("dec"), num("pixelscale"));
    {
        let img = e.image()?;
        if let Some(wcs) = Wcs::from_meta(&img.meta) {
            if ra == 0.0 && dec == 0.0 {
                (ra, dec) = (wcs.crval[0], wcs.crval[1]);
            }
            if scale <= 0.0 {
                scale = wcs.pixel_scale()[0];
            }
        }
        if ra == 0.0 && dec == 0.0 {
            ra = img.meta.get_f64("RA").unwrap_or(0.0);
            dec = img.meta.get_f64("DEC").unwrap_or(0.0);
        }
        if scale <= 0.0
            && let (Some(px), Some(focal)) = (img.meta.get_f64("XPIXSZ"), img.meta.get_f64("FOCALLEN"))
            && px > 0.0
            && focal > 0.0
        {
            scale = 206.265 * px / focal;
        }
    }
    if ra == 0.0 && dec == 0.0 && !(extras.asnet && extras.blind_pos) {
        return Err(Error::param(
            "platesolve",
            "The native solver needs the centre of the field: enter RA and Dec, or search the object with Simbad.",
        ));
    }
    if scale <= 0.0 && !(extras.asnet && extras.blind_res) {
        return Err(Error::param(
            "platesolve",
            "The native solver needs the pixel scale: enter the focal length and the pixel size, then Calculate.",
        ));
    }
    let mut messages = notes;
    messages.push(format!("Starting the native solver. Centre: {ra:.4}, {dec:.4} Scale: {scale:.3} arcsec/px"));
    // The engine's solver (`seq_platesolve::solve_single`): the catalogue and the limit magnitude of
    // the field, the cone kept in the cache, the brightest stars of the frame matched on it.
    let limitmag = p.get("limitmag").and_then(Value::as_f64).filter(|m| *m > 0.0);
    let delta = p.get("limitmag_delta").and_then(Value::as_f64).unwrap_or(0.0);
    // The radius of the search around the centre, for a pointing that is off.
    let search = p.get("radius").and_then(Value::as_f64).unwrap_or(4.0).clamp(0.0, 30.0);
    let order = p.get("order").and_then(Value::as_u64).map_or(3, |o| o.clamp(1, 5) as usize);
    // the file names of the astrometry.net exchange, after the image
    let stem =
        e.image_path.as_ref().and_then(|p| p.file_name()).map_or_else(|| std::path::PathBuf::from("platesolve"), std::path::PathBuf::from);
    let solution = {
        let img = e.image()?;
        // `-limitmag=+x` / `-x`: the magnitude the engine would choose, moved
        let limitmag = match limitmag {
            None if delta != 0.0 => Some(super::seq_platesolve::automatic_limit(img, (ra, dec), scale) + delta),
            other => other,
        };
        let request =
            super::seq_platesolve::SingleSolve { centre: (ra, dec), scale, limitmag, order, extras: &extras, stem: &stem, search };
        let mut found = super::seq_platesolve::solve_single(e, img, &request, &mut messages)?;
        // Some cameras write the size of a pixel before their binning, others after it: a frame
        // that does not match at the first scale is tried at the other one.
        let binning = ["XBINNING", "BINX"].iter().find_map(|k| img.meta.get_f64(k)).filter(|b| (2.0..=8.0).contains(b));
        if let (None, Some(b), false) = (&found, binning, extras.asnet) {
            messages.push(format!("No match: trying the scale of the binned pixels, {:.3} arcsec/px", scale * b));
            let request = super::seq_platesolve::SingleSolve { scale: scale * b, ..request };
            found = super::seq_platesolve::solve_single(e, img, &request, &mut messages)?;
        }
        found
    };
    let Some((cards, sol_ra, sol_dec)) = solution else {
        return Err(Error::param(
            "platesolve",
            format!("{}\nPlate solving failed: the image could not be matched with the catalogue.", messages.join("\n")),
        ));
    };
    let _ = (w, h);
    {
        let img = e.image_mut()?;
        // the previous solution goes: the new one is written as the engine writes it (CDELT and PC)
        img.meta.cards.retain(|c| {
            !matches!(c.key.as_str(), "CD1_1" | "CD1_2" | "CD2_1" | "CD2_2")
                && !c.key.starts_with("A_")
                && !c.key.starts_with("B_")
                && !c.key.starts_with("AP_")
                && !c.key.starts_with("BP_")
        });
        img.meta.set("RA", astrot_core::CardValue::Real(sol_ra), "[deg] Image center Right Ascension");
        img.meta.set("DEC", astrot_core::CardValue::Real(sol_dec), "[deg] Image center Declination");
        for (k, v, c) in &cards {
            img.meta.set(k, v.clone(), c);
        }
        if !cards.iter().any(|c| c.0 == "PLTSOLVD") {
            img.meta.set("PLTSOLVD", astrot_core::CardValue::Logical(true), "Internal solver");
        }
        img.meta.push_history(format!("Plate solve: RA {sol_ra} deg, Dec {sol_dec} deg"));
    }
    // -disto=: the solution with its distortion saved as a WCS file (`save_wcs_fits`)
    if let Some(name) = &extras.disto {
        let img = e.image()?;
        if img.meta.get_i64("A_ORDER").is_some() {
            let parsed = astrot_core::path_parse::path_parse(
                Some(&img.meta),
                e.sequence.as_deref(),
                &e.prefs,
                name,
                astrot_core::path_parse::Mode::Write,
                &e.cwd,
            );
            messages.extend(parsed.messages);
            match parsed.out.map(|f| if std::path::Path::new(&f).is_absolute() { std::path::PathBuf::from(f) } else { e.cwd.join(f) }) {
                Some(path) if astrot_fits::write_wcs_metadata(&path, &img.meta, img.width(), img.height()).is_ok() => {
                    messages.push(format!("Saving WCS file {}", path.display()));
                }
                _ => messages.push("Could not save distortion master file, skipping".into()),
            }
        } else {
            messages.push("Solution has no distortion".into());
            messages.push("Could not save distortion master file, skipping".into());
        }
    }
    let wcs = Wcs::from_meta(&e.image()?.meta);
    let resolution = wcs.as_ref().map(|w| w.pixel_scale()[0]).unwrap_or(scale);
    messages.push(format!("Plate solved: RA {sol_ra:.5} deg, Dec {sol_dec:.5} deg, resolution {resolution:.3} arcsec/px"));
    Ok(Outcome {
        messages,
        data: Some(json!({
            "ra": sol_ra, "dec": sol_dec,
            "cd1_1": wcs.as_ref().map(|w| w.cd[0]), "cd1_2": wcs.as_ref().map(|w| w.cd[1]),
            "cd2_1": wcs.as_ref().map(|w| w.cd[2]), "cd2_2": wcs.as_ref().map(|w| w.cd[3]),
        })),
    })
}
