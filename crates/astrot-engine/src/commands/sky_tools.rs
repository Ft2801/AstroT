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

use std::path::PathBuf;

use astrot_core::{Error, Result};
use astrot_ops::catalog::{self, Entry};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Annotation, Engine, Outcome, words};

fn data_folder(explicit: Option<&str>) -> Option<PathBuf> {
    super::catalogue_folder(explicit)
}

fn names_of(selection: &str) -> Vec<&'static str> {
    if selection == "all" {
        catalog::NAMES.iter().copied().filter(|n| *n != "pgc").collect()
    } else {
        // A list of catalogues, comma separated, as the annotation tool of the interface asks.
        let wanted: Vec<&str> = selection.split(',').map(str::trim).collect();
        catalog::NAMES.iter().copied().filter(|n| wanted.contains(n)).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ImageParams {
    catalog: String,
    mag: Option<f64>,
    max: usize,
    radius: Option<f64>,
    dir: Option<String>,
    out: Option<String>,
}

const IMAGE_USAGE: &str = "whats_in_my_image [-catalog=all|messier|ngc|ic|ldn|sh2|stars|celestial] [-mag=limit] \
[-max=500] [-radius=arcmin] [-dir=data folder] [-out=file.csv]";

fn parse_image(args: &[String]) -> Result<Value> {
    let mut p = ImageParams { catalog: "all".into(), mag: None, max: 500, radius: None, dir: None, out: None };
    for a in args {
        if !a.starts_with('-') {
            return Err(words::usage_err(IMAGE_USAGE));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "catalog" | "cat" => p.catalog = words::opt(args, key).unwrap_or("all").to_ascii_lowercase(),
            "mag" => p.mag = Some(words::num(words::opt(args, "mag").unwrap_or("0"), "mag")?),
            "max" => p.max = words::int(words::opt(args, "max").unwrap_or("500"), "max")?.clamp(1, 100_000) as usize,
            "radius" => p.radius = Some(words::num(words::opt(args, "radius").unwrap_or("0"), "radius")?),
            "dir" => p.dir = words::opt(args, "dir").map(str::to_string),
            "out" => p.out = words::opt(args, "out").map(str::to_string),
            _ => return Err(Error::param("whats_in_my_image", format!("Unknown parameter {a}, aborting."))),
        }
    }
    // One catalogue or a comma separated list of them (the annotation tool sends its ticked boxes).
    if p.catalog != "all" && p.catalog.split(',').map(str::trim).any(|n| n.is_empty() || !catalog::NAMES.contains(&n)) {
        return Err(Error::param(
            "whats_in_my_image",
            format!("-catalog={}, it is all or a comma separated list of {}", p.catalog, catalog::NAMES.join(", ")),
        ));
    }
    if p.radius.map(|r| r <= 0.0).unwrap_or(false) {
        return Err(Error::param("whats_in_my_image", "-radius is a positive number of arcminutes"));
    }
    ser(&p)
}

fn exec_image(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ImageParams = de(v)?;
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    let (w, h) = (img.width(), img.height());
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::param("whats_in_my_image", "the frame carries no astrometric solution: plate solve it first"))?;
    let center = wcs
        .pixel_to_world([w as f64 / 2.0, h as f64 / 2.0])
        .ok_or_else(|| Error::param("whats_in_my_image", "the centre of the frame does not project on the sky"))?;
    let fov = wcs.field_of_view(w, h);
    let Some(dir) = data_folder(p.dir.as_deref()) else {
        return Err(Error::param("whats_in_my_image", "the catalogues are not installed: pass -dir=<data folder>"));
    };
    let radius_deg = p.radius.map(|r| r / 60.0).unwrap_or_else(|| fov[0].hypot(fov[1]) / 2.0);
    let mut rows: Vec<(String, Entry)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for name in names_of(&p.catalog) {
        let entries = match catalog::load(name, &dir) {
            Ok(entries) => entries,
            Err(err) => {
                notes.push(format!("{name}: {err}"));
                continue;
            }
        };
        for (_, entry) in catalog::cone_search(&entries, center[0], center[1], radius_deg) {
            if p.mag.map(|limit| entry.mag.map(|m| m <= limit).unwrap_or(true)).unwrap_or(true) {
                rows.push((name.to_string(), entry));
            }
        }
    }
    crate::parx::sort_stable(&mut rows[..], |a, b| {
        a.1.mag.unwrap_or(99.0).total_cmp(&b.1.mag.unwrap_or(99.0)).then_with(|| a.1.name.cmp(&b.1.name))
    });
    rows.truncate(p.max);
    let mut out = Outcome::default();
    out.messages.extend(notes);
    for (catalogue, entry) in rows.iter().take(200) {
        let mag = entry.mag.map(|m| format!("{m:.2}")).unwrap_or_else(|| "-".into());
        let size = entry.diameter_arcmin.map(|d| format!("{d:.1}'")).unwrap_or_else(|| "-".into());
        out.messages
            .push(format!("{}  RA {:.5}  Dec {:+.5}  mag {}  size {}  [{}]", entry.name, entry.ra, entry.dec, mag, size, catalogue));
    }
    let mut annotations = Vec::new();
    for (_, entry) in &rows {
        let position = wcs
            .world_to_pixel(entry.ra, entry.dec)
            .map(|pos| (pos[0], pos[1]))
            .filter(|pos| pos.0 >= 0.0 && pos.1 >= 0.0 && pos.0 < w as f64 && pos.1 < h as f64);
        if position.is_none() && entry.diameter_arcmin.unwrap_or(0.0) < radius_deg * 120.0 {
            continue;
        }
        annotations.push(Annotation {
            name: entry.name.clone(),
            ra: entry.ra,
            dec: entry.dec,
            mag: entry.mag,
            kind: Some(entry.kind.as_str().to_string()),
            diameter_arcmin: entry.diameter_arcmin,
            world_end: None,
            end_position: None,
            position,
        });
    }
    e.annotations = annotations;
    if let Some(path) = p.out.as_deref() {
        let target = e.resolve(path);
        std::fs::write(&target, catalog::to_csv(&rows))
            .map_err(|err| Error::param("whats_in_my_image", format!("could not write {}: {err}", target.display())))?;
        out.messages.push(format!("{} objects written to {}", rows.len(), target.display()));
    }
    out.messages.push(format!(
        "{} objects in the {:.2} x {:.2} degree field around RA {:.4} Dec {:+.4}",
        rows.len(),
        fov[0],
        fov[1],
        center[0],
        center[1]
    ));
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SkyParams {
    catalog: String,
    lat: f64,
    lon: f64,
    time: Option<i64>,
    minalt: f64,
    mag: Option<f64>,
    max: usize,
    dir: Option<String>,
    out: Option<String>,
}

const SKY_USAGE: &str = "whats_in_my_sky -lat=deg -lon=deg [-time=unix seconds] [-minalt=10] [-mag=6] [-max=200] [-catalog=celestial|all] [-dir=data folder] [-out=file.csv]";

fn parse_sky(args: &[String]) -> Result<Value> {
    let mut p = SkyParams {
        catalog: "celestial".into(),
        lat: f64::NAN,
        lon: f64::NAN,
        time: None,
        minalt: 10.0,
        mag: Some(6.0),
        max: 200,
        dir: None,
        out: None,
    };
    for a in args {
        if !a.starts_with('-') {
            return Err(words::usage_err(SKY_USAGE));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "lat" => p.lat = words::num(words::opt(args, "lat").unwrap_or("0"), "lat")?,
            "lon" => p.lon = words::num(words::opt(args, "lon").unwrap_or("0"), "lon")?,
            "time" => p.time = Some(words::int(words::opt(args, "time").unwrap_or("0"), "time")?),
            "minalt" => p.minalt = words::num(words::opt(args, "minalt").unwrap_or("10"), "minalt")?,
            "mag" => p.mag = Some(words::num(words::opt(args, "mag").unwrap_or("6"), "mag")?),
            "max" => p.max = words::int(words::opt(args, "max").unwrap_or("200"), "max")?.clamp(1, 100_000) as usize,
            "catalog" | "cat" => p.catalog = words::opt(args, key).unwrap_or("celestial").to_ascii_lowercase(),
            "dir" => p.dir = words::opt(args, "dir").map(str::to_string),
            "out" => p.out = words::opt(args, "out").map(str::to_string),
            _ => return Err(Error::param("whats_in_my_sky", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if !p.lat.is_finite() || !p.lon.is_finite() || !(-90.0..=90.0).contains(&p.lat) || !(-180.0..=180.0).contains(&p.lon) {
        return Err(words::usage_err(SKY_USAGE));
    }
    if p.catalog != "all" && catalog::file_of(&p.catalog).is_none() {
        return Err(Error::param("whats_in_my_sky", format!("-catalog={}, it is one of all, {}", p.catalog, catalog::NAMES.join(", "))));
    }
    if !(-90.0..=90.0).contains(&p.minalt) {
        return Err(Error::param("whats_in_my_sky", "-minalt runs from -90 to 90 degrees"));
    }
    ser(&p)
}

fn exec_sky(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SkyParams = de(v)?;
    let Some(dir) = data_folder(p.dir.as_deref()) else {
        return Err(Error::param("whats_in_my_sky", "the catalogues are not installed: pass -dir=<data folder>"));
    };
    let time = p
        .time
        .unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0));
    let lst = astrot_ops::sky::lst_deg(time as f64, p.lon);
    let mut rows: Vec<(String, Entry, f64, f64)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for name in names_of(&p.catalog) {
        let entries = match catalog::load(name, &dir) {
            Ok(entries) => entries,
            Err(err) => {
                notes.push(format!("{name}: {err}"));
                continue;
            }
        };
        for entry in entries.iter().filter(|e| e.kind != catalog::Kind::ConstellationLine) {
            if p.mag.map(|limit| entry.mag.map(|m| m <= limit).unwrap_or(false)).unwrap_or(true) {
                let (alt, az) = astrot_ops::sky::alt_az(entry.ra, entry.dec, p.lat, lst);
                if alt >= p.minalt {
                    rows.push((name.to_string(), entry.clone(), alt, az));
                }
            }
        }
    }
    crate::parx::sort_stable(&mut rows[..], |a, b| b.2.total_cmp(&a.2));
    rows.truncate(p.max);
    let mut out = Outcome::default();
    out.messages.extend(notes);
    for (catalogue, entry, alt, az) in rows.iter().take(200) {
        let mag = entry.mag.map(|m| format!("{m:.2}")).unwrap_or_else(|| "-".into());
        out.messages.push(format!(
            "{}  RA {:.4}  Dec {:+.4}  mag {}  alt {:.1}  az {:.1}  [{}]",
            entry.name, entry.ra, entry.dec, mag, alt, az, catalogue
        ));
    }
    if let Some(path) = p.out.as_deref() {
        let target = e.resolve(path);
        let mut csv = String::from("catalogue,name,alias,ra,dec,diameter,mag,kind,altitude,azimuth\n");
        for (catalogue, entry, alt, az) in &rows {
            let clean = |s: &str| s.replace(',', " ");
            csv.push_str(&format!(
                "{},{},{},{:.6},{:.6},{},{},{},{:.2},{:.2}\n",
                clean(catalogue),
                clean(&entry.name),
                clean(&entry.alias),
                entry.ra,
                entry.dec,
                entry.diameter_arcmin.map(|v| format!("{v:.3}")).unwrap_or_default(),
                entry.mag.map(|v| format!("{v:.3}")).unwrap_or_default(),
                entry.kind.as_str(),
                alt,
                az
            ));
        }
        std::fs::write(&target, csv)
            .map_err(|err| Error::param("whats_in_my_sky", format!("could not write {}: {err}", target.display())))?;
        out.messages.push(format!("{} objects written to {}", rows.len(), target.display()));
    }
    out.messages.push(format!("{} objects above {:.1} degrees (LST {:.3} h)", rows.len(), p.minalt, lst / 15.0));
    Ok(out)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "whats_in_my_image",
            aliases: &["wimi"],
            usage: IMAGE_USAGE,
            summary: "Tag the catalogue objects inside the field of view of the plate solved image",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: false,
            parse: parse_image,
            exec: exec_image,
            params: &[],
        },
        CommandSpec {
            name: "whats_in_my_sky",
            aliases: &["wims"],
            usage: SKY_USAGE,
            summary: "List the catalogue objects above the horizon for a place and a time",
            origins: &[Origin::Toolkit],
            needs_image: false,
            records_history: false,
            parse: parse_sky,
            exec: exec_sky,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    fn data() -> String {
        format!("{}/../../data", env!("CARGO_MANIFEST_DIR"))
    }

    fn solved_engine() -> Engine {
        let mut e = Engine::new();
        let (w, h) = (256usize, 256usize);
        let mut img = Image::new(w, h, 1).expect("the image");
        img.meta.set("CRVAL1", CardValue::Real(83.82), "");
        img.meta.set("CRVAL2", CardValue::Real(-5.39), "");
        img.meta.set("CRPIX1", CardValue::Real(128.0), "");
        img.meta.set("CRPIX2", CardValue::Real(128.0), "");
        img.meta.set("CD1_1", CardValue::Real(-0.001), "");
        img.meta.set("CD1_2", CardValue::Real(0.0), "");
        img.meta.set("CD2_1", CardValue::Real(0.0), "");
        img.meta.set("CD2_2", CardValue::Real(0.001), "");
        e.image = Some(img);
        e
    }

    #[test]
    fn the_objects_of_the_field_are_tagged_with_their_positions() {
        let mut e = solved_engine();
        let line = format!("whats_in_my_image -catalog=messier -max=10 -dir={}", data());
        let out = e.exec_line(&line).expect("the objects");
        assert!(out.messages.iter().any(|m| m.starts_with("M42")), "{:?}", out.messages);
        assert!(e.annotations.iter().any(|a| a.name == "M42"), "{:?}", e.annotations.iter().map(|a| &a.name).collect::<Vec<_>>());
        assert!(e.annotations.iter().all(|a| a.position.is_some() || a.diameter_arcmin.is_some()));
        assert!(out.messages.last().unwrap().contains("objects in the"), "{:?}", out.messages.last());
    }

    #[test]
    fn the_ticked_catalogues_of_the_annotation_tool_are_searched_together() {
        // The Annotate Image button sends every ticked box: a comma separated list.
        let mut e = solved_engine();
        let line = format!("whats_in_my_image -catalog=messier,ngc,ic,ldn,sh2,pgc,stars -max=50 -dir={}", data());
        let out = e.exec_line(&line).expect("the list of catalogues");
        assert!(e.annotations.iter().any(|a| a.name == "M42"), "{:?}", out.messages);
        assert!(e.exec_line("whats_in_my_image -catalog=messier,bogus").is_err());
        assert!(e.exec_line("whats_in_my_image -catalog=messier,").is_err());
    }

    #[test]
    fn the_catalogue_folder_holds_the_catalogues() {
        // `datadir::find` returns the folder itself: taking its parent sent every catalogue tool
        // one level too high, where no catalogue was found.
        if let Some(dir) = crate::commands::catalogue_folder(None) {
            assert!(dir.join("messier.csv").exists(), "{}", dir.display());
        }
        assert_eq!(crate::commands::catalogue_folder(Some("x/y")), Some(std::path::PathBuf::from("x/y")));
    }

    #[test]
    fn an_unsolved_frame_is_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::new(32, 32, 1).expect("the image"));
        let err = e.exec_line("whats_in_my_image").expect_err("no WCS");
        assert!(err.to_string().contains("plate solve"), "{err}");
    }

    #[test]
    fn the_sky_list_keeps_only_objects_above_the_minimum_altitude() {
        let mut e = Engine::new();
        let line = format!("whats_in_my_sky -lat=45.46 -lon=9.19 -time=1792533600 -minalt=30 -mag=8 -max=20 -dir={}", data());
        let out = e.exec_line(&line).expect("the sky");
        assert!(out.messages.last().unwrap().contains("above 30.0 degrees"), "{:?}", out.messages.last());
        let listed: Vec<&String> = out.messages.iter().filter(|m| m.contains("alt ")).collect();
        assert!(!listed.is_empty(), "{:?}", out.messages);
        for row in listed {
            let alt: f64 = row.split("alt ").nth(1).unwrap().split_whitespace().next().unwrap().parse().expect("an altitude");
            assert!(alt >= 30.0, "{row}");
        }
    }
}
