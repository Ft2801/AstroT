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

//! The report of the places of asteroids and comets as the Minor Planet Center takes it: the ADES
//! format in columns divided by bars, and the older lines of 80 characters.

use astrot_core::{Error, Result};

/// The digits of the packed designations.
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/// The letters of the second place of a designation: there is no I.
const SECOND: &str = "ABCDEFGHJKLMNOPQRSTUVWXYZ";

/// How an object is named in the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Designation {
    /// A numbered asteroid.
    Number(u32),
    /// `2002 RK119`.
    Provisional(String),
    /// `29P`.
    Comet(String),
    /// `C/2023 A3`.
    CometProvisional(String),
    /// A name of the observer for an object without one.
    Own(String),
}

fn digit(n: usize) -> char {
    char::from(DIGITS[n % 62])
}

fn four(mut n: usize) -> String {
    let mut out = [0u8; 4];
    for d in out.iter_mut().rev() {
        *d = DIGITS[n % 62];
        n /= 62;
    }
    out.iter().map(|b| char::from(*b)).collect()
}

/// The year, the half month and the order of `2002 RK119`.
fn provisional(text: &str) -> Option<(usize, char, char, usize)> {
    let (year, rest) = text.split_once(' ')?;
    let mut c = rest.chars();
    let (half, second) = (c.next()?, c.next()?);
    let cycle = c.as_str();
    let good = year.len() == 4 && ('A'..='Y').contains(&half) && half != 'I' && SECOND.contains(second);
    let cycle = if cycle.is_empty() { 0 } else { cycle.parse().ok().filter(|_| !cycle.starts_with(['0', '+']))? };
    let year = year.parse().ok().filter(|y| (1800..2100).contains(y))?;
    good.then_some((year, half, second, cycle))
}

/// The year, the half month, the order and the fragment of the comet `2023 A3` or `2019 Y4-B`.
fn comet(text: &str) -> Option<(usize, char, usize)> {
    let (year, rest) = text.split_once(' ')?;
    let mut c = rest.chars();
    let half = c.next().filter(|h| h.is_ascii_uppercase())?;
    let order = c.as_str().parse().ok().filter(|n| (1..620).contains(n))?;
    let year = year.parse().ok().filter(|y| year.len() == 4 && (1800..2100).contains(y))?;
    Some((year, half, order))
}

impl Designation {
    /// The designation in a name such as `(78543) 2002 RK119`, `C/2023 A3 (Tsuchinshan-ATLAS)`,
    /// `29P/Schwassmann-Wachmann 1`, or a name of up to 7 letters and digits.
    pub(super) fn of(text: &str) -> Option<Designation> {
        let t = text.trim();
        if let Some(rest) = t.strip_prefix('(') {
            let (n, _) = rest.split_once(')')?;
            return n.trim().parse().ok().filter(|n| *n > 0).map(Designation::Number);
        }
        if let Some(n) = t.parse::<u32>().ok().filter(|n| *n > 0) {
            return Some(Designation::Number(n));
        }
        let b = t.as_bytes();
        if b.len() > 2 && b[1] == b'/' && b"ACDPX".contains(&b[0]) {
            let name = t[2..].split('(').next().unwrap_or("").trim();
            return (comet(name).is_some() || provisional(name).is_some())
                .then(|| Designation::CometProvisional(format!("{}/{name}", &t[..1])));
        }
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        if (1..=4).contains(&digits) && b.get(digits).is_some_and(|c| b"PDI".contains(c)) && b.get(digits + 1).is_none_or(|c| *c == b'/') {
            return Some(Designation::Comet(t[..=digits].to_string()));
        }
        if provisional(t).is_some() {
            return Some(Designation::Provisional(t.to_string()));
        }
        let own = (1..=7).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric());
        own.then(|| Designation::Own(t.to_string()))
    }

    /// `permID`, `provID` and `trkSub` of the ADES format.
    fn fields(&self) -> [String; 3] {
        let e = String::new;
        match self {
            Designation::Number(n) => [n.to_string(), e(), e()],
            Designation::Comet(n) => [n.clone(), e(), e()],
            Designation::Provisional(p) | Designation::CometProvisional(p) => [e(), p.clone(), e()],
            Designation::Own(t) => [e(), e(), t.clone()],
        }
    }

    /// The first 12 characters of a line of 80.
    fn packed(&self) -> String {
        let asteroid = |(year, half, second, cycle): (usize, char, char, usize)| {
            let place = SECOND.find(second).unwrap_or(0);
            if cycle < 620 {
                format!("{}{:02}{half}{}{}{second}", digit(year / 100), year % 100, digit(cycle / 10), cycle % 10)
            } else {
                format!("_{}{half}{}", digit(year % 100), four(cycle * 25 + place - 15_500))
            }
        };
        match self {
            Designation::Number(n) => {
                let n = *n as usize;
                let five = if n < 620_000 { format!("{}{:04}", digit(n / 10_000), n % 10_000) } else { format!("~{}", four(n - 620_000)) };
                format!("{five:<12}")
            }
            Designation::Provisional(p) => format!("     {:<7}", provisional(p).map(asteroid).unwrap_or_default()),
            Designation::Comet(n) => {
                let (number, kind) = n.split_at(n.len() - 1);
                format!("{number:0>4}{kind}       ")
            }
            Designation::CometProvisional(p) => {
                let (kind, name) = p.split_at(1);
                let name = &name[1..];
                let packed = comet(name)
                    .map(|(year, half, n)| format!("{}{:02}{half}{}{}0", digit(year / 100), year % 100, digit(n / 10), n % 10))
                    .or_else(|| provisional(name).map(asteroid))
                    .unwrap_or_default();
                format!("    {kind}{packed:<7}")
            }
            Designation::Own(t) => format!("     {t:<7}"),
        }
    }
}

