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

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use astrot_core::{Error, Result};
use astrot_ops::catalog::{self, Entry};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChartParams {
    ra: f64,
    dec: f64,
    fov: f64,
    mag: Option<f64>,
    size: usize,
    catalog: String,
    dir: Option<String>,
    out: String,
}

const USAGE: &str = "finder_chart -ra=deg -dec=deg [-fov=deg] [-mag=12] [-size=800] [-catalog=all] [-dir=data folder] [-out=chart.svg]";

fn parse(args: &[String]) -> Result<Value> {
    let mut p = ChartParams {
        ra: f64::NAN,
        dec: f64::NAN,
        fov: 2.0,
        mag: Some(12.0),
        size: 800,
        catalog: "all".into(),
        dir: None,
        out: "finder_chart.svg".into(),
    };
    for a in args {
        if !a.starts_with('-') {
            return Err(words::usage_err(USAGE));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "ra" => p.ra = words::num(words::opt(args, "ra").unwrap_or("0"), "ra")?,
            "dec" => p.dec = words::num(words::opt(args, "dec").unwrap_or("0"), "dec")?,
            "fov" => p.fov = words::num(words::opt(args, "fov").unwrap_or("2"), "fov")?,
            "mag" => p.mag = Some(words::num(words::opt(args, "mag").unwrap_or("12"), "mag")?),
            "size" => p.size = words::int(words::opt(args, "size").unwrap_or("800"), "size")?.clamp(128, 8192) as usize,
            "catalog" | "cat" => p.catalog = words::opt(args, key).unwrap_or("all").to_ascii_lowercase(),
            "dir" => p.dir = words::opt(args, "dir").map(str::to_string),
            "out" => p.out = words::opt(args, "out").unwrap_or("finder_chart.svg").to_string(),
            _ => return Err(Error::param("finder_chart", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if !(0.0..=360.0).contains(&p.ra) || !(-90.0..=90.0).contains(&p.dec) {
        return Err(words::usage_err(USAGE));
    }
    if !(0.001..=180.0).contains(&p.fov) {
        return Err(Error::param("finder_chart", "-fov is a number of degrees between 0.001 and 180"));
    }
    if p.catalog != "all" && catalog::file_of(&p.catalog).is_none() {
        return Err(Error::param("finder_chart", format!("-catalog={}, it is one of all, {}", p.catalog, catalog::NAMES.join(", "))));
    }
    ser(&p)
}

fn data_folder(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return Some(PathBuf::from(dir));
    }
    astrot_core::datadir::find("messier.csv").and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Gnomonic projection around the centre, in pixels. Returns `None` beyond ninety degrees.
fn project(ra: f64, dec: f64, ra0: f64, dec0: f64, scale: f64, half: f64) -> Option<(f64, f64)> {
    let (d, d0) = (dec.to_radians(), dec0.to_radians());
    let dra = (ra - ra0).to_radians();
    let cos_c = d0.sin() * d.sin() + d0.cos() * d.cos() * dra.cos();
    if cos_c <= 0.0 {
        return None;
    }
    let x = d.cos() * dra.sin() / cos_c;
    let y = (d0.cos() * d.sin() - d0.sin() * d.cos() * dra.cos()) / cos_c;
    Some((half - x * scale, half - y * scale))
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ChartParams = de(v)?;
    let Some(dir) = data_folder(p.dir.as_deref()) else {
        return Err(Error::param("finder_chart", "the catalogues are not installed: pass -dir=<data folder>"));
    };
    let names: Vec<&str> = if p.catalog == "all" {
        catalog::NAMES.iter().copied().filter(|n| *n != "pgc" && *n != "constellationsnames").collect()
    } else {
        catalog::NAMES.iter().copied().filter(|n| *n == p.catalog).collect()
    };
    let mut rows: Vec<(String, Entry)> = Vec::new();
    for name in &names {
        let Ok(entries) = catalog::load(name, &dir) else { continue };
        for (_, entry) in catalog::cone_search(&entries, p.ra, p.dec, p.fov / 2.0) {
            if p.mag.map(|limit| entry.mag.map(|m| m <= limit).unwrap_or(true)).unwrap_or(true) {
                rows.push(((*name).to_string(), entry));
            }
        }
    }
    crate::parx::sort_stable(&mut rows[..], |a, b| a.1.mag.unwrap_or(99.0).total_cmp(&b.1.mag.unwrap_or(99.0)));
    let size = p.size as f64;
    let scale = (size / 2.0) / (p.fov.to_radians() / 2.0).tan();
    let mut svg = String::new();
    let _ = write!(svg, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\">");
    let _ = write!(svg, "<rect width=\"{size}\" height=\"{size}\" fill=\"white\" stroke=\"black\"/>");
    let mut circles = 0usize;
    for (catalogue, entry) in &rows {
        let Some((x, y)) = project(entry.ra, entry.dec, p.ra, p.dec, scale, size / 2.0) else { continue };
        if !(4.0..=size - 4.0).contains(&x) || !(4.0..=size - 4.0).contains(&y) {
            continue;
        }
        let is_star = entry.kind == catalog::Kind::Star;
        let radius = if is_star {
            (7.0 - entry.mag.unwrap_or(6.0) * 0.5).clamp(1.6, 6.0)
        } else {
            let d_px = entry.diameter_arcmin.unwrap_or(0.0) / 60.0 * scale;
            (d_px / 2.0).clamp(4.0, 120.0)
        };
        let colour = if is_star {
            "#c0a000"
        } else if catalogue == "celestial" {
            "#2050c0"
        } else {
            "#106010"
        };
        let _ =
            write!(svg, "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{radius:.2}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.2\"/>");
        circles += 1;
        if !is_star || radius >= 4.0 {
            let label = entry.name.replace('&', "and").replace('<', "(").replace('>', ")");
            let _ = write!(
                svg,
                "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"sans-serif\" font-size=\"11\" fill=\"#202020\">{label}</text>",
                x + radius + 2.0,
                y + 4.0
            );
        }
    }
    // Compass: north up, east to the left for a normal (not mirrored) view of the sky.
    let _ = write!(svg, "<line x1=\"40\" y1=\"70\" x2=\"40\" y2=\"30\" stroke=\"black\" stroke-width=\"1.5\" marker-end=\"url(#arrow)\"/>");
    let _ = write!(svg, "<text x=\"40\" y=\"86\" font-family=\"sans-serif\" font-size=\"14\" text-anchor=\"middle\">N</text>");
    let _ = write!(svg, "<line x1=\"26\" y1=\"44\" x2=\"66\" y2=\"44\" stroke=\"black\" stroke-width=\"1.5\"/>");
    let _ = write!(svg, "<text x=\"20\" y=\"48\" font-family=\"sans-serif\" font-size=\"14\" text-anchor=\"middle\">E</text>");
    // Scale bar: the round number of arcminutes that fits in a tenth of the side.
    let arcmin_px = (p.fov * 60.0) / size;
    let want = arcmin_px * size / 8.0;
    let step = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0].into_iter().find(|s| *s >= want).unwrap_or(600.0);
    let bar = step / arcmin_px;
    let y = size - 40.0;
    let _ = write!(svg, "<line x1=\"40\" y1=\"{y}\" x2=\"{:.2}\" y2=\"{y}\" stroke=\"black\" stroke-width=\"3\"/>", 40.0 + bar);
    let _ = write!(svg, "<text x=\"40\" y=\"{:.2}\" font-family=\"sans-serif\" font-size=\"12\">{step:.0}'</text>", y - 8.0);
    let _ = write!(
        svg,
        "<text x=\"{:.1}\" y=\"24\" font-family=\"sans-serif\" font-size=\"14\" text-anchor=\"middle\">RA {:.3} Dec {:+.3}  FOV {:.3} deg</text>",
        size / 2.0,
        p.ra,
        p.dec,
        p.fov
    );
    svg.push_str("</svg>");
    let target = e.resolve(&p.out);
    std::fs::write(&target, svg).map_err(|err| Error::param("finder_chart", format!("could not write {}: {err}", target.display())))?;
    Ok(Outcome::msg(format!(
        "finder_chart: {circles} objects in the {:.3} degree field around RA {:.4} Dec {:+.4} written to {}",
        p.fov,
        p.ra,
        p.dec,
        target.display()
    )))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "finder_chart",
        aliases: &[],
        usage: USAGE,
        summary: "Draw the catalogue overlay of a finder chart (DSO circles, star sizes, compass, scale bar) as an SVG",
        origins: &[Origin::Toolkit],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> String {
        format!("{}/../../data", env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn the_chart_of_a_known_field_names_its_objects_and_draws_the_compass() {
        let dir = std::env::temp_dir().join(format!("astrot-chart-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("m42.svg");
        let mut e = Engine::new();
        let line = format!("finder_chart -ra=83.82 -dec=-5.39 -fov=1.5 -mag=8 -dir={} -out={}", data(), out.display());
        let outcome = e.exec_line(&line).expect("the chart");
        assert!(outcome.messages[0].contains("objects in the"), "{:?}", outcome.messages);
        let svg = std::fs::read_to_string(&out).expect("the svg");
        assert!(svg.contains(">M42<"), "the nebula is labelled");
        assert!(svg.contains(">N<") && svg.contains(">E<"), "the compass is drawn");
        assert!(svg.contains("'</text>"), "the scale bar carries its value");
        assert!(svg.matches("<circle").count() >= 1);
    }

    #[test]
    fn a_chart_outside_the_sky_is_refused() {
        let mut e = Engine::new();
        let err = e.exec_line("finder_chart -ra=10 -dec=95").expect_err("the position");
        assert!(err.to_string().contains("finder_chart"), "{err}");
        let err = e.exec_line("finder_chart -ra=10 -dec=20 -fov=0").expect_err("the fov");
        assert!(err.to_string().contains("degrees"), "{err}");
    }

    #[test]
    fn the_projection_puts_the_centre_at_the_middle_of_the_frame() {
        let (x, y) = project(83.82, -5.39, 83.82, -5.39, 1000.0, 400.0).expect("the centre");
        assert!((x - 400.0).abs() < 1e-9 && (y - 400.0).abs() < 1e-9, "{x} {y}");
        let (x, _) = project(83.92, -5.39, 83.82, -5.39, 1000.0, 400.0).expect("east");
        assert!(x < 400.0, "east is left when north is up: {x}");
    }
}
