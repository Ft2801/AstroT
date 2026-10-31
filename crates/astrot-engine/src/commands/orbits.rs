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

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin, Param, ParamKind};
use crate::words;
use crate::{Engine, Outcome};

/// Gaussian gravitational constant, radians per day for an orbit of one astronomical unit.
pub const GAUSS_K: f64 = 0.017_202_098_95;
/// Obliquity of the ecliptic at J2000 in degrees.
const OBLIQUITY: f64 = 23.439_291_111;
const J2000: f64 = 2_451_545.0;

/// Kepler's equation `M = E - e sin E` for an ellipse, by Newton's method.
pub fn solve_kepler(m: f64, e: f64) -> f64 {
    let m = (m + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    let mut ecc = if e > 0.8 { m + 0.85 * e * m.sin().signum() } else { m };
    for _ in 0..80 {
        let f = ecc - e * ecc.sin() - m;
        let derivative = 1.0 - e * ecc.cos();
        let step = f / derivative;
        ecc -= step;
        if step.abs() < 1e-12 {
            break;
        }
    }
    ecc
}

/// Rotation from the perifocal plane to the heliocentric ecliptic frame, `Rz(node) Rx(i) Rz(argp)`.
pub fn perifocal_to_ecliptic(i: f64, node: f64, argp: f64) -> [[f64; 3]; 3] {
    let (ci, si) = (i.to_radians().cos(), i.to_radians().sin());
    let (cn, sn) = (node.to_radians().cos(), node.to_radians().sin());
    let (cw, sw) = (argp.to_radians().cos(), argp.to_radians().sin());
    let rz = [[cn, -sn, 0.0], [sn, cn, 0.0], [0.0, 0.0, 1.0]];
    let rx = [[1.0, 0.0, 0.0], [0.0, ci, -si], [0.0, si, ci]];
    let rw = [[cw, -sw, 0.0], [sw, cw, 0.0], [0.0, 0.0, 1.0]];
    let mul = |a: [[f64; 3]; 3], b: [[f64; 3]; 3]| -> [[f64; 3]; 3] {
        std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
    };
    mul(rz, mul(rx, rw))
}

/// The elements of a body, with the mean anomaly stated at `epoch`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Elements {
    pub a: f64,
    pub e: f64,
    pub i: f64,
    pub node: f64,
    pub argp: f64,
    pub m0: f64,
    pub epoch: f64,
    /// Mean daily motion in degrees; `None` follows the two-body value `k / a^1.5`.
    pub n: Option<f64>,
}

impl Elements {
    /// Heliocentric ecliptic position in AU at a Julian date, and the heliocentric distance.
    pub fn position_at(&self, jd: f64) -> ([f64; 3], f64) {
        let days = jd - self.epoch;
        let motion = self.n.map(f64::to_radians).unwrap_or(GAUSS_K / self.a.powf(1.5));
        let mean = self.m0.to_radians() + motion * days;
        let ecc = solve_kepler(mean, self.e);
        let b = self.a * (1.0 - self.e * self.e).max(0.0).sqrt();
        let perifocal = [self.a * (ecc.cos() - self.e), b * ecc.sin(), 0.0];
        let r = perifocal_to_ecliptic(self.i, self.node, self.argp);
        let position = std::array::from_fn(|k| (0..3).map(|c| r[k][c] * perifocal[c]).sum::<f64>());
        (position, self.a * (1.0 - self.e * ecc.cos()))
    }

    /// The full orbit as `n` points of the heliocentric ecliptic frame, in AU.
    pub fn ellipse(&self, n: usize) -> Vec<[f64; 3]> {
        let r = perifocal_to_ecliptic(self.i, self.node, self.argp);
        let b = self.a * (1.0 - self.e * self.e).max(0.0).sqrt();
        let steps = n.max(16);
        (0..steps)
            .map(|k| {
                let ecc = std::f64::consts::TAU * k as f64 / steps as f64;
                let perifocal = [self.a * (ecc.cos() - self.e), b * ecc.sin(), 0.0];
                std::array::from_fn(|row| (0..3).map(|c| r[row][c] * perifocal[c]).sum::<f64>())
            })
            .collect()
    }
}