/// Who observed, where and with what.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Observer {
    /// The code of the observatory; `XXX` without one.
    pub code: String,
    pub name: String,
    /// `Reflector`, the aperture in metres and `CCD` or `CMO`.
    pub design: String,
    pub aperture: String,
    pub detector: String,
}

impl Observer {
    pub(super) fn check(&self) -> Result<()> {
        let missing = |what: &str| Err(Error::param("moving_report", format!("the report needs {what}")));
        if self.name.trim().is_empty() {
            return missing("the name of the observer: -observer=");
        }
        if self.design.trim().is_empty() {
            return missing("the kind of telescope: -design=");
        }
        if !self.aperture.trim().parse::<f64>().is_ok_and(|v| v > 0.0 && v < 50.0) {
            return missing("the aperture of the telescope in metres: -aperture=");
        }
        Ok(())
    }
}

/// One place of one object.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Place {
    pub object: Designation,
    pub jd: f64,
    pub ra: f64,
    pub dec: f64,
    /// Arcseconds.
    pub error: (f64, f64),
    pub mag: Option<(f64, f64)>,
    pub snr: f64,
    pub seeing: f64,
    pub exposure: Option<f64>,
    pub stars: usize,
}

/// The civil date of a Julian date: year, month, day and its seconds.
pub(super) fn civil(jd: f64) -> (i64, i64, i64, f64) {
    let days = (jd + 0.5).floor();
    let seconds = (jd + 0.5 - days) * 86_400.0;
    let a = days as i64 + 32_044;
    let b = (4 * a + 3) / 146_097;
    let c = a - 146_097 * b / 4;
    let d = (4 * c + 3) / 1461;
    let e = c - 1461 * d / 4;
    let m = (5 * e + 2) / 153;
    (100 * b + d - 4800 + m / 10, m + 3 - 12 * (m / 10), e - (153 * m + 2) / 5 + 1, seconds)
}

/// `2026-01-01T12:00:00.00Z`.
pub(super) fn iso(jd: f64) -> String {
    // rounded first, so that no second reads 60
    let hundredth = 1.0 / 8_640_000.0;
    let (y, m, d, s) = civil(((jd - 2_400_000.5) / hundredth).round() * hundredth + 2_400_000.5 + 1e-9);
    let s = (s * 100.0).floor() / 100.0;
    let whole = s as u64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:05.2}Z", whole / 3600, whole / 60 % 60, s - (whole / 60 * 60) as f64)
}

/// The report in the ADES format.
pub(super) fn ades(who: &Observer, places: &[Place]) -> String {
    let one = |t: &str| t.replace(['|', '\n', '\r'], " ").trim().to_string();
    let name = one(&who.name);
    let mut out = format!(
        "# version=2022\n# observatory\n! mpcCode {}\n# submitter\n! name {name}\n# observers\n! name {name}\n# measurers\n! name {name}\n# telescope\n! design {}\n! aperture {}\n! detector {}\n# software\n! astrometry AstroT {}\n",
        who.code,
        one(&who.design),
        who.aperture.trim(),
        who.detector,
        env!("CARGO_PKG_VERSION")
    );
    out += "permID|provID|trkSub|mode|stn|obsTime|ra|dec|rmsRA|rmsDec|astCat|mag|rmsMag|band|photCat|logSNR|seeing|exp|nStars\n";
    for p in places {
        let [perm, prov, own] = p.object.fields();
        let (mag, err, band, cat) =
            p.mag.map_or_else(Default::default, |(m, e)| (format!("{m:.2}"), format!("{:.2}", e.max(0.01)), "G", "Gaia3"));
        out += &format!(
            "{perm}|{prov}|{own}|{}|{}|{}|{:.6}|{:.6}|{:.2}|{:.2}|Gaia3|{mag}|{err}|{band}|{cat}|{:.2}|{:.1}|{}|{}\n",
            who.detector,
            who.code,
            iso(p.jd),
            p.ra,
            p.dec,
            p.error.0.max(0.01),
            p.error.1.max(0.01),
            p.snr.max(1.0).log10(),
            p.seeing,
            p.exposure.map(|e| format!("{e:.1}")).unwrap_or_default(),
            p.stars
        );
    }
    out
}

