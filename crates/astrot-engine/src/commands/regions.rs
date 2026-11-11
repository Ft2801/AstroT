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
// -----------------------------------------------------------------------------

use std::path::Path;

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use super::stars::phot_prefs;
use crate::registry::{CommandSpec, Origin, Param, ParamKind};
use crate::words;
use crate::{Engine, Outcome};

/// One region: the corners in sky coordinates and the name the report uses.
#[derive(Debug, Clone, PartialEq)]
struct Region {
    name: String,
    /// `(ra, dec)` of every corner, in degrees, in the order they were given.
    corners: Vec<(f64, f64)>,
    /// Radius of the photometric aperture in pixels, as it was when the region was saved.
    radius: f64,
}

impl Region {
    /// Where the region is on the sky: the centre of its corners.
    fn centre(&self) -> (f64, f64) {
        if self.corners.is_empty() {
            return (0.0, 0.0);
        }
        let n = self.corners.len() as f64;
        let sin_sum: f64 = self.corners.iter().map(|(ra, _)| ra.to_radians().sin()).sum();
        let cos_sum: f64 = self.corners.iter().map(|(ra, _)| ra.to_radians().cos()).sum();
        let ra = sin_sum.atan2(cos_sum).to_degrees().rem_euclid(360.0);
        let dec = self.corners.iter().map(|(_, dec)| dec).sum::<f64>() / n;
        (ra, dec)
    }
}

/// The regions of the file: one per line, `name;ra1,dec1;ra2,dec2;...;radius`.
fn read_regions(path: &Path) -> Result<Vec<Region>> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    let mut regions = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(';').map(str::trim).collect();
        if fields.len() < 3 {
            return Err(Error::format("regions", format!("{}: line {} is not a region", path.display(), index + 1)));
        }
        let mut corners = Vec::new();
        for field in &fields[1..fields.len() - 1] {
            let mut pair = field.split(',');
            let (Some(ra), Some(dec)) = (pair.next(), pair.next()) else {
                return Err(Error::format(
                    "regions",
                    format!("{}: line {} holds a corner that is not `ra,dec`", path.display(), index + 1),
                ));
            };
            let (Ok(ra), Ok(dec)) = (ra.trim().parse::<f64>(), dec.trim().parse::<f64>()) else {
                return Err(Error::format(
                    "regions",
                    format!("{}: line {} holds a corner that is not a number", path.display(), index + 1),
                ));
            };
            corners.push((ra, dec));
        }
        let radius = fields[fields.len() - 1].parse::<f64>().unwrap_or(5.0);
        regions.push(Region { name: fields[0].to_string(), corners, radius });
    }
    if regions.is_empty() {
        return Err(Error::param("measurement_regions", format!("{} holds no region", path.display())));
    }
    Ok(regions)
}

/// The lines of the file for a list of regions.
fn regions_text(regions: &[Region]) -> String {
    let mut text = String::from("# name;ra,dec of every corner;radius\n");
    for region in regions {
        text.push_str(&region.name);
        for (ra, dec) in &region.corners {
            text.push_str(&format!(";{ra:.8},{dec:.8}"));
        }
        text.push_str(&format!(";{:.3}\n", region.radius));
    }
    text
}

/// Split the `-corners=` option: the four corners of a rectangle, or any even number of `x,y`
/// pairs, in pixels.
fn parse_corners(text: &str) -> Result<Vec<(f64, f64)>> {
    let values: Vec<f64> = text.split([',', ';', ' ']).filter(|f| !f.is_empty()).filter_map(|f| f.parse::<f64>().ok()).collect();
    if values.len() < 6 || values.len() % 2 != 0 {
        return Err(Error::param("corners", "the corners are x,y pairs: at least three of them, and one pair per corner"));
    }
    Ok(values.chunks_exact(2).map(|p| (p[0], p[1])).collect())
}