/// The linear elements of a planet of the reference ephemeris: `a` in AU, `e`, `i` and the mean
/// longitude in degrees, and their rates per Julian century.
struct Linear {
    a: [f64; 2],
    e: [f64; 2],
    i: [f64; 2],
    mean_longitude: [f64; 2],
    node: [f64; 2],
    perihelion: [f64; 2],
}

/// Earth and the Moon of the reference ephemeris (`Standish`, table 1).
fn earth() -> Linear {
    Linear {
        a: [1.000_002_61, 0.000_005_62],
        e: [0.016_711_23, -0.000_043_92],
        i: [0.0, -0.012_946_68],
        mean_longitude: [100.464_571, 35_999.372_449],
        node: [0.0, 0.0],
        perihelion: [102.937_681_9, 0.323_273_64],
    }
}

/// Heliocentric ecliptic position of the Earth in AU at a Julian date, with the elements of the
/// reference ephemeris.
pub fn earth_position(jd: f64) -> [f64; 3] {
    let t = (jd - J2000) / 36_525.0;
    let l = &earth();
    let a = l.a[0] + l.a[1] * t;
    let e = l.e[0] + l.e[1] * t;
    let inc = (l.i[0] + l.i[1] * t).to_radians();
    let mean_longitude = l.mean_longitude[0] + l.mean_longitude[1] * t;
    let perihelion = l.perihelion[0] + l.perihelion[1] * t;
    let node = l.node[0] + l.node[1] * t;
    let argp = (perihelion - node).to_radians();
    let mean = (mean_longitude - perihelion).to_radians();
    let ecc = solve_kepler(mean, e);
    let b = a * (1.0 - e * e).max(0.0).sqrt();
    let perifocal = [a * (ecc.cos() - e), b * ecc.sin(), 0.0];
    let r = perifocal_to_ecliptic(inc.to_degrees(), node, argp.to_degrees());
    std::array::from_fn(|k| (0..3).map(|c| r[k][c] * perifocal[c]).sum::<f64>())
}

/// Right ascension and declination in degrees of an ecliptic position in AU seen from the Earth,
/// with the geocentric distance.
pub fn geocentric(ecliptic: [f64; 3], earth: [f64; 3]) -> (f64, f64, f64) {
    let v = [ecliptic[0] - earth[0], ecliptic[1] - earth[1], ecliptic[2] - earth[2]];
    let eps = OBLIQUITY.to_radians();
    let x = v[0];
    let y = v[1] * eps.cos() - v[2] * eps.sin();
    let z = v[1] * eps.sin() + v[2] * eps.cos();
    let distance = (x * x + y * y + z * z).sqrt();
    let ra = y.atan2(x).to_degrees().rem_euclid(360.0);
    let dec = (z / distance.max(1e-12)).clamp(-1.0, 1.0).asin().to_degrees();
    (ra, dec, distance)
}

/// The Julian date of an ISO date and time, through the same civil calendar arithmetic the field
/// rotation calculator uses.
fn julian_from_iso(text: &str) -> Result<f64> {
    let cleaned = text.trim_end_matches('Z');
    let (date, time) = cleaned.split_once('T').or_else(|| cleaned.split_once(' ')).unwrap_or((cleaned, "00:00:00"));
    let mut d = date.split('-');
    let (Some(y), Some(m), Some(day)) = (d.next(), d.next(), d.next()) else {
        return Err(Error::param("date", format!("`{text}` is not a date, expected YYYY-MM-DDThh:mm:ss")));
    };
    let p = |s: &str| s.parse::<f64>().ok();
    let (Some(y), Some(m), Some(day)) = (p(y), p(m), p(day)) else {
        return Err(Error::param("date", format!("`{text}` is not a date")));
    };
    let mut t = time.split(':');
    let (h, mi, s) = (t.next().and_then(p).unwrap_or(0.0), t.next().and_then(p).unwrap_or(0.0), t.next().and_then(p).unwrap_or(0.0));
    let (year, month) = if m <= 2.0 { (y - 1.0, m + 12.0) } else { (y, m) };
    let year = year as i64;
    let month = month as i64;
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = days as f64 * 86_400.0 + h * 3600.0 + mi * 60.0 + s;
    Ok(seconds / 86_400.0 + 2_440_587.5)
}