/// One line of 80 characters.
fn line80(who: &Observer, p: &Place) -> String {
    let mode = if who.detector == "CCD" { 'C' } else { 'B' };
    // the places are rounded before they are cut into minutes and seconds
    let (y, m, d, s) = civil((p.jd * 1e5 + 0.5).floor() / 1e5 + 1e-7);
    let day = d as f64 + (s / 86_400.0 * 1e5).floor() / 1e5;
    let ra = (p.ra.rem_euclid(360.0) / 15.0 * 360_000.0).round() as u64 % (24 * 360_000);
    let dec = (p.dec.abs() * 36_000.0).round() as u64;
    let mag = p.mag.map_or_else(|| "      ".to_string(), |v| format!("{:<5}G", format!("{:4.1}", v.0)));
    format!(
        "{}  {mode}{y:04} {m:02} {day:08.5} {:02} {:02} {:05.2} {}{:02} {:02} {:04.1}          {mag}      {}",
        p.object.packed(),
        ra / 360_000,
        ra / 6000 % 60,
        (ra % 6000) as f64 / 100.0,
        if p.dec < 0.0 { '-' } else { '+' },
        dec / 36_000,
        dec / 600 % 60,
        (dec % 600) as f64 / 10.0,
        who.code
    )
}

/// The report in lines of 80 characters; none for a code of four characters, which has no room there.
pub(super) fn lines80(who: &Observer, places: &[Place]) -> Option<String> {
    if who.code.len() != 3 {
        return None;
    }
    let name = who.name.trim();
    let kind = if who.detector == "CCD" { "CCD" } else { "CMOS" };
    let mut out =
        format!("COD {}\nOBS {name}\nMEA {name}\nTEL {}-m {} + {kind}\nNET Gaia3\n", who.code, who.aperture.trim(), who.design.trim());
    for p in places {
        out += &line80(who, p);
        out.push('\n');
    }
    Some(out + "----- end -----\n")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_designations_are_packed_as_the_minor_planet_center_does() {
        for (name, packed) in [
            ("1995 XA", "     J95X00A"),
            ("1995 XL1", "     J95X01L"),
            ("1995 FB13", "     J95F13B"),
            ("1998 SQ108", "     J98SA8Q"),
            ("1998 SV127", "     J98SC7V"),
            ("2099 AZ193", "     K99AJ3Z"),
            ("2026 CZ6190", "     _QC0aEM"),
            ("(4) Vesta", "00004       "),
            ("100345", "A0345       "),
            ("(360017)", "a0017       "),
            ("620000", "~0000       "),
            ("(620061) 2002 RK119", "~000z       "),
            ("3140113", "~AZaz       "),
            ("C/2023 A3 (Tsuchinshan-ATLAS)", "    CK23A030"),
            ("29P/Schwassmann-Wachmann 1", "0029P       "),
            ("AT001", "     AT001  "),
        ] {
            assert_eq!(Designation::of(name).unwrap().packed(), packed, "{name}");
        }
        for wrong in ["", "2002 RI1", "2002 ZA1", "too long name", "a|b", "C/what", "2002 RK0"] {
            assert_eq!(Designation::of(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_times_are_civil_dates() {
        assert_eq!(iso(2_451_545.0), "2000-01-01T12:00:00.00Z");
        assert_eq!(iso(2_461_041.5), "2026-01-01T00:00:00.00Z");
        assert_eq!(iso(super::super::aavso_batch::julian("2024-02-29T23:59:59.99").unwrap()), "2024-02-29T23:59:59.99Z");
    }

    #[test]
    fn the_two_reports_hold_the_same_place() {
        let who = Observer {
            code: "XXX".into(),
            name: "A. Observer".into(),
            design: "Reflector".into(),
            aperture: "0.20".into(),
            detector: "CMO".into(),
        };
        who.check().unwrap();
        let place = Place {
            object: Designation::of("(78543) 2002 RK119").unwrap(),
            jd: 2_461_041.75,
            ra: 59.972_501,
            dec: -0.499_304,
            error: (0.12, 0.15),
            mag: Some((17.94, 0.08)),
            snr: 14.0,
            seeing: 3.1,
            exposure: Some(120.0),
            stars: 85,
        };
        let text = ades(&who, std::slice::from_ref(&place));
        let row = "78543|||CMO|XXX|2026-01-01T06:00:00.00Z|59.972501|-0.499304|0.12|0.15|Gaia3|17.94|0.08|G|Gaia3|1.15|3.1|120.0|85\n";
        assert!(text.ends_with(row), "{text}");
        let columns = |l: &str| l.matches('|').count();
        assert_eq!(columns(row), columns(text.lines().rev().nth(1).unwrap()));
        let line = line80(&who, &place);
        assert_eq!(line, "78543         B2026 01 01.25000 03 59 53.40 -00 29 57.5          17.9 G      XXX");
        assert_eq!(line.len(), 80);
        assert!(lines80(&Observer { code: "X123".into(), ..who.clone() }, &[]).is_none());
        assert!(Observer { aperture: "x".into(), ..who }.check().is_err());
    }
}
