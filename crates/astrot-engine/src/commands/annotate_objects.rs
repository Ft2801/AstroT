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

//! `annotate_objects`: the catalogue objects of the Annotation Tool, as the reference
//! `AnnotationToolDialog::refreshAutomaticAnnotations` gathers them. Each ticked catalogue is read
//! with `AnnotationEngine::loadCatalog` (the objects that project on the frame or within 200 px of
//! it) and merged in the order of the dialog: an object is listed once, under the name of the first
//! catalogue that has it ([`deduplicate`]), and takes the ellipse of a later one when it has none. The front end draws the list over the image.

use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{CatalogObject, Engine, Error, Outcome, Result, words};

/// The catalogues of the dialog, in the order it loads them: the name of the switch, the file of
/// the data folder and the type the reference gives the objects.
const CATALOGUES: [(&str, &str, &str); 8] = [
    ("messier", "messier.csv", "Messier"),
    // part of the program: it comes before the NGC and IC lists, whose objects it names
    ("caldwell", "", "Caldwell"),
    ("ngc", "ngc.csv", "NGC"),
    ("ic", "ic.csv", "IC"),
    ("ldn", "ldn.csv", "LdN"),
    ("sh2", "sh2.csv", "Sh2"),
    // The reference's own PGC list: the bright galaxies with their minor axis and position angle.
    ("pgc", "pgc_bright.csv", "PGC"),
    ("stars", "stars.csv", "Star"),
];

/// `AnnotationEngine::isPointInOrNearRect` with its default margin.
fn near_frame(px: f64, py: f64, w: usize, h: usize) -> bool {
    const MARGIN: f64 = 200.0;
    px >= -MARGIN && px <= w as f64 + MARGIN && py >= -MARGIN && py <= h as f64 + MARGIN
}

/// `QLocale::c().toDouble`: the number, or 0 when the field is not one.
fn number(field: Option<&&str>) -> f64 {
    field.and_then(|f| f.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// `AnnotationEngine::loadCatalog`: the objects of one file that land on the frame.
fn load_catalogue(text: &str, kind: &str, wcs: &astrot_core::wcs::Wcs, w: usize, h: usize) -> Vec<CatalogObject> {
    let mut out = Vec::new();
    // the first non-empty line is the header
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()).skip(1) {
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() < 3 {
            continue;
        }
        let mut obj = CatalogObject {
            name: parts[0].trim().to_string(),
            ra: number(parts.get(1)),
            dec: number(parts.get(2)),
            diameter: if parts.len() >= 4 { number(parts.get(3)) } else { 0.0 },
            mag: if parts.len() >= 5 { number(parts.get(4)) } else { 0.0 },
            kind: kind.to_string(),
            ..CatalogObject::default()
        };
        // stars.csv: name, ra, dec, pmra, pmdec, mag, alias; the others put the alias sixth
        if kind == "Star" && parts.len() >= 7 {
            obj.alias = parts[6].trim().to_string();
        } else if kind == "Sh2" {
            // sh2.csv: name, ra, dec, alias
            obj.alias = parts.get(3).map(|a| a.trim().to_string()).unwrap_or_default();
        } else if parts.len() >= 6 {
            obj.alias = parts[5].trim().to_string();
        }
        if parts.len() >= 8 {
            obj.minor_diameter = number(parts.get(6));
            obj.angle_pa = number(parts.get(7));
        }
        if let Some([px, py]) = wcs.world_to_pixel(obj.ra, obj.dec)
            && near_frame(px, py, w, h)
        {
            obj.position = (px, py);
            out.push(obj);
        }
    }
    out
}

/// `constellationsnames.csv` (name, abbreviation, ra, dec). The reference reads it with the columns of
/// the other files, so its names never land anywhere; here the columns are read as they are.
fn load_constellation_names(text: &str, wcs: &astrot_core::wcs::Wcs, w: usize, h: usize) -> Vec<CatalogObject> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()).skip(1) {
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() < 4 {
            continue;
        }
        let (ra, dec) = (number(parts.get(2)), number(parts.get(3)));
        if let Some([px, py]) = wcs.world_to_pixel(ra, dec)
            && near_frame(px, py, w, h)
        {
            out.push(CatalogObject {
                name: parts[0].trim().to_string(),
                alias: parts[1].trim().to_string(),
                ra,
                dec,
                kind: "ConstellationName".into(),
                position: (px, py),
                ..CatalogObject::default()
            });
        }
    }
    out
}