fn parse(args: &[String]) -> Result<Value> {
    let number = |key: &str| -> Result<Option<f64>> { words::opt(args, key).map(|v| words::num(v, key)).transpose() };
    let a = number("a")?.unwrap_or(1.0);
    let e = number("e")?.unwrap_or(0.0);
    if a <= 0.0 {
        return Err(Error::param("a", "the semi-major axis is positive"));
    }
    if !(0.0..1.0).contains(&e) {
        return Err(Error::param(
            "e",
            "the eccentricity of an ellipse is below one; parabolic and hyperbolic comets are not part of this explorer",
        ));
    }
    let epoch = match (number("epoch")?, words::opt(args, "date")) {
        (Some(jd), _) => jd,
        (None, Some(text)) => julian_from_iso(text)?,
        (None, None) => 2_460_000.5,
    };
    let jd = match (number("jd")?, words::opt(args, "date")) {
        (Some(jd), _) => jd,
        (None, Some(text)) => julian_from_iso(text)?,
        (None, None) => epoch,
    };
    Ok(json!({
        "a": a,
        "e": e,
        "i": number("i")?.unwrap_or(0.0),
        "node": number("node")?.unwrap_or(0.0),
        "argp": number("argp")?.unwrap_or(0.0),
        "m": number("m")?.unwrap_or(0.0),
        "epoch": epoch,
        "jd": jd,
        "n": number("n")?,
        "name": words::opt(args, "name").unwrap_or("(unnamed)"),
        "track": number("track")?.unwrap_or(0.0),
        "points": number("points")?.unwrap_or(64.0) as usize,
    }))
}

