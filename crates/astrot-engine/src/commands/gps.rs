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

use astrot_core::{Error, Image, Result};

/// `julian_sec_to_date` counts from 1995-10-10T00:00:00 UTC (`g_date_time_new_utc(1995, 10, 10)`).
/// This is that day as a day number since the Unix epoch.
const GPS_EPOCH_DAYS: i64 = 9413;

// --------------------------------------------------------------- calendar helpers

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(if m <= 2 { y - 1 } else { y });
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The Gregorian date of a day number since 1970-01-01 (`civil_from_days`).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

/// `date_time_to_FITS_date`: `YYYY-MM-DDThh:mm:ss`, with `.ffffff` when the timestamp carries
/// microseconds.
pub(super) fn fits_date(secs: f64) -> String {
    let days = (secs / 86_400.0).floor() as i64;
    let rest = secs - days as f64 * 86_400.0;
    let (y, m, d) = civil_from_days(days + GPS_EPOCH_DAYS);
    let h = (rest / 3600.0).floor();
    let mi = ((rest - h * 3600.0) / 60.0).floor();
    let s = rest - h * 3600.0 - mi * 60.0;
    let whole = s.floor();
    let micros = ((s - whole) * 1e6).round() as u32;
    if micros == 0 {
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{whole:02}")
    } else {
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{whole:02}.{micros:06}")
    }
}

/// `FITS_date_to_date_time`, as the seconds since the GPS epoch.
pub(super) fn parse_fits_date_secs(text: &str) -> Option<f64> {
    let s = text.trim().trim_matches('\'').trim();
    let (date, time) = s.split_once('T').unwrap_or((s, ""));
    let mut dp = date.split('-');
    let y: i32 = dp.next()?.trim().parse().ok()?;
    let m: u32 = dp.next()?.trim().parse().ok()?;
    let d: u32 = dp.next()?.trim().parse().ok()?;
    let mut secs = 0.0f64;
    if !time.is_empty() {
        let t = time.trim_end_matches('Z');
        let mut tp = t.split(':');
        let h: f64 = tp.next()?.parse().ok()?;
        let mi: f64 = tp.next().unwrap_or("0").parse().ok()?;
        let sec: f64 = tp.next().unwrap_or("0").parse().ok()?;
        secs = h * 3600.0 + mi * 60.0 + sec;
    }
    Some((days_from_civil(y, m, d) - GPS_EPOCH_DAYS) as f64 * 86_400.0 + secs)
}

// ------------------------------------------------------------------- the metadata
/// `time_is_accurate`: the receiver flag says the time is locked.
fn time_is_accurate(shifted_flag: u8) -> bool {
    shifted_flag == 3
}

