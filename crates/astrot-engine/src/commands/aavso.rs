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

use crate::registry::{CommandSpec, Origin, Param, ParamKind};
use crate::words;
use crate::{Engine, Outcome};

/// One row of the file: what the export needs of a measurement.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Point {
    jd: f64,
    mag: f64,
    err: Option<f64>,
}

/// The rows of a light curve file, in the order they are stored.
fn read_points(path: &Path) -> Result<Vec<Point>> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    let mut points = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Comma or space separated, `.dat` and `.csv` alike.
        let fields: Vec<&str> = line.split([',', ';', ' ', '\t']).filter(|f| !f.is_empty()).collect();
        let number = |i: usize| fields.get(i).and_then(|f| f.parse::<f64>().ok());
        let (Some(jd), Some(mag)) = (number(0), number(1)) else {
            return Err(Error::format("AAVSO", format!("{}: line {} is not a measurement", path.display(), index + 1)));
        };
        points.push(Point { jd, mag, err: number(2).filter(|v| *v > 0.0) });
    }
    if points.is_empty() {
        return Err(Error::param("aavso_export", format!("{} holds no measurement", path.display())));
    }
    Ok(points)
}

/// A right ascension in degrees as the AAVSO header wants it, `HH:MM:SS.SS` on a 24 hour clock.
fn header_ra(ra: f64) -> String {
    let hours = ra.rem_euclid(360.0) / 15.0;
    let (hh, rest) = (hours.floor(), (hours - hours.floor()) * 60.0);
    let (mm, ss) = (rest.floor(), (rest - rest.floor()) * 60.0);
    // The seconds carry two decimals: a rounded 60.00 belongs to the next minute.
    let (ss, mm, hh) = if ss >= 59.995 { (0.0, mm + 1.0, hh) } else { (ss, mm, hh) };
    let (mm, hh) = if mm >= 60.0 { (0.0, hh + 1.0) } else { (mm, hh) };
    format!("{:02.0}:{:02.0}:{:05.2}", hh % 24.0, mm, ss)
}

/// A declination in degrees as the AAVSO header wants it, `+DD:MM:SS.S` with the sign always
/// given.
fn header_dec(dec: f64) -> String {
    let sign = if dec < 0.0 { '-' } else { '+' };
    let d = dec.abs();
    let (dd, rest) = (d.floor(), (d - d.floor()) * 60.0);
    let (mm, ss) = (rest.floor(), (rest - rest.floor()) * 60.0);
    let (ss, mm, dd) = if ss >= 59.95 { (0.0, mm + 1.0, dd) } else { (ss, mm, dd) };
    let (mm, dd) = if mm >= 60.0 { (0.0, dd + 1.0) } else { (mm, dd) };
    format!("{sign}{:02.0}:{:02.0}:{:04.1}", dd, mm, ss)
}

/// One row of the extended format, with the column order the AAVSO fixes.
#[allow(clippy::too_many_arguments)]
fn row(p: &Point, name: &str, filter: &str, chart: &str, kname: &str, kmag: Option<f64>) -> String {
    let number = |v: Option<f64>, digits: usize| match v {
        Some(value) if value.is_finite() => format!("{value:.digits$}"),
        _ => "na".to_string(),
    };
    let fields = [
        clean(name),
        number(Some(p.jd), 5),
        number(Some(p.mag), 3),
        number(p.err, 3),
        clean(filter),
        // TRANS: no colour term is applied, which is what `NO` states.
        "NO".to_string(),
        // MTYPE: a standard magnitude.
        "STD".to_string(),
        // CNAME/CMAG: the ensemble of comparison stars carries no single magnitude.
        "ENSEMBLE".to_string(),
        "na".to_string(),
        clean(kname),
        number(kmag, 3),
        // AMASS: not computed, the airmass of the frame is not part of the light curve.
        "na".to_string(),
        // GROUP and CHART.
        "na".to_string(),
        clean(chart),
        // NOTES may not hold the delimiter.
        "MAG via ensemble ZP: m = m_inst + ZP".to_string(),
    ];
    fields.join(",")
}

/// A field of the file never carries the delimiter, and an empty one is `na` as the format asks
/// (`aavso_field` of Siril 1.5).
fn clean(field: &str) -> String {
    let f = field.trim();
    if f.is_empty() { "na".to_string() } else { f.replace(',', ";") }
}