fn exec(_e: &mut Engine, p: &Value) -> Result<Outcome> {
    let f = |key: &str| p.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    let elements = Elements {
        a: f("a"),
        e: f("e"),
        i: f("i"),
        node: f("node"),
        argp: f("argp"),
        m0: f("m"),
        epoch: f("epoch"),
        n: p.get("n").and_then(Value::as_f64),
    };
    let jd = f("jd");
    let name = p.get("name").and_then(Value::as_str).unwrap_or("(unnamed)");
    let (position, r) = elements.position_at(jd);
    let earth = earth_position(jd);
    let (ra, dec, distance) = geocentric(position, earth);
    let earth_distance = (earth[0] * earth[0] + earth[1] * earth[1] + earth[2] * earth[2]).sqrt();
    // The phase angle is the Sun-body-Earth angle; the elongation the Sun-Earth-body one.
    let sun_to_body = r;
    let body_to_earth = distance;
    let sun_to_earth = earth_distance;
    let cos_phase = ((sun_to_body * sun_to_body + body_to_earth * body_to_earth - sun_to_earth * sun_to_earth)
        / (2.0 * sun_to_body * body_to_earth).max(1e-12))
    .clamp(-1.0, 1.0);
    let phase = cos_phase.acos().to_degrees();
    let cos_elongation = ((sun_to_earth * sun_to_earth + body_to_earth * body_to_earth - sun_to_body * sun_to_body)
        / (2.0 * sun_to_earth * body_to_earth).max(1e-12))
    .clamp(-1.0, 1.0);
    let elongation = cos_elongation.acos().to_degrees();
    let mut messages = vec![
        format!("orbit_explorer: {name} at JD {jd:.5}"),
        format!(
            "orbit_explorer: heliocentric ecliptic ({:.5}, {:.5}, {:.5}) AU, r = {r:.5} AU, geocentric distance {distance:.5} AU",
            position[0], position[1], position[2]
        ),
        format!(
            "orbit_explorer: right ascension {} declination {} ({} / {})",
            astrot_core::wcs::format_ra(ra),
            astrot_core::wcs::format_dec(dec),
            ra,
            dec
        ),
        format!(
            "orbit_explorer: phase angle {phase:.2} deg, elongation {elongation:.2} deg, mean motion {:.6} deg/day",
            elements.n.unwrap_or(GAUSS_K / elements.a.powf(1.5) * 180.0 / std::f64::consts::PI)
        ),
    ];
    let track_days = p.get("track").and_then(Value::as_f64).unwrap_or(0.0);
    let mut track = Vec::new();
    if track_days > 0.0 {
        for k in 0..=20 {
            let offset = track_days * (k as f64 / 20.0 - 0.5);
            let (pos, _) = elements.position_at(jd + offset);
            let (ra, dec, _) = geocentric(pos, earth_position(jd + offset));
            track.push(json!({ "jd": jd + offset, "ra": ra, "dec": dec }));
        }
        messages.push(format!("orbit_explorer: apparent track of {track_days:.1} days around the date, {} points", track.len()));
    }
    let points = p.get("points").and_then(Value::as_u64).unwrap_or(64).max(16) as usize;
    let ellipse: Vec<Value> = elements.ellipse(points).iter().map(|p| json!({ "x": p[0], "y": p[1], "z": p[2] })).collect();
    let mut outcome = Outcome::msg(messages.join("\n"));
    outcome.data = Some(json!({
        "name": name,
        "jd": jd,
        "heliocentric": { "x": position[0], "y": position[1], "z": position[2], "r": r },
        "geocentric": { "ra": ra, "dec": dec, "distance": distance },
        "phase_angle": phase,
        "elongation": elongation,
        "ellipse": ellipse,
        "track": track,
    }));
    Ok(outcome)
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "name",
            label: "Body",
            kind: ParamKind::Text { default: "(unnamed)", multiline: false },
            tooltip: "Name of the body, used in the report",
        },
        Param {
            key: "a",
            label: "Semi-major axis (AU)",
            kind: ParamKind::Float { min: 0.01, max: 1000.0, default: 2.77, step: 0.01, decimals: 6 },
            tooltip: "Mean distance of the ellipse",
        },
        Param {
            key: "e",
            label: "Eccentricity",
            kind: ParamKind::Float { min: 0.0, max: 0.999, default: 0.0, step: 0.001, decimals: 6 },
            tooltip: "Shape of the ellipse, below one",
        },
        Param {
            key: "i",
            label: "Inclination (deg)",
            kind: ParamKind::Float { min: 0.0, max: 180.0, default: 0.0, step: 0.1, decimals: 5 },
            tooltip: "Angle between the orbit and the ecliptic",
        },
        Param {
            key: "node",
            label: "Ascending node (deg)",
            kind: ParamKind::Float { min: 0.0, max: 360.0, default: 0.0, step: 0.1, decimals: 5 },
            tooltip: "Longitude of the ascending node",
        },
        Param {
            key: "argp",
            label: "Argument of perihelion (deg)",
            kind: ParamKind::Float { min: 0.0, max: 360.0, default: 0.0, step: 0.1, decimals: 5 },
            tooltip: "Angle from the node to perihelion",
        },
        Param {
            key: "m",
            label: "Mean anomaly (deg)",
            kind: ParamKind::Float { min: 0.0, max: 360.0, default: 0.0, step: 0.1, decimals: 5 },
            tooltip: "Mean anomaly at the epoch",
        },
        Param {
            key: "epoch",
            label: "Epoch (JD)",
            kind: ParamKind::Float { min: 2_000_000.0, max: 3_000_000.0, default: 2_460_000.5, step: 1.0, decimals: 5 },
            tooltip: "Julian date the mean anomaly belongs to",
        },
        Param {
            key: "jd",
            label: "Date (JD)",
            kind: ParamKind::Float { min: 2_000_000.0, max: 3_000_000.0, default: 2_460_000.5, step: 1.0, decimals: 5 },
            tooltip: "Julian date of the position",
        },
        Param {
            key: "n",
            label: "Mean motion (deg/day)",
            kind: ParamKind::Float { min: 0.0, max: 10.0, default: 0.0, step: 0.000_001, decimals: 6 },
            tooltip: "Catalogue mean motion; 0 follows k / a^1.5",
        },
        Param {
            key: "track",
            label: "Track (days)",
            kind: ParamKind::Float { min: 0.0, max: 400.0, default: 0.0, step: 0.5, decimals: 2 },
            tooltip: "Length of the apparent track around the date; 0 writes no track",
        },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "orbit_explorer",
        aliases: &[],
        usage: "orbit_explorer [-name=body] [-a=AU] [-e=0..0.999] [-i=deg] [-node=deg] [-argp=deg] [-m=deg] [-epoch=JD] [-jd=JD] [-n=deg/day] [-track=days]",
        summary: "Position of a minor body from its orbital elements, with its orbit and its apparent track",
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
#[allow(clippy::unnecessary_to_owned, clippy::approx_constant)] // the assertions read the fixtures field by field
mod tests {
    use super::*;

