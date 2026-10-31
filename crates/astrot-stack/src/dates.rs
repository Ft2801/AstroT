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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub micro: u32,
}

/// Parse `YYYY-MM-DD[Thh:mm:ss[.ffffff]]`.
pub fn parse_fits_date(s: &str) -> Option<DateTime> {
    let s = s.trim().trim_matches('\'').trim();
    let (date, time) = match s.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (s, None),
    };
    let mut dp = date.split('-');
    let year: i32 = dp.next()?.parse().ok()?;
    let month: u32 = dp.next()?.parse().ok()?;
    let day: u32 = dp.next()?.parse().ok()?;
    let (mut hour, mut minute, mut second, mut micro) = (0, 0, 0, 0);
    if let Some(t) = time {
        let t = t.trim_end_matches('Z');
        let mut tp = t.split(':');
        hour = tp.next()?.parse().ok()?;
        minute = tp.next().unwrap_or("0").parse().ok()?;
        let secs = tp.next().unwrap_or("0");
        let (si, sf) = secs.split_once('.').unwrap_or((secs, ""));
        second = si.parse().ok()?;
        if !sf.is_empty() {
            let digits: String = sf.chars().take(6).collect();
            let pad = 6 - digits.len();
            micro = digits.parse::<u32>().ok()? * 10u32.pow(pad as u32);
        }
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(DateTime { year, month, day, hour, minute, second, micro })
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `g_date_time_add_seconds` (microsecond resolution).
pub fn add_seconds(dt: &DateTime, secs: f64) -> DateTime {
    let days = days_from_civil(i64::from(dt.year), i64::from(dt.month), i64::from(dt.day));
    let us = ((days * 86_400 + i64::from(dt.hour) * 3600 + i64::from(dt.minute) * 60 + i64::from(dt.second)) as i128) * 1_000_000
        + i128::from(dt.micro);
    let us = us + (secs * 1e6) as i128;
    let total_s = us.div_euclid(1_000_000) as i64;
    let micro = us.rem_euclid(1_000_000) as u32;
    let days = total_s.div_euclid(86_400);
    let sod = total_s.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    DateTime {
        year: y as i32,
        month: m as u32,
        day: d as u32,
        hour: (sod / 3600) as u32,
        minute: ((sod % 3600) / 60) as u32,
        second: (sod % 60) as u32,
        micro,
    }
}

/// the engine `date_time_to_FITS_date`: seconds precision, microseconds only when non-zero.
pub fn to_fits_date(dt: &DateTime) -> String {
    let base = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second);
    if dt.micro != 0 { format!("{base}.{:06}", dt.micro) } else { base }
}

/// the engine `date_time_to_Julian`.
pub fn julian(dt: &DateTime) -> f64 {
    let (year, month, day) = (dt.year, dt.month as i32, dt.day as i32);
    if day <= 0 || year <= 0 || month <= 0 {
        return 0.0;
    }
    let before = if year > 1582 {
        false
    } else if year < 1582 {
        true
    } else if month > 10 {
        false
    } else if month < 10 {
        true
    } else {
        day < 15
    };
    let (d1, d2) = if month <= 2 {
        ((365.25 * f64::from(year - 1)) as i32, (30.6001 * f64::from(month + 13)) as i32)
    } else {
        ((365.25 * f64::from(year)) as i32, (30.6001 * f64::from(month + 1)) as i32)
    };
    let ms = (f64::from(dt.micro) * 0.001) as i32;
    let mut jd1 = 1_720_994.5 + f64::from(d1) + f64::from(d2) + f64::from(day);
    jd1 += 1.0 * f64::from(dt.hour) / 24.0;
    jd1 += 1.0 * f64::from(dt.minute) / 1440.0;
    jd1 += 1.0 * f64::from(dt.second) / 86400.0;
    jd1 += 1.0 * f64::from(ms) / 86_400_000.0;
    if before { jd1 } else { jd1 + 2.0 - f64::from(year / 100) + f64::from(year / 400) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn julian_matches_the_reference_header() {
        let d = parse_fits_date("2026-01-01T00:00:00");
        assert!(d.is_some());
        if let Some(d) = d {
            assert!((julian(&d) - 2_461_041.5).abs() < 1e-9);
            let e = add_seconds(&parse_fits_date("2026-01-01T00:06:00").unwrap_or(d), 30.0);
            assert!((julian(&e) - 2_461_041.504_513_89).abs() < 1e-8, "{}", julian(&e));
            let x = add_seconds(&d, -1.5);
            assert_eq!((x.year, x.month, x.day, x.hour, x.minute, x.second, x.micro), (2025, 12, 31, 23, 59, 58, 500_000));
        }
    }
}
