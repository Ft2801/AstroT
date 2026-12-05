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

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin, Param, ParamKind};
use crate::words;
use crate::{Engine, Outcome};

/// Arcseconds per second of the field rotation of an alt-azimuth mount, signed: positive when the
/// field turns one way, negative when it turns the other, `None` at the zenith.
pub fn rotation_rate(lat: f64, az: f64, alt: f64) -> Option<f64> {
    let cos_alt = alt.to_radians().cos();
    if cos_alt.abs() < 1e-9 {
        return None;
    }
    Some(15.04 * lat.to_radians().cos() * az.to_radians().cos() / cos_alt)
}

/// The longest exposure whose corner moves by at most `max_pixels`, in seconds.
pub fn max_exposure(lat: f64, az: f64, alt: f64, sensor: (f64, f64), pitch_um: f64, max_pixels: f64) -> Option<f64> {
    let rate = rotation_rate(lat, az, alt)?.abs();
    if rate < 1e-12 || pitch_um <= 0.0 {
        return None;
    }
    let half_diagonal_um = (sensor.0 * sensor.0 + sensor.1 * sensor.1).sqrt() * 0.5 * 1000.0;
    let radius_pixels = half_diagonal_um / pitch_um;
    let degrees_per_second = rate / 3600.0;
    Some(max_pixels / ((std::f64::consts::TAU / 360.0) * radius_pixels * degrees_per_second))
}