fn parse(args: &[String]) -> Result<Value> {
    let corners = words::opt(args, "corners").filter(|text| !text.is_empty()).map(parse_corners).transpose()?;
    let load = words::opt(args, "load").filter(|text| !text.is_empty()).map(str::to_string);
    if corners.is_none() && load.is_none() {
        return Err(words::usage_err(
            "measurement_regions {-corners=x1,y1,x2,y2,... -out=regions.txt | -load=regions.txt} [-name=region] [-radius=6] [-measure=table.csv]",
        ));
    }
    let radius = words::opt(args, "radius").map(|v| words::num(v, "radius")).transpose()?.unwrap_or(6.0);
    if radius <= 0.0 {
        return Err(Error::param("radius", "the aperture radius is positive"));
    }
    Ok(json!({
        "corners": corners.map(|c| c.into_iter().flat_map(|(x, y)| [json!(x), json!(y)]).collect::<Vec<_>>()),
        "load": load,
        "name": words::opt(args, "name").unwrap_or("region"),
        "radius": radius,
        "out": words::opt(args, "out").unwrap_or("regions.txt"),
        "measure": words::opt(args, "measure").unwrap_or("regions.csv"),
    }))
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let radius = p.get("radius").and_then(Value::as_f64).unwrap_or(6.0);
    let wcs = {
        let img = e.image()?;
        astrot_core::wcs::Wcs::from_meta(&img.meta)
    };
    let Some(wcs) = wcs else {
        return Err(Error::param("measurement_regions", "the frame carries no world solution: plate solve it first"));
    };
    let mut messages = Vec::new();
    let saved = match (p.get("corners").and_then(Value::as_array), p.get("load").and_then(Value::as_str)) {
        (Some(corners), _) => {
            let numbers: Vec<f64> = corners.iter().filter_map(Value::as_f64).collect();
            if numbers.len() != corners.len() || numbers.len() % 2 != 0 {
                return Err(Error::param("corners", "every corner is an x,y pair"));
            }
            let mut sky = Vec::with_capacity(numbers.len() / 2);
            for pair in numbers.chunks_exact(2) {
                let (x, y) = (pair[0], pair[1]);
                let point = wcs
                    .pixel_to_world([x, y])
                    .ok_or_else(|| Error::param("corners", format!("the corner ({x}, {y}) has no world position")))?;
                sky.push((point[0], point[1]));
            }
            let name = p.get("name").and_then(Value::as_str).unwrap_or("region").to_string();
            let region = Region { name, corners: sky, radius };
            let out = e.resolve(p.get("out").and_then(Value::as_str).unwrap_or("regions.txt"));
            std::fs::write(&out, regions_text(std::slice::from_ref(&region)).as_bytes()).map_err(|err| Error::io(&out, err))?;
            messages.push(format!(
                "measurement_regions: the region of {} sky positions is stored in {}",
                region.corners.len(),
                out.display()
            ));
            vec![region]
        }
        (None, Some(file)) => {
            let path = e.resolve(file);
            let regions = read_regions(&path)?;
            messages.push(format!("measurement_regions: {} regions read from {}", regions.len(), path.display()));
            regions
        }
        (None, None) => return Err(Error::param("measurement_regions", "nothing to do")),
    };
    // Measure every region whose centre lands on the frame.
    let prefs = phot_prefs(e);
    let (outer, inner) = (prefs.outer, prefs.inner);
    let mut rows = Vec::new();
    let mut centre_pixels = Vec::new();
    for region in &saved {
        let (ra, dec) = region.centre();
        match wcs.world_to_pixel(ra, dec) {
            Some(pixel)
                if pixel[0] >= 0.0 && pixel[1] >= 0.0 && pixel[0] < e.image()?.width() as f64 && pixel[1] < e.image()?.height() as f64 =>
            {
                centre_pixels.push((region.name.clone(), ra, dec, pixel, region.radius.max(radius)));
            }
            _ => messages.push(format!("measurement_regions: {} is outside the frame", region.name)),
        }
    }
    if centre_pixels.is_empty() {
        return Err(Error::param("measurement_regions", "no region lands on the frame"));
    }
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let plane: Vec<f32> = (0..w * h)
        .map(|i| {
            if c >= 3 {
                0.2126 * img.get(i % w, i / w, 0).unwrap_or(0.0)
                    + 0.7152 * img.get(i % w, i / w, 1).unwrap_or(0.0)
                    + 0.0722 * img.get(i % w, i / w, 2).unwrap_or(0.0)
            } else {
                img.get(i % w, i / w, 0).unwrap_or(0.0)
            }
        })
        .collect();
    let xs: Vec<f64> = crate::parx::map_collect(&centre_pixels[..], |r| r.3[0]);
    let ys: Vec<f64> = crate::parx::map_collect(&centre_pixels[..], |r| r.3[1]);
    let apertures: Vec<f64> = crate::parx::map_collect(&centre_pixels[..], |r| r.4);
    let inners: Vec<f64> = crate::parx::map_collect(&centre_pixels[..], |_| inner.max(0.0));
    let outers: Vec<f64> = crate::parx::map_collect(&centre_pixels[..], |_| outer);
    let flux = astrot_ops::photometry::aperture_photometry_mono(&plane, w, h, &xs, &ys, &apertures, &inners, &outers);
    let mut table = String::from("region,ra,dec,x,y,radius,flux,mag\n");
    for (index, (name, ra, dec, pixel, aperture)) in centre_pixels.iter().enumerate() {
        let value = flux[index];
        let mag = if value > 0.0 { -2.5 * value.log10() } else { f64::NAN };
        table.push_str(&format!("{name},{ra:.8},{dec:.8},{:.3},{:.3},{aperture:.2},{value:.6},{:.4}\n", pixel[0], pixel[1], mag));
        rows.push(json!({ "name": name, "ra": ra, "dec": dec, "x": pixel[0], "y": pixel[1], "flux": value, "mag": mag }));
    }
    let out = e.resolve(p.get("measure").and_then(Value::as_str).unwrap_or("regions.csv"));
    std::fs::write(&out, table.as_bytes()).map_err(|err| Error::io(&out, err))?;
    messages.push(format!("measurement_regions: {} regions measured, table in {}", rows.len(), out.display()));
    if !messages.iter().any(|m| m.contains("outside")) {
        messages.push(format!("measurement_regions: every stored region was found on this frame of {w}x{h} pixels"));
    }
    let mut outcome = Outcome::msg(messages.join("\n"));
    outcome.data = Some(json!({ "regions": rows, "table": out.display().to_string() }));
    Ok(outcome)
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "corners",
            label: "Corners (px)",
            kind: ParamKind::Text { default: "", multiline: false },
            tooltip: "x,y pairs of the corners of the region on this frame; empty reads a stored file",
        },
        Param {
            key: "load",
            label: "Stored regions",
            kind: ParamKind::Path { optional: true },
            tooltip: "The file of regions to measure on this frame",
        },
        Param {
            key: "name",
            label: "Name",
            kind: ParamKind::Text { default: "region", multiline: false },
            tooltip: "Name of the region being stored",
        },
        Param {
            key: "radius",
            label: "Aperture radius (px)",
            kind: ParamKind::Float { min: 0.5, max: 100.0, default: 6.0, step: 0.5, decimals: 2 },
            tooltip: "Radius of the photometric aperture measured inside the region",
        },
        Param {
            key: "out",
            label: "Region file",
            kind: ParamKind::Path { optional: false },
            tooltip: "Where the sky positions of the region are stored",
        },
        Param {
            key: "measure",
            label: "Measurement table",
            kind: ParamKind::Path { optional: false },
            tooltip: "Where the measured regions are written",
        },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "measurement_regions",
        aliases: &[],
        usage: "measurement_regions {-corners=x1,y1,x2,y2,... -out=regions.txt | -load=regions.txt} [-name=region] [-radius=6] [-measure=table.csv]",
        summary: "Regions stored in sky coordinates and measured again on any plate-solved frame",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: params(),
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    /// A frame with a world solution of one arcsecond per pixel, north up: 1 degree wide and
    /// high, 3600 pixels, centred on a point of the sky.
    fn solved_frame(stars: &[(f64, f64, f64)]) -> Image {
        let size = 256usize;
        let mut img = Image::filled(size, size, 1, 0.01).unwrap();
        for &(cx, cy, peak) in stars {
            for y in 0..size {
                for x in 0..size {
                    let dx = x as f64 - cx;
                    let dy = y as f64 - cy;
                    let value = peak * (-(dx * dx + dy * dy) / (2.0 * 2.0 * 2.0)).exp();
                    let old = img.get(x, y, 0).unwrap_or(0.0);
                    let _ = img.set(x, y, 0, (f64::from(old) + value) as f32);
                }
            }
        }
        let mut meta = astrot_core::Metadata::default();
        meta.set("CRPIX1", CardValue::Real(size as f64 / 2.0), "reference pixel");
        meta.set("CRPIX2", CardValue::Real(size as f64 / 2.0), "reference pixel");
        meta.set("CRVAL1", CardValue::Real(150.0), "reference right ascension");
        meta.set("CRVAL2", CardValue::Real(20.0), "reference declination");
        // 1 arcsecond per pixel: the CD matrix of a north-up frame.
        meta.set("CD1_1", CardValue::Real(-1.0 / 3600.0), "scale");
        meta.set("CD1_2", CardValue::Real(0.0), "rotation");
        meta.set("CD2_1", CardValue::Real(0.0), "rotation");
        meta.set("CD2_2", CardValue::Real(1.0 / 3600.0), "scale");
        img.meta = meta;
        img
    }

    #[test]
    fn a_region_stored_on_one_frame_is_measured_on_the_next() {
        let dir = std::env::temp_dir().join(format!("astrot_regions_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(solved_frame(&[(120.0, 100.0, 0.8)]));
        // A rectangle of the frame around the star, stored in sky coordinates.
        e.exec_line("measurement_regions -corners=100,80,140,80,140,120,100,120 -name=star-a -radius=5 -out=regions.txt")
            .expect("the region is stored");
        let stored = std::fs::read_to_string(dir.join("regions.txt")).unwrap();
        let first = stored.lines().nth(1).unwrap().to_string();
        assert!(first.starts_with("star-a;"), "{first}");
        // The same frame gives the centre back within a hundredth of a pixel.
        let out = e.exec_line("measurement_regions -load=regions.txt -measure=table.csv").expect("the region is measured");
        let data = out.data.expect("a result");
        let region = &data["regions"][0];
        assert_eq!(region["name"], json!("star-a"));
        let (x, y) = (region["x"].as_f64().unwrap(), region["y"].as_f64().unwrap());
        assert!((x - 120.0).abs() < 0.01 && (y - 100.0).abs() < 0.01, "({x}, {y})");
        let mag = region["mag"].as_f64().unwrap();
        // The aperture carries the flux of the star (2 pi sigma^2 peak = 40.2).
        assert!(mag < -3.0 && mag > -5.0, "{mag}");
        let table = std::fs::read_to_string(dir.join("table.csv")).unwrap();
        assert!(table.starts_with("region,ra,dec,x,y,radius,flux,mag\n"), "{table}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_without_a_world_solution_or_a_region_outside_is_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(32, 32, 1, 0.0).unwrap());
        let err = e.exec_line("measurement_regions -corners=1,1,2,2,3,3").expect_err("no world solution");
        assert!(err.to_string().contains("world solution"), "{err}");
        e.image = Some(solved_frame(&[]));
        assert!(e.exec_line("measurement_regions -corners=1,1").is_err());
        assert!(e.exec_line("measurement_regions").is_err());
    }
}