fn parse(args: &[String]) -> Result<Value> {
    let positionals: Vec<String> = args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    let Some(input) = positionals.first() else {
        return Err(words::usage_err(
            "aavso_export lightcurve [-target=name] -ra=deg -dec=deg [-obscode=XXX] [-filter=CV] [-chart=id] [-kname=name] [-kmag=mag] [-out=file]",
        ));
    };
    let number = |key: &str| -> Result<Option<f64>> { words::opt(args, key).map(|v| words::num(v, key)).transpose() };
    Ok(json!({
        "input": input,
        "target": words::opt(args, "target").unwrap_or("TARGET"),
        "ra": number("ra")?,
        "dec": number("dec")?,
        "obscode": words::opt(args, "obscode").unwrap_or("XXX"),
        "filter": words::opt(args, "filter").unwrap_or("CV"),
        "chart": words::opt(args, "chart").unwrap_or("na"),
        "kname": words::opt(args, "kname").unwrap_or("na"),
        "kmag": number("kmag")?,
        "obstype": words::opt(args, "obstype").unwrap_or("CCD"),
        "out": words::opt(args, "out").unwrap_or("aavso_report.txt"),
    }))
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let input = p.get("input").and_then(Value::as_str).unwrap_or_default();
    let (Some(ra), Some(dec)) = (p.get("ra").and_then(Value::as_f64), p.get("dec").and_then(Value::as_f64)) else {
        return Err(Error::param("aavso_export", "the target coordinates are required: pass -ra= and -dec= in degrees"));
    };
    if !ra.is_finite() || !dec.is_finite() || !(-90.0..=90.0).contains(&dec) {
        return Err(Error::param("aavso_export", "the coordinates are not a point of the sky"));
    }
    let path = e.resolve(input);
    let points = read_points(&path)?;
    let target = p.get("target").and_then(Value::as_str).unwrap_or("TARGET");
    let filter = p.get("filter").and_then(Value::as_str).unwrap_or("CV");
    let chart = p.get("chart").and_then(Value::as_str).unwrap_or("na");
    let kname = p.get("kname").and_then(Value::as_str).unwrap_or("na");
    let kmag = p.get("kmag").and_then(Value::as_f64);
    let mut text = String::from("#TYPE=EXTENDED\n");
    text.push_str(&format!("#OBSCODE={}\n", p.get("obscode").and_then(Value::as_str).unwrap_or("XXX")));
    text.push_str(&format!("#SOFTWARE=AstroT v{}\n", env!("CARGO_PKG_VERSION")));
    text.push_str("#DELIM=,\n#DATE=JD\n");
    text.push_str(&format!("#OBSTYPE={}\n", p.get("obstype").and_then(Value::as_str).unwrap_or("CCD")));
    text.push_str(&format!("#RA={}\n", header_ra(ra)));
    text.push_str(&format!("#DEC={}\n", header_dec(dec)));
    text.push_str("#NAME,DATE,MAG,MERR,FILT,TRANS,MTYPE,CNAME,CMAG,KNAME,KMAG,AMASS,GROUP,CHART,NOTES\n");
    for point in &points {
        text.push_str(&row(point, target, filter, chart, kname, kmag));
        text.push('\n');
    }
    let out = e.resolve(p.get("out").and_then(Value::as_str).unwrap_or("aavso_report.txt"));
    std::fs::write(&out, text.as_bytes()).map_err(|err| Error::io(&out, err))?;
    let mut outcome = Outcome::msg(format!(
        "aavso_export: {} measurements of {target} written to {} ({}, chart {chart})",
        points.len(),
        out.display(),
        header_ra(ra)
    ));
    outcome.data = Some(json!({
        "rows": points.len(),
        "path": out.display().to_string(),
        "ra": header_ra(ra),
        "dec": header_dec(dec),
    }));
    Ok(outcome)
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "input",
            label: "Light curve",
            kind: ParamKind::Path { optional: false },
            tooltip: "The light curve of the session or any file whose first three fields per row are the Julian date, the magnitude and the error",
        },
        Param {
            key: "target",
            label: "Target name",
            kind: ParamKind::Text { default: "TARGET", multiline: false },
            tooltip: "The AAVSO designation of the star, which the NAME column repeats",
        },
        Param {
            key: "ra",
            label: "Right ascension",
            kind: ParamKind::Float { min: 0.0, max: 360.0, default: 0.0, step: 0.5, decimals: 4 },
            tooltip: "Right ascension of the target in degrees",
        },
        Param {
            key: "dec",
            label: "Declination",
            kind: ParamKind::Float { min: -90.0, max: 90.0, default: 0.0, step: 0.5, decimals: 4 },
            tooltip: "Declination of the target in degrees",
        },
        Param {
            key: "obscode",
            label: "Observer code",
            kind: ParamKind::Text { default: "XXX", multiline: false },
            tooltip: "The AAVSO code of the observer",
        },
        Param {
            key: "filter",
            label: "Filter",
            kind: ParamKind::Text { default: "CV", multiline: false },
            tooltip: "The AAVSO filter code of the measurement: CV, V, B, TG, TR, TB",
        },
        Param {
            key: "chart",
            label: "Chart",
            kind: ParamKind::Text { default: "na", multiline: false },
            tooltip: "The chart the comparison stars come from",
        },
        Param {
            key: "kname",
            label: "Check star",
            kind: ParamKind::Text { default: "na", multiline: false },
            tooltip: "Designation of the check star",
        },
        Param {
            key: "kmag",
            label: "Check magnitude",
            kind: ParamKind::Float { min: -30.0, max: 40.0, default: 0.0, step: 0.01, decimals: 3 },
            tooltip: "Catalogue magnitude of the check star; 0 leaves the column at na",
        },
        Param { key: "out", label: "Output file", kind: ParamKind::Path { optional: false }, tooltip: "Where the report is written" },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "aavso_export",
        aliases: &[],
        usage: "aavso_export lightcurve [-target=name] -ra=deg -dec=deg [-obscode=XXX] [-filter=CV] [-chart=id] [-kname=name] [-kmag=mag] [-out=file]",
        summary: "Export a light curve in the AAVSO Extended file format",
        origins: &[Origin::Toolkit],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: params(),
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[allow(clippy::unnecessary_to_owned)] // the assertions read the fixtures field by field
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_aavso_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_header_carries_the_coordinates_in_the_sexagesimal_form() {
        assert_eq!(header_ra(150.0), "10:00:00.00");
        assert_eq!(header_ra(0.0), "00:00:00.00");
        assert_eq!(header_dec(-5.39), "-05:23:24.0");
        assert_eq!(header_dec(20.0), "+20:00:00.0");
        // A rounded 60.00 rolls into the next minute instead of printing sixty seconds.
        assert_eq!(header_ra(15.0 - 1e-5), "01:00:00.00");
        assert_eq!(header_dec(-89.999_999), "-90:00:00.0");
    }

    #[test]
    fn a_light_curve_becomes_an_aavso_report() {
        let dir = scratch("report");
        let curve = dir.join("light_curve.dat");
        std::fs::write(&curve, "#Variable star, 12 comps\n# JD_UT V-C err\n2460000.500000 12.3456 0.0120\n2460001.500000 12.4000 0.0150\n")
            .unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let out = e
            .exec_words(
                &[
                    "aavso_export",
                    "light_curve.dat",
                    "-target=RR Lyr",
                    "-ra=291.366",
                    "-dec=42.7839",
                    "-obscode=A123",
                    "-filter=CV",
                    "-chart=12345",
                    "-out=report.txt",
                ]
                .map(str::to_string)
                .to_vec(),
            )
            .expect("the export runs");
        let text = std::fs::read_to_string(dir.join("report.txt")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "#TYPE=EXTENDED");
        assert_eq!(lines[1], "#OBSCODE=A123");
        assert!(lines[2].starts_with("#SOFTWARE=AstroT v"));
        assert_eq!(lines[3], "#DELIM=,");
        assert_eq!(lines[4], "#DATE=JD");
        assert_eq!(lines[5], "#OBSTYPE=CCD");
        assert_eq!(lines[6], "#RA=19:25:27.84");
        assert_eq!(lines[7], "#DEC=+42:47:02.0");
        assert_eq!(lines[8], "#NAME,DATE,MAG,MERR,FILT,TRANS,MTYPE,CNAME,CMAG,KNAME,KMAG,AMASS,GROUP,CHART,NOTES");
        assert_eq!(
            lines[9],
            "RR Lyr,2460000.50000,12.346,0.012,CV,NO,STD,ENSEMBLE,na,na,na,na,na,12345,MAG via ensemble ZP: m = m_inst + ZP"
        );
        assert_eq!(lines.len(), 11);
        assert!(out.messages[0].contains("2 measurements"), "{:?}", out.messages);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_coordinate_or_a_missing_measurement_is_refused() {
        let dir = scratch("errors");
        let curve = dir.join("c.csv");
        std::fs::write(&curve, "#jd,mag\n").unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let err = e.exec_words(&["aavso_export", "c.csv", "-ra=10"].map(str::to_string).to_vec()).expect_err("no declination");
        assert!(err.to_string().contains("-dec="), "{err}");
        std::fs::write(&curve, "not,a,measurement\n").unwrap();
        let err = e.exec_words(&["aavso_export", "c.csv", "-ra=10", "-dec=10"].map(str::to_string).to_vec()).expect_err("no rows");
        assert!(err.to_string().contains("line 1"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