/// `AnnotationEngine::loadConstellationLines`: the segments with an end on or near the frame.
fn load_constellation_lines(text: &str, wcs: &astrot_core::wcs::Wcs, w: usize, h: usize) -> Vec<CatalogObject> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()).skip(1) {
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() < 4 {
            continue;
        }
        let (ra, dec, ra2, dec2) = (number(parts.first()), number(parts.get(1)), number(parts.get(2)), number(parts.get(3)));
        let (Some([x1, y1]), Some([x2, y2])) = (wcs.world_to_pixel(ra, dec), wcs.world_to_pixel(ra2, dec2)) else { continue };
        if near_frame(x1, y1, w, h) || near_frame(x2, y2, w, h) {
            out.push(CatalogObject {
                ra,
                dec,
                kind: "Constellation".into(),
                is_line: true,
                ra_end: ra2,
                dec_end: dec2,
                position: (x1, y1),
                position_end: (x2, y2),
                ..CatalogObject::default()
            });
        }
    }
    out
}

/// The designations an object goes by, its own and those among its other names (`M42`, `NGC1976`,
/// `SH2281`): the catalogues give them to each other, so two entries that share one are the same
/// object whatever the centre and the size each gives it.
fn designations(o: &CatalogObject) -> Vec<String> {
    if o.kind == "Star" || o.kind.starts_with("Constellation") {
        return Vec::new();
    }
    let known = |text: &str| {
        let id: String = text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase();
        // the Sharpless list is Sh2: its number follows
        let (prefix, most) = [("NGC", 4), ("PGC", 7), ("LDN", 4), ("SH2", 3), ("IC", 4), ("M", 3), ("C", 3)]
            .into_iter()
            .find(|(p, _)| id.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())))?;
        let rest = &id[prefix.len()..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        let tail = &rest[digits..];
        (digits <= most && tail.len() <= 1 && tail.chars().all(|c| c.is_ascii_uppercase())).then_some(id)
    };
    std::iter::once(o.name.as_str()).chain(o.alias.split('/')).filter_map(known).collect()
}