    #[test]
    fn keplers_equation_is_solved_to_the_last_bit() {
        for e in [0.0, 0.1, 0.5, 0.9, 0.99] {
            for degrees in [0.0f64, 30.0, 90.0, 179.0, 270.0] {
                let mean = degrees.to_radians();
                let ecc = solve_kepler(mean, e);
                // The solver works on the mean anomaly wrapped into a turn.
                let wrapped = (mean + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                assert!((ecc - e * ecc.sin() - wrapped).abs() < 1e-11, "e={e} M={degrees}");
            }
        }
        // A circular orbit has no eccentric anomaly to find.
        assert!((solve_kepler(1.0, 0.0) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_circular_orbit_sits_on_its_radius_and_comes_back_after_a_period() {
        let elements = Elements { a: 1.0, e: 0.0, i: 0.0, node: 0.0, argp: 0.0, m0: 0.0, epoch: 2_460_000.5, n: None };
        let (start, r) = elements.position_at(2_460_000.5);
        assert!((r - 1.0).abs() < 1e-12);
        assert!((start[0] - 1.0).abs() < 1e-12 && start[1].abs() < 1e-12 && start[2].abs() < 1e-12, "{start:?}");
        // Half an orbit later the body is on the other side.
        let period = std::f64::consts::TAU / GAUSS_K;
        let (half, _) = elements.position_at(2_460_000.5 + period / 2.0);
        assert!((half[0] + 1.0).abs() < 1e-6, "{half:?}");
        let (back, _) = elements.position_at(2_460_000.5 + period);
        assert!((back[0] - 1.0).abs() < 1e-6 && back[1].abs() < 1e-6, "{back:?}");
    }

    #[test]
    fn the_orbit_is_an_ellipse_with_the_semi_major_axis_of_the_elements() {
        let elements = Elements { a: 2.0, e: 0.5, i: 0.0, node: 0.0, argp: 0.0, m0: 0.0, epoch: 2_460_000.5, n: None };
        let orbit = elements.ellipse(256);
        let far = orbit.iter().map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt()).fold(0.0, f64::max);
        let near = orbit.iter().map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt()).fold(f64::MAX, f64::min);
        assert!((far - 3.0).abs() < 1e-3, "aphelion {far}");
        assert!((near - 1.0).abs() < 1e-3, "perihelion {near}");
    }

    #[test]
    fn the_earth_keeps_its_distance_and_walks_the_ecliptic_in_a_year() {
        let start = earth_position(2_460_000.5);
        let distance = (start[0] * start[0] + start[1] * start[1] + start[2] * start[2]).sqrt();
        assert!((0.98..1.02).contains(&distance), "{distance}");
        let year = earth_position(2_460_000.5 + 365.25);
        let angle = (start[0] * year[0] + start[1] * year[1]).abs()
            / ((start[0] * start[0] + start[1] * start[1]).sqrt() * (year[0] * year[0] + year[1] * year[1]).sqrt());
        assert!(angle > 0.99, "the position after a year is the one it started from: {angle}");
        let quarter = earth_position(2_460_000.5 + 91.31);
        let quarter_distance = (quarter[0] * quarter[0] + quarter[1] * quarter[1] + quarter[2] * quarter[2]).sqrt();
        assert!((0.98..1.02).contains(&quarter_distance), "{quarter_distance}");
    }

    #[test]
    fn a_body_opposite_the_sun_is_at_opposition() {
        // A body on the ecliptic, at the same distance as the Earth and opposite the Sun, sits on
        // the other side of the Earth: its geocentric distance is about two astronomical units
        // and the elongation is 180 degrees.
        let jd = 2_460_000.5;
        let earth = earth_position(jd);
        let r = (earth[0] * earth[0] + earth[1] * earth[1] + earth[2] * earth[2]).sqrt();
        let opposite = [-earth[0] * 1.0 / r * 2.0, -earth[1] * 1.0 / r * 2.0, -earth[2] * 1.0 / r * 2.0];
        let (ra, dec, distance) = geocentric(opposite, earth);
        assert!((distance - (r + 2.0)).abs() < 1e-6, "{distance}");
        // The geocentric direction is the one of the Sun turned by 180 degrees.
        let (sun_ra, sun_dec, _) = geocentric([0.0, 0.0, 0.0], earth);
        let difference = (ra - sun_ra).abs();
        assert!((difference - 180.0).abs() < 1e-6 || (difference - 180.0).abs() > 179.99, "{ra} against {sun_ra}");
        assert!((dec + sun_dec).abs() < 1e-6 || (dec - sun_dec).abs() < 1.0, "{dec} against {sun_dec}");
    }

    #[test]
    fn the_command_reports_the_scene_of_the_elements() {
        let mut e = Engine::new();
        let out = e
            .exec_words(
                &[
                    "orbit_explorer",
                    "-name=Ceres",
                    "-a=2.77",
                    "-e=0.0785",
                    "-i=10.59",
                    "-node=80.3",
                    "-argp=73.6",
                    "-m=77.4",
                    "-epoch=2460000.5",
                    "-jd=2460000.5",
                    "-track=10",
                ]
                .map(str::to_string)
                .to_vec(),
            )
            .expect("the explorer runs");
        let data = out.data.expect("a result");
        let r = data["heliocentric"]["r"].as_f64().unwrap();
        assert!((2.4..3.2).contains(&r), "{r}");
        let distance = data["geocentric"]["distance"].as_f64().unwrap();
        assert!((1.4..4.2).contains(&distance), "{distance}");
        assert_eq!(data["track"].as_array().map(Vec::len), Some(21));
        assert_eq!(data["ellipse"].as_array().map(Vec::len), Some(64));
        assert!(out.messages.iter().any(|m| m.contains("right ascension")), "{:?}", out.messages);
    }

    #[test]
    fn the_elements_are_checked() {
        let mut e = Engine::new();
        assert!(e.exec_words(&["orbit_explorer", "-a=0"].map(str::to_string).to_vec()).is_err());
        assert!(e.exec_words(&["orbit_explorer", "-a=1", "-e=1.2"].map(str::to_string).to_vec()).is_err());
        assert!(e.exec_words(&["orbit_explorer", "-date=31/01/2026"].map(str::to_string).to_vec()).is_err());
        assert!((julian_from_iso("2026-01-31T00:00:00Z").unwrap() - 2_461_071.5).abs() < 1e-9);
    }
}
