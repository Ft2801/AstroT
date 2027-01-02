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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! `solar_objects`: the asteroids, comets and planets that are in a plate solved image at the time it
//! was taken, with their magnitude and motion. The places come from the SkyBoT service of the IMCCE.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{CatalogObject, Engine, Error, Outcome, Result, words};

const USAGE: &str = "solar_objects [-limit=20] [-obscode=500] [-hours=0] [-out=file.csv]";

/// The kinds the objects have on the image.
pub const KINDS: [&str; 3] = ["Asteroid", "Comet", "Planet"];

/// An object of the image.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SolarObject {
    /// `(78543) 2002 RK119`, `C/2023 A3`.
    pub name: String,
    pub kind: String,
    pub mag: Option<f64>,
    pub ra: f64,
    pub dec: f64,
    /// Arcseconds an hour, and its direction from the north through the east in degrees.
    pub motion: f64,
    pub direction: f64,
    /// Astronomical units from the Earth.
    pub distance: f64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Params {
    limit: f64,
    /// Added to the time of the image.
    hours: f64,
    obscode: String,
    out: String,
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = Params { limit: 20.0, hours: 0.0, obscode: "500".into(), out: String::new() };
    for a in args {
        let wrong = |k: &str, v: &str| Error::param(k, format!("`{v}` is not a valid value"));
        match a.split_once('=') {
            Some(("-limit", v)) => {
                p.limit = v.trim().parse().ok().filter(|m| (-30.0..=30.0).contains(m)).ok_or_else(|| wrong("-limit", v))?
            }
            Some(("-hours", v)) => p.hours = v.trim().parse().ok().filter(|h: &f64| h.abs() <= 24.0).ok_or_else(|| wrong("-hours", v))?,
            Some(("-obscode", v)) => p.obscode = observatory(v).ok_or_else(|| wrong("-obscode", v))?,
            Some(("-out", v)) if !v.trim().is_empty() => p.out = v.trim().to_string(),
            _ => return Err(words::usage_err(USAGE)),
        }
    }
    ser(&p)
}

/// The code of an observatory in capitals: three or four letters and digits.
pub(super) fn observatory(code: &str) -> Option<String> {
    let c = code.trim().to_ascii_uppercase();
    ((3..=4).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(c)
}

/// The name an object is known by: its number before its name.
pub(super) fn full_name(o: &astrot_net::SkyObject) -> String {
    if o.number.is_empty() || o.name.starts_with(&o.number) { o.name.clone() } else { format!("({}) {}", o.number, o.name) }
}

pub(super) fn kind_of(class: &str) -> &'static str {
    let c = class.to_ascii_lowercase();
    if c.starts_with("comet") {
        "Comet"
    } else if c.starts_with("planet") || c.starts_with("satellite") {
        "Planet"
    } else {
        "Asteroid"
    }
}

/// The objects of the answer that are in the frame, the brightest first.
fn in_frame(
    found: &[astrot_net::SkyObject],
    limit: f64,
    wcs: &astrot_core::wcs::Wcs,
    (w, h): (usize, usize),
) -> Vec<(SolarObject, (f64, f64))> {
    let mut out: Vec<(SolarObject, (f64, f64))> = found
        .iter()
        .filter(|o| o.mag.is_none_or(|m| m <= limit))
        .filter_map(|o| {
            let [x, y] = wcs.world_to_pixel(o.ra, o.dec)?;
            if !(0.5..=w as f64 + 0.5).contains(&x) || !(0.5..=h as f64 + 0.5).contains(&y) {
                return None;
            }
            let (e, n) = o.motion;
            Some((
                SolarObject {
                    name: full_name(o),
                    kind: kind_of(&o.class).into(),
                    mag: o.mag,
                    ra: o.ra,
                    dec: o.dec,
                    motion: e.hypot(n),
                    direction: e.atan2(n).to_degrees().rem_euclid(360.0),
                    distance: o.distance,
                },
                (x, y),
            ))
        })
        .collect();
    let mag = |o: &SolarObject| o.mag.unwrap_or(f64::INFINITY);
    out.sort_by(|a, b| mag(&a.0).total_cmp(&mag(&b.0)).then_with(|| a.0.name.cmp(&b.0.name)));
    out
}