/// `get_timestamp_for_pixel`, with the rolling-shutter keyword set of `read_qhy_gps_data`.
pub(super) fn rolling_shutter_stamp(img: &Image, row: i64, moment: &str, out: &mut Vec<String>) -> Result<f64> {
    let exposure = img
        .meta
        .get_f64("QHY_EXP")
        .ok_or_else(|| Error::param("rolling_shutter", "The loaded image does not have the expected QHY GPS headers from NINA"))?;
    let line_period = img.meta.get_f64("QHY_LP").unwrap_or(0.0);
    let end_offset0 = img.meta.get_f64("QHY_OFF0").unwrap_or(0.0);
    let readout = img.meta.get_str("READOUTM").unwrap_or("").to_string();
    let end_vsync = img
        .meta
        .get_str("GPS_EUTC")
        .and_then(parse_fits_date_secs)
        .ok_or_else(|| Error::param("rolling_shutter", "The loaded image does not have the expected QHY GPS headers from NINA"))?;
    let flag = img.meta.get_i64("GPS_EFLG").unwrap_or(0).clamp(0, 255) as u8;
    let configured = img.meta.exposure().unwrap_or(0.0);
    if configured > 0.0 && (exposure - configured).abs() > 1e-3 {
        out.push(format!(
            "Exposure mismatch between what the QHY SDK reported and what it in the regular FITS header ({exposure:.4} vs {configured:.4})"
        ));
    }
    if !time_is_accurate(flag) {
        return Err(Error::param("rolling_shutter", format!("GPS timestamp will not be used because it's not locked (flag={flag})")));
    }
    // Y in the sensor's coordinates: a bottom-up image displays with the sensor's own rows.
    let ry = img.height() as i64;
    if !(0..ry).contains(&row) {
        return Err(Error::param("rolling_shutter", "Line is outside image"));
    }
    let mut y = row;
    if img.meta.display_top_down {
        y = ry - y - 1;
    }
    // A freshly loaded frame carries neither a crop offset nor a binning change to undo.
    let y_offset = if !readout.contains("2CMS") { 2.0 * line_period * ((y / 2) as f64) * 1e-3 } else { line_period * y as f64 * 1e-3 };
    let mut offset_seconds = (y_offset + end_offset0) * 1e-6;
    match moment {
        "start" => offset_seconds -= exposure,
        "middle" => offset_seconds -= exposure * 0.5,
        _ => {}
    }
    Ok(end_vsync + offset_seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::CardValue;

    /// The GPS epoch of the engine's `julian_sec_to_date` is 1995-10-10, and the FITS format is the
    /// one of `date_time_to_FITS_date`.
    #[test]
    fn the_dates_follow_plans_epoch() {
        assert_eq!(fits_date(0.0), "1995-10-10T00:00:00");
        assert_eq!(fits_date(86_400.0), "1995-10-11T00:00:00");
        let secs = parse_fits_date_secs("1995-10-10T00:00:00").expect("the epoch");
        assert_eq!(secs, 0.0);
        assert_eq!(fits_date(parse_fits_date_secs("2024-01-21T11:43:31.923").unwrap()), "2024-01-21T11:43:31.923000");
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        // The day number is the Unix one, so 1970-01-01 is day zero.
        assert_eq!(days_from_civil(1970, 1, 1), 0);
    }

    /// A rolling-shutter frame without the QHY timing keywords is refused.
    #[test]
    fn a_rolling_shutter_frame_needs_the_nina_keywords() {
        let img = Image::filled(64, 64, 1, 0.1).expect("the frame");
        let err = rolling_shutter_stamp(&img, 10, "end", &mut Vec::new()).expect_err("no QHY headers").to_string();
        assert!(err.contains("does not have the expected QHY GPS headers"), "{err}");
    }

    /// The row timestamp of a rolling-shutter frame follows `get_timestamp_for_pixel`: the line
    /// period is in nanoseconds and rows are read out by pairs unless the mode says 2CMS.
    #[test]
    fn the_rolling_shutter_stamp_follows_the_line_period() {
        let mut img = Image::filled(64, 100, 1, 0.1).expect("the frame");
        img.meta.set("QHY_EXP", CardValue::Real(2.0), "");
        img.meta.set("QHY_LP", CardValue::Int(10_000), "[ns] linePeriod");
        img.meta.set("QHY_OFF0", CardValue::Real(0.0), "");
        img.meta.set("READOUTM", CardValue::Str("Photographic DSO".into()), "");
        img.meta.set("GPS_EUTC", CardValue::Str("2024-01-21T11:43:31.923".into()), "");
        img.meta.set("GPS_EFLG", CardValue::Int(3), "");
        img.meta.set("EXPTIME", CardValue::Real(2.0), "");
        let mut messages = Vec::new();
        let start = rolling_shutter_stamp(&img, 0, "start", &mut messages).expect("row 0");
        let end = rolling_shutter_stamp(&img, 0, "end", &mut messages).expect("row 0");
        assert!((end - start - 2.0).abs() < 1e-9);
        // 10 000 ns per line, two rows per readout cycle: row 20 sits 2 * 10000 * 10 * 1e-3 µs
        // = 0.0002 s after the vsync.
        let base = parse_fits_date_secs("2024-01-21T11:43:31.923").unwrap();
        let stamp = rolling_shutter_stamp(&img, 20, "middle", &mut messages).expect("row 20");
        assert!((stamp - (base + 0.0002 - 1.0)).abs() < 1e-9, "{} vs {}", stamp, base + 0.0002 - 1.0);

        img.meta.set("GPS_EFLG", CardValue::Int(2), "");
        let err = rolling_shutter_stamp(&img, 20, "middle", &mut messages).expect_err("not locked").to_string();
        assert!(err.contains("not locked"), "{err}");
    }
}