/// Adds the objects of one catalogue to the list, each object once. An incoming object is one
/// already listed when they share a designation, when their centres are within `radius` degrees, or
/// when they come from different catalogues, are alike in size and their centres are nearer than a
/// quarter of the smaller diameter. The listed one keeps its name and takes what it lacks: the
/// diameter and the ellipse.
fn deduplicate(current: &mut Vec<CatalogObject>, incoming: Vec<CatalogObject>, radius: f64) {
    /// Two entries under one designation farther apart than this are not one object (degrees).
    const NAMED: f64 = 1.0;
    /// The height of a band of declination (degrees).
    const BAND: f64 = 0.01;
    /// Two sizes are alike up to this ratio.
    const ALIKE: f64 = 3.0;
    let mut names: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (k, c) in current.iter().enumerate() {
        for id in designations(c) {
            names.entry(id).or_insert(k);
        }
    }
    let apart = |a: &CatalogObject, b: &CatalogObject| {
        let across = ((a.ra - b.ra + 540.0).rem_euclid(360.0) - 180.0) * (0.5 * (a.dec + b.dec)).to_radians().cos();
        across.hypot(a.dec - b.dec)
    };
    // the entries in bands of declination: only the ones as high as the new entry are compared
    let band = |dec: f64| (dec / BAND).floor() as i64;
    let mut bands: std::collections::BTreeMap<i64, Vec<usize>> = std::collections::BTreeMap::new();
    for (k, c) in current.iter().enumerate() {
        bands.entry(band(c.dec)).or_default().push(k);
    }
    for n in incoming {
        let ids = designations(&n);
        let named = ids.iter().filter_map(|id| names.get(id).copied()).find(|k| apart(&current[*k], &n) < NAMED);
        let same = named.or_else(|| {
            let reach = radius.max(0.25 * n.diameter / 60.0);
            let near = bands.range(band(n.dec - reach) - 1..=band(n.dec + reach) + 1).flat_map(|(_, found)| found.iter().copied());
            // the first of the list, as they came
            near.filter(|&k| {
                let c = &current[k];
                let d = apart(c, &n);
                let (small, large) = (c.diameter.min(n.diameter), c.diameter.max(n.diameter));
                let extended = c.kind != n.kind && !ids.is_empty() && c.kind != "Star" && small > 0.0 && large <= ALIKE * small;
                d < radius || extended && d < 0.25 * small / 60.0
            })
            .min()
        });
        let k = match same {
            Some(k) => {
                let c = &mut current[k];
                if c.minor_diameter <= 0.0 && n.minor_diameter > 0.0 {
                    c.minor_diameter = n.minor_diameter;
                    c.angle_pa = n.angle_pa;
                }
                if c.diameter <= 0.0 {
                    c.diameter = n.diameter;
                }
                k
            }
            None => {
                bands.entry(band(n.dec)).or_default().push(current.len());
                current.push(n);
                current.len() - 1
            }
        };
        for id in ids {
            names.entry(id).or_insert(k);
        }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Params {
    /// The ticked catalogues, comma separated: `messier`, `caldwell`, `ngc`, `ic`, `ldn`, `sh2`, `pgc`,
    /// `stars`, `constellations`; empty when none is ticked.
    catalog: String,
    #[serde(default)]
    dir: Option<String>,
}

fn parse(args: &[String]) -> Result<Value> {
    let usage = "annotate_objects [-catalog=messier,caldwell,ngc,ic,ldn,sh2,pgc,stars,constellations|all] [-dir=data folder]";
    let mut catalogs: Vec<String> = ["messier", "ngc", "ic", "ldn", "sh2", "pgc", "stars"].iter().map(|s| s.to_string()).collect();
    let mut dir = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-catalog=").or_else(|| a.strip_prefix("-cat=")) {
            catalogs = if v.eq_ignore_ascii_case("all") {
                CATALOGUES.iter().map(|c| c.0.to_string()).chain(std::iter::once("constellations".to_string())).collect()
            } else if v.eq_ignore_ascii_case("none") {
                // every box unticked: the overlay is emptied
                Vec::new()
            } else {
                v.split(',').map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect()
            };
        } else if let Some(v) = a.strip_prefix("-dir=") {
            dir = Some(v.to_string());
        } else {
            return Err(words::usage_err(usage));
        }
    }
    for c in &catalogs {
        if c != "constellations" && !CATALOGUES.iter().any(|k| k.0 == c) {
            return Err(Error::param(
                "catalog",
                format!("{c} is not one of messier, caldwell, ngc, ic, ldn, sh2, pgc, stars, constellations"),
            ));
        }
    }
    ser(&Params { catalog: catalogs.join(","), dir })
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::param("annotate_objects", "The image must be plate-solved before annotating."))?;
    let dir = super::catalogue_folder(p.dir.as_deref())
        .ok_or_else(|| Error::param("annotate_objects", "Could not find the catalog data directory."))?;
    let wanted = |name: &str| p.catalog.split(',').any(|c| c.trim().eq_ignore_ascii_case(name));
    let read = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
    const RADIUS: f64 = 10.0 / 3600.0;
    let mut objects: Vec<CatalogObject> = Vec::new();
    for (name, file, kind) in CATALOGUES {
        if wanted(name) {
            let text = if file.is_empty() { astrot_ops::catalog::CALDWELL.to_string() } else { read(file) };
            deduplicate(&mut objects, load_catalogue(&text, kind, &wcs, w, h), RADIUS);
        }
    }
    if wanted("constellations") {
        objects.extend(load_constellation_lines(&read("constellations.csv"), &wcs, w, h));
        deduplicate(&mut objects, load_constellation_names(&read("constellationsnames.csv"), &wcs, w, h), RADIUS);
    }
    let count = objects.len();
    let list: Vec<Value> =
        objects.iter().filter(|o| !o.is_line).map(|o| json!({ "name": o.name, "type": o.kind, "ra": o.ra, "dec": o.dec })).collect();
    e.catalog_objects = objects;
    Ok(Outcome {
        messages: vec![format!("Annotations updated. Found {count} unique objects.")],
        data: Some(json!({ "count": count, "objects": list })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "annotate_objects",
        aliases: &[],
        usage: "annotate_objects [-catalog=messier,caldwell,ngc,ic,ldn,sh2,pgc,stars,constellations|all] [-dir=data folder]",
        summary: "The catalogue objects of the Annotation Tool, merged and drawn over the image",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    fn data() -> String {
        std::env::var("ASTROT_DATA_DIR").unwrap_or_else(|_| format!("{}/../../data", env!("CARGO_MANIFEST_DIR")))
    }

    fn m42_engine() -> Engine {
        let mut e = Engine::new();
        let mut img = Image::new(1500, 1000, 1).expect("the image");
        for (k, v) in [
            ("CRVAL1", 83.82),
            ("CRVAL2", -5.39),
            ("CRPIX1", 750.5),
            ("CRPIX2", 500.5),
            ("CD1_1", -0.00028),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 0.00028),
        ] {
            img.meta.set(k, CardValue::Real(v), "");
        }
        e.image = Some(img);
        e
    }

    #[test]
    fn messier_names_the_object_and_ngc_adds_no_second_one() {
        let mut e = m42_engine();
        e.exec_line(&format!("annotate_objects -catalog=messier,ngc \"-dir={}\"", data())).expect("the objects");
        let names: Vec<&str> = e.catalog_objects.iter().map(|o| o.name.as_str()).collect();
        assert!(names.contains(&"M42") && names.contains(&"M43"), "{names:?}");
        assert!(!names.contains(&"NGC1982") && !names.contains(&"NGC1976"), "{names:?}");
    }

    /// Every catalogue on the Orion nebula, whose lists give it four names, centres up to 7' apart
    /// and sizes from 40' to 66'.
    #[test]
    fn an_object_of_many_catalogues_is_listed_once() {
        let mut e = m42_engine();
        e.exec_line(&format!("annotate_objects -catalog=all \"-dir={}\"", data())).expect("the objects");
        let names: Vec<&str> = e.catalog_objects.iter().map(|o| o.name.as_str()).collect();
        assert!(names.contains(&"M42") && names.contains(&"M43"), "{names:?}");
        assert!(!names.iter().any(|n| ["NGC1976", "NGC1982", "Sh2-281"].contains(n)), "{names:?}");
    }

    /// The whole Messier list against the others: no object stays under two names, and no two
    /// Messier objects become one.
    #[test]
    fn no_messier_object_keeps_a_second_name() {
        let read = |file: &str, kind: &str| -> Vec<CatalogObject> {
            let text = std::fs::read_to_string(format!("{}/{file}", data())).expect("the catalogue");
            text.lines()
                .skip(1)
                .map(|l| l.split(',').collect::<Vec<_>>())
                .filter(|p| p.len() >= 3)
                .map(|p| CatalogObject {
                    name: p[0].into(),
                    ra: number(p.get(1)),
                    dec: number(p.get(2)),
                    diameter: if kind == "Sh2" { 0.0 } else { number(p.get(3)) },
                    alias: p.get(if kind == "Sh2" { 3 } else { 5 }).map(|a| a.trim().to_string()).unwrap_or_default(),
                    kind: kind.into(),
                    ..CatalogObject::default()
                })
                .collect()
        };
        let mut all = Vec::new();
        deduplicate(&mut all, read("messier.csv", "Messier"), 10.0 / 3600.0);
        let messier = all.clone();
        assert!(messier.len() >= 109, "{}", messier.len());
        for (file, kind) in [("ngc.csv", "NGC"), ("ic.csv", "IC"), ("sh2.csv", "Sh2")] {
            deduplicate(&mut all, read(file, kind), 10.0 / 3600.0);
        }
        let others: std::collections::HashSet<String> =
            messier.iter().flat_map(|m| designations(m).into_iter().filter(|d| !d.starts_with('M'))).collect();
        let twice: Vec<&str> = all[messier.len()..]
            .iter()
            .filter(|o| designations(o).first().is_some_and(|d| others.contains(d)))
            .map(|o| o.name.as_str())
            .collect();
        assert!(twice.is_empty(), "{twice:?}");
        assert!(all.len() > 12000, "{}", all.len());
    }

    #[test]
    fn companions_and_objects_of_one_catalogue_stay_apart() {
        let object = |name: &str, kind: &str, dec: f64, diameter: f64| CatalogObject {
            name: name.into(),
            kind: kind.into(),
            ra: 202.47,
            dec,
            diameter,
            ..CatalogObject::default()
        };
        let mut list = vec![object("M51", "Messier", 47.195, 11.0)];
        // the companion, a small galaxy over the disc, and the same galaxy under another number
        let near =
            vec![object("PGC 47413", "PGC", 47.266, 5.8), object("PGC 1", "PGC", 47.21, 1.0), object("PGC 47404", "PGC", 47.2, 10.0)];
        deduplicate(&mut list, near, 10.0 / 3600.0);
        assert_eq!(list.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["M51", "PGC 47413", "PGC 1"]);
    }

    #[test]
    fn the_dedup_keeps_the_first_name_and_takes_the_ellipse() {
        let mut current = vec![CatalogObject { name: "M1".into(), ra: 10.0, dec: 20.0, diameter: 6.0, ..CatalogObject::default() }];
        let incoming = vec![
            CatalogObject {
                name: "PGC 1".into(),
                ra: 10.001,
                dec: 20.001,
                diameter: 7.0,
                minor_diameter: 3.0,
                angle_pa: 45.0,
                ..CatalogObject::default()
            },
            CatalogObject { name: "far".into(), ra: 10.1, dec: 20.0, ..CatalogObject::default() },
        ];
        deduplicate(&mut current, incoming, 10.0 / 3600.0);
        assert_eq!(current.len(), 2);
        assert_eq!((current[0].name.as_str(), current[0].minor_diameter, current[0].angle_pa, current[0].diameter), ("M1", 3.0, 45.0, 6.0));
    }

    #[test]
    fn an_unsolved_frame_and_an_unknown_catalogue_are_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::new(8, 8, 1).expect("the image"));
        assert!(e.exec_line("annotate_objects").is_err());
        assert!(e.exec_line("annotate_objects -catalog=bogus").is_err());
    }

    #[test]
    fn every_box_unticked_empties_the_overlay() {
        let mut e = m42_engine();
        e.exec_line(&format!("annotate_objects -catalog=messier \"-dir={}\"", data())).expect("the objects");
        assert!(!e.catalog_objects.is_empty());
        e.exec_line(&format!("annotate_objects -catalog=none \"-dir={}\"", data())).expect("no catalogue");
        assert!(e.catalog_objects.is_empty());
    }
}