/// The table of the objects.
pub fn csv(list: &[SolarObject]) -> String {
    let mut out = String::from("name,type,magnitude,ra,dec,motion_arcsec_h,direction_deg,distance_au\n");
    for o in list {
        let mag = o.mag.map(|m| format!("{m:.1}")).unwrap_or_default();
        out += &format!(
            "\"{}\",{},{mag},{:.6},{:.6},{:.2},{:.1},{:.4}\n",
            o.name.replace('"', "\"\""),
            o.kind,
            o.ra,
            o.dec,
            o.motion,
            o.direction,
            o.distance
        );
    }
    out
}

/// The time an image stands for: the middle between its first and last moment, or the middle of its
/// exposure.
fn middle(meta: &astrot_core::Metadata) -> Option<f64> {
    let date = |k: &str| meta.get_str(k).and_then(super::aavso_batch::julian);
    match (date("DATE-OBS"), date("DATE-END")) {
        (Some(a), Some(b)) if b > a && b - a < 2.0 => Some((a + b) / 2.0),
        _ => super::aavso_batch::obs_jd(meta),
    }
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?;
    let size = (img.width(), img.height());
    let fail = |text: &str| Error::param("solar_objects", text.to_string());
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta).ok_or_else(|| fail("the image must be plate solved first"))?;
    let jd = middle(&img.meta).ok_or_else(|| fail("the image has no date (DATE-OBS): the objects move, and the time is needed"))?;
    let jd = jd + p.hours / 24.0;
    let (w, h) = (size.0 as f64, size.1 as f64);
    let [ra, dec] = wcs.pixel_to_world([w / 2.0 + 0.5, h / 2.0 + 0.5]).ok_or_else(|| fail("the image must be plate solved first"))?;
    let far = |x: f64, y: f64| {
        let [a, d] = wcs.pixel_to_world([x, y])?;
        Some(super::seq_platesolve::separation((ra, dec), (a, d)))
    };
    let radius =
        [(0.5, 0.5), (w + 0.5, 0.5), (0.5, h + 0.5), (w + 0.5, h + 0.5)].into_iter().filter_map(|(x, y)| far(x, y)).fold(0.0, f64::max);
    e.require_online("solar_objects")?;
    let mut messages = Vec::new();
    if radius > 10.0 {
        messages.push("Warning: the field is wider than 20 degrees, only its middle is searched".to_string());
    }
    let found = astrot_net::skybot_cone_search(ra, dec, radius, &format!("{jd:.6}"), &p.obscode)
        .map_err(|err| Error::param("solar_objects", format!("the service of the solar system did not answer: {err}")))?;
    let list = in_frame(&found, p.limit, &wcs, size);
    // they take the place of the ones found before; the other objects drawn stay
    e.catalog_objects.retain(|o| !KINDS.contains(&o.kind.as_str()));
    for (o, position) in &list {
        e.catalog_objects.push(CatalogObject {
            name: match o.mag {
                Some(m) => format!("{}  {m:.1}", o.name),
                None => o.name.clone(),
            },
            ra: o.ra,
            dec: o.dec,
            mag: o.mag.unwrap_or(0.0),
            kind: o.kind.clone(),
            position: *position,
            ..CatalogObject::default()
        });
    }
    let list: Vec<SolarObject> = list.into_iter().map(|v| v.0).collect();
    messages.push(format!("Asteroids, comets and planets in the image down to magnitude {}: {}", p.limit, list.len()));
    for o in &list {
        let mag = o.mag.map_or_else(|| "-".to_string(), |m| format!("{m:.1}"));
        messages.push(format!("  {}  mag {mag}  {:.1}\"/h", o.name, o.motion));
    }
    if !p.out.is_empty() {
        let path = e.resolve(&p.out);
        astrot_core::textfile::write(&path, &csv(&list)).map_err(|err| Error::io(&path, err))?;
        messages.push(format!("{} has been saved.", path.display()));
    }
    let data = json!({ "count": list.len(), "jd": jd });
    e.solar = Some(list);
    Ok(Outcome { messages, data: Some(data) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "solar_objects",
        aliases: &["asteroids"],
        usage: USAGE,
        summary: "The asteroids, comets and planets that are in a plate solved image when it was taken, drawn over it with their magnitude; `-obscode=` is the code of the observatory, 500 the center of the Earth, and `-hours=` is added to the time of the image when its clock was wrong",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    fn solved() -> Image {
        let mut img = Image::new(1000, 800, 1).unwrap();
        for (k, v) in [
            ("CRVAL1", 60.0),
            ("CRVAL2", 20.5),
            ("CRPIX1", 500.5),
            ("CRPIX2", 400.5),
            ("CD1_1", -0.0005),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 0.0005),
        ] {
            img.meta.set(k, CardValue::Real(v), "");
        }
        img
    }

    #[test]
    fn only_the_objects_of_the_frame_are_kept_the_brightest_first() {
        let one = |number: &str, name: &str, class: &str, ra, dec, mag, motion| astrot_net::SkyObject {
            number: number.into(),
            name: name.into(),
            class: class.into(),
            ra,
            dec,
            mag,
            motion,
            ..Default::default()
        };
        let found = [
            one("844318", "2016 UR122", "MB>Middle", 60.01, 20.51, Some(21.7), (0.0, 1.0)),
            one("78543", "2002 RK119", "MB>Middle", 59.97, 20.5, Some(17.9), (-30.0, 0.0)),
            one("", "C/2023 A3", "Comet", 60.1, 20.4, Some(12.0), (3.0, 4.0)),
            one("4", "Vesta", "MB>Inner", 62.0, 20.5, Some(7.0), (0.0, 0.0)),
        ];
        let wcs = astrot_core::wcs::Wcs::from_meta(&solved().meta).unwrap();
        let v = in_frame(&found, 20.0, &wcs, (1000, 800));
        assert_eq!(v.iter().map(|o| o.0.name.as_str()).collect::<Vec<_>>(), ["C/2023 A3", "(78543) 2002 RK119"]);
        assert_eq!((v[0].0.kind.as_str(), v[1].0.kind.as_str()), ("Comet", "Asteroid"));
        assert!((v[0].0.motion - 5.0).abs() < 1e-9 && (v[1].0.direction - 270.0).abs() < 1e-9);
        let list: Vec<SolarObject> = v.into_iter().map(|o| o.0).collect();
        assert!(csv(&list).contains("\"(78543) 2002 RK119\",Asteroid,17.9,59.970000,20.500000,30.00,270.0"));
    }

    #[test]
    fn the_words_and_the_image_are_checked() {
        let mut e = Engine::new();
        e.image = Some(Image::new(20, 20, 1).unwrap());
        assert!(e.exec_line("solar_objects -limit=abc").is_err());
        assert!(e.exec_line("solar_objects -obscode=A").is_err());
        assert!(e.exec_line("solar_objects").unwrap_err().to_string().contains("plate solved"));
        e.image = Some(solved());
        assert!(e.exec_line("solar_objects").unwrap_err().to_string().contains("no date"));
        let img = e.image.as_mut().unwrap();
        img.meta.set("DATE-OBS", CardValue::Str("2026-01-01T00:00:00".into()), "");
        assert!((middle(&img.meta).unwrap() - 2_461_041.5).abs() < 1e-9);
        img.meta.set("DATE-END", CardValue::Str("2026-01-01T12:00:00".into()), "");
        assert!((middle(&img.meta).unwrap() - 2_461_041.75).abs() < 1e-9);
    }
}