/// Parse an ISO date and time (`2026-01-31T22:15:00Z`, the `Z` optional) into Unix seconds.
fn parse_utc(text: &str) -> Result<f64> {
    let cleaned = text.trim_end_matches('Z');
    let (date, time) = cleaned.split_once('T').or_else(|| cleaned.split_once(' ')).unwrap_or((cleaned, "00:00:00"));
    let mut d = date.split('-');
    let (Some(year), Some(month), Some(day)) = (d.next(), d.next(), d.next()) else {
        return Err(Error::param("date", format!("`{text}` is not a date, expected YYYY-MM-DDThh:mm:ss")));
    };
    let number = |s: &str| s.parse::<f64>().ok();
    let (Some(year), Some(month), Some(day)) = (number(year), number(month), number(day)) else {
        return Err(Error::param("date", format!("`{text}` is not a date")));
    };
    let mut t = time.split(':');
    let (h, m, s) =
        (t.next().and_then(number).unwrap_or(0.0), t.next().and_then(number).unwrap_or(0.0), t.next().and_then(number).unwrap_or(0.0));
    // Days since the Unix epoch from the civil date (Howard Hinnant's algorithm).
    let (y, mth) = if month <= 2.0 { (year - 1.0, month + 12.0) } else { (year, month) };
    let y = y as i64;
    let mth = mth as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (mth + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Ok(days as f64 * 86_400.0 + h * 3600.0 + m * 60.0 + s)
}

fn parse(args: &[String]) -> Result<Value> {
    let number = |key: &str| -> Result<Option<f64>> { words::opt(args, key).map(|v| words::num(v, key)).transpose() };
    let lat = number("lat")?.unwrap_or(45.0);
    if !(-90.0..=90.0).contains(&lat) {
        return Err(Error::param("lat", "the latitude of a place is between -90 and 90 degrees"));
    }
    let az = number("az")?;
    let alt = number("alt")?;
    let ra = number("ra")?;
    let dec = number("dec")?;
    if az.is_some() != alt.is_some() {
        return Err(Error::param("az", "the azimuth and the altitude come together, or the position follows from -ra= and -dec="));
    }
    let explicit_mode = words::opt(args, "mode");
    if let Some(m) = explicit_mode
        && !matches!(m, "altaz" | "radec")
    {
        return Err(Error::param("mode", format!("unknown mode {m}; expected altaz or radec")));
    }
    if az.is_none() && (ra.is_none() || dec.is_none()) {
        return Err(words::usage_err(
            "field_rotation [-lat=45] {-az=0 -alt=45 | -ra=deg -dec=deg [-lon=deg] [-date=YYYY-MM-DDThh:mm:ss]} [-exposure=600] [-sw=36] [-sh=24] [-pitch=3.76] [-maxpix=1]",
        ));
    }
    let mode = explicit_mode.unwrap_or(if az.is_some() { "altaz" } else { "radec" });
    Ok(json!({
        "mode": mode,
        "lat": lat,
        "az": az,
        "alt": alt,
        "ra": ra,
        "dec": dec,
        "lon": number("lon")?.unwrap_or(0.0),
        "date": words::opt(args, "date").map(str::to_string),
        "exposure": number("exposure")?.unwrap_or(600.0),
        "sw": number("sw")?.unwrap_or(36.0),
        "sh": number("sh")?.unwrap_or(24.0),
        "pitch": number("pitch")?.unwrap_or(3.76),
        "maxpix": number("maxpix")?.unwrap_or(1.0),
    }))
}

fn exec(_e: &mut Engine, p: &Value) -> Result<Outcome> {
    let lat = p.get("lat").and_then(Value::as_f64).unwrap_or(45.0);
    let mode = p.get("mode").and_then(Value::as_str);
    let use_radec = match mode {
        Some("radec") => true,
        Some("altaz") => false,
        _ => !(p.get("az").and_then(Value::as_f64).is_some() && p.get("alt").and_then(Value::as_f64).is_some()),
    };
    let (az, alt) = if !use_radec {
        (p.get("az").and_then(Value::as_f64).unwrap_or(90.0), p.get("alt").and_then(Value::as_f64).unwrap_or(45.0))
    } else {
        let (ra, dec) = (p.get("ra").and_then(Value::as_f64).unwrap_or(0.0), p.get("dec").and_then(Value::as_f64).unwrap_or(0.0));
        let lon = p.get("lon").and_then(Value::as_f64).unwrap_or(0.0);
        let seconds = match p.get("date").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            Some(text) => parse_utc(text)?,
            None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0),
        };
        let lst = astrot_ops::sky::lst_deg(seconds, lon);
        let (alt, az) = astrot_ops::sky::alt_az(ra, dec, lat, lst);
        (az, alt)
    };
    if !(-90.0..=90.0).contains(&alt) {
        return Err(Error::param("alt", "the altitude is between -90 and 90 degrees"));
    }
    let exposure = p.get("exposure").and_then(Value::as_f64).unwrap_or(600.0);
    let sensor = (p.get("sw").and_then(Value::as_f64).unwrap_or(36.0), p.get("sh").and_then(Value::as_f64).unwrap_or(24.0));
    let pitch = p.get("pitch").and_then(Value::as_f64).unwrap_or(3.76);
    let max_pixels = p.get("maxpix").and_then(Value::as_f64).unwrap_or(1.0);
    let rate = rotation_rate(lat, az, alt);
    let limit = max_exposure(lat, az, alt, sensor, pitch, max_pixels);
    let mut messages = Vec::new();
    match rate {
        Some(value) => messages.push(format!(
            "field_rotation: altitude {alt:.2} deg, azimuth {az:.2} deg, latitude {lat:.2} deg: {value:.3} arcsec/s ({:.3} arcsec/min of field rotation)",
            value * 60.0
        )),
        None => messages.push("field_rotation: the target is at the zenith, where the azimuth is undefined and the field turns without limit".to_string()),
    }
    match limit {
        Some(seconds) => messages.push(format!(
            "field_rotation: the corner of {:.0}x{:.0} mm at {pitch:.2} um moves {max_pixels:.1} px in {seconds:.1} s, and turns {:.1} arcsec in the {exposure:.0} s exposure",
            sensor.0,
            sensor.1,
            rotation_rate(lat, az, alt).unwrap_or(0.0).abs() * exposure
        )),
        None => messages.push("field_rotation: no exposure limit at this position".to_string()),
    }
    let mut outcome = Outcome::msg(messages.join("\n"));
    outcome.data = Some(json!({
        "lat": lat,
        "az": az,
        "alt": alt,
        "rate_arcsec_per_sec": rate,
        "rate_arcsec_per_min": rate.map(|v| v * 60.0),
        "rotation_arcsec": rate.map(|v| v * exposure),
        "max_exposure_sec": limit,
        "exposure": exposure,
    }));
    Ok(outcome)
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "mode",
            label: "Coordinates:",
            kind: ParamKind::Choice {
                options: &[("altaz", "Azimuth / Altitude"), ("radec", "Right ascension / Declination")],
                default: "altaz",
            },
            tooltip: "Coordinate pair used to compute the field rotation",
        },
        Param {
            key: "lat",
            label: "Latitude",
            kind: ParamKind::Float { min: -90.0, max: 90.0, default: 45.0, step: 0.1, decimals: 4 },
            tooltip: "Latitude of the observing place, north positive",
        },
        Param {
            key: "az",
            label: "Azimuth",
            kind: ParamKind::Float { min: 0.0, max: 360.0, default: 90.0, step: 0.5, decimals: 3 },
            tooltip: "Azimuth of the target from the north, clockwise; leaves the position to -ra= and -dec= when empty",
        },
        Param {
            key: "alt",
            label: "Altitude",
            kind: ParamKind::Float { min: -90.0, max: 90.0, default: 45.0, step: 0.5, decimals: 3 },
            tooltip: "Altitude of the target above the horizon",
        },
        Param {
            key: "ra",
            label: "Right ascension",
            kind: ParamKind::Float { min: 0.0, max: 360.0, default: 0.0, step: 0.5, decimals: 4 },
            tooltip: "Right ascension of the target in degrees, used when the azimuth is empty",
        },
        Param {
            key: "dec",
            label: "Declination",
            kind: ParamKind::Float { min: -90.0, max: 90.0, default: 0.0, step: 0.5, decimals: 4 },
            tooltip: "Declination of the target in degrees, used when the azimuth is empty",
        },
        Param {
            key: "lon",
            label: "Longitude",
            kind: ParamKind::Float { min: -180.0, max: 180.0, default: 0.0, step: 0.1, decimals: 4 },
            tooltip: "Longitude of the observing place, east positive",
        },
        Param {
            key: "date",
            label: "Universal time",
            kind: ParamKind::Text { default: "", multiline: false },
            tooltip: "YYYY-MM-DDThh:mm:ss; empty reads the clock",
        },
        Param {
            key: "exposure",
            label: "Exposure (s)",
            kind: ParamKind::Float { min: 0.0, max: 86_400.0, default: 600.0, step: 1.0, decimals: 1 },
            tooltip: "Length of the exposure whose rotation is reported",
        },
        Param {
            key: "sw",
            label: "Sensor width (mm)",
            kind: ParamKind::Float { min: 1.0, max: 200.0, default: 36.0, step: 0.1, decimals: 2 },
            tooltip: "Width of the sensor",
        },
        Param {
            key: "sh",
            label: "Sensor height (mm)",
            kind: ParamKind::Float { min: 1.0, max: 200.0, default: 24.0, step: 0.1, decimals: 2 },
            tooltip: "Height of the sensor",
        },
        Param {
            key: "pitch",
            label: "Pixel pitch (um)",
            kind: ParamKind::Float { min: 0.5, max: 30.0, default: 3.76, step: 0.01, decimals: 2 },
            tooltip: "Distance between two pixels of the sensor",
        },
        Param {
            key: "maxpix",
            label: "Corner motion (px)",
            kind: ParamKind::Float { min: 0.1, max: 10.0, default: 1.0, step: 0.1, decimals: 1 },
            tooltip: "Motion of the corner the exposure may not exceed",
        },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "field_rotation",
        aliases: &[],
        usage: "field_rotation [-lat=45] {-az=0 -alt=45 | -ra=deg -dec=deg [-lon=deg] [-date=iso]} [-exposure=600] [-sw=36] [-sh=24] [-pitch=3.76] [-maxpix=1]",
        summary: "Field rotation of an alt-azimuth mount and the longest exposure its corners survive",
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

    #[test]
    fn the_rate_is_zero_due_east_and_west_and_largest_north_of_the_meridian() {
        // Due east: the mount moves along the image and nothing turns.
        assert!(rotation_rate(45.0, 90.0, 40.0).unwrap().abs() < 1e-12);
        assert!(rotation_rate(45.0, 270.0, 40.0).unwrap().abs() < 1e-12);
        // Due south at 45 degrees of latitude and 45 degrees of altitude: the cosines cancel.
        let south = rotation_rate(45.0, 180.0, 45.0).unwrap();
        assert!((south + 15.04).abs() < 1e-9, "{south}");
        // The zenith has no azimuth and no bound.
        assert!(rotation_rate(45.0, 0.0, 90.0).is_none());
    }

    #[test]
    fn the_exposure_limit_follows_from_the_corner_radius() {
        // A 36x24 mm sensor at 3.76 um has a corner 5.75e3 pixels from the centre; at 15.04
        // arcsec/s the corner turns 7.29e-2 mrad/s, that is 0.419 px, so one pixel lasts 2.38 s.
        let limit = max_exposure(45.0, 180.0, 45.0, (36.0, 24.0), 3.76, 1.0).unwrap();
        assert!((limit - 2.384).abs() < 0.01, "{limit}");
        // Four times the allowed motion, four times the exposure.
        let longer = max_exposure(45.0, 180.0, 45.0, (36.0, 24.0), 3.76, 4.0).unwrap();
        assert!((longer - 4.0 * limit).abs() < 1e-9);
    }

    #[test]
    fn the_position_follows_from_the_coordinates_of_the_target() {
        let mut e = Engine::new();
        // The north celestial pole stands at the latitude of the place, due north, for ever.
        let pole = e
            .exec_words(&["field_rotation", "-lat=45.5", "-ra=0", "-dec=90", "-date=2026-01-31T23:00:00"].map(str::to_string).to_vec())
            .expect("the calculator runs")
            .data
            .expect("a result");
        assert!((pole["alt"].as_f64().unwrap() - 45.5).abs() < 1e-6, "{pole}");
        assert!(pole["az"].as_f64().unwrap().min(360.0 - pole["az"].as_f64().unwrap()) < 1e-6, "due north: {pole}");
        // A star of the declination of the place, at the meridian, stands at the zenith, where
        // the rotation has no bound.
        let date = "2026-01-31T23:00:00";
        let lst = astrot_ops::sky::lst_deg(parse_utc(date).unwrap(), 0.0);
        let out = e
            .exec_words(&[
                "field_rotation".to_string(),
                "-lat=45.5".to_string(),
                format!("-ra={lst}"),
                "-dec=45.5".to_string(),
                format!("-date={date}"),
            ])
            .expect("the calculator runs");
        let data = out.data.expect("a result");
        assert!((data["alt"].as_f64().unwrap() - 90.0).abs() < 1e-6, "{data}");
        assert!(data["rate_arcsec_per_sec"].is_null(), "the zenith has no rate: {data}");
        assert!(data["max_exposure_sec"].is_null(), "{data}");
        // A star of the equator at the meridian stands due south, and there the field turns at
        // 15.04 cos(lat) / cos(alt) degrees of the parallactic angle every hour.
        let south = e
            .exec_words(&[
                "field_rotation".to_string(),
                "-lat=45.5".to_string(),
                format!("-ra={lst}"),
                "-dec=0".to_string(),
                format!("-date={date}"),
            ])
            .expect("the calculator runs")
            .data
            .expect("a result");
        assert!((south["az"].as_f64().unwrap() - 180.0).abs() < 1e-6, "{south}");
        let alt = south["alt"].as_f64().unwrap();
        assert!((alt - 44.5).abs() < 1e-6, "the meridian altitude of the equator is 90 - lat: {south}");
        let expected = -15.04 * 45.5_f64.to_radians().cos() / alt.to_radians().cos();
        assert!((south["rate_arcsec_per_sec"].as_f64().unwrap() - expected).abs() < 1e-6, "{south}");
    }

    #[test]
    fn the_arguments_are_checked() {
        let mut e = Engine::new();
        assert!(e.exec_words(&["field_rotation", "-lat=95"].map(str::to_string).to_vec()).is_err());
        assert!(e.exec_words(&["field_rotation", "-az=10"].map(str::to_string).to_vec()).is_err());
        assert!(e.exec_words(&["field_rotation", "-date=31/01/2026", "-ra=0", "-dec=0"].map(str::to_string).to_vec()).is_err());
        assert!((parse_utc("2026-01-31T23:00:00Z").unwrap() - 1_769_900_400.0).abs() < 1e-6);
    }

    #[test]
    fn gui_radec_mode_ignores_default_altaz_fields() {
        let mut e = Engine::new();
        let out = e
            .exec_json(
                "field_rotation",
                &json!({
                    "mode": "radec",
                    "lat": 45.5,
                    "az": 90.0,
                    "alt": 45.0,
                    "ra": 0.0,
                    "dec": 90.0,
                    "lon": 0.0,
                    "date": "2026-01-31T23:00:00",
                    "exposure": 600.0,
                    "sw": 36.0,
                    "sh": 24.0,
                    "pitch": 3.76,
                    "maxpix": 1.0,
                }),
            )
            .expect("gui radec runs");
        let data = out.data.expect("result");
        assert!((data["alt"].as_f64().unwrap() - 45.5).abs() < 1e-6, "pole alt from radec: {data}");
    }
}
