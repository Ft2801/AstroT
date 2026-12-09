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

use astrot_core::{CardValue, Error, Image, Result, SampleFormat};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::seqproc::{self, SeqJob};
use super::sequence::load_sequence;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// `struct _qhy_struct_raw` in bytes: four `uint32`, three `uint16`, four flags, three
/// 32-bit second counters with their 3-byte microseconds, and the 3-byte PPS count.
const QHY_HEADER_BYTES: usize = 44;

/// `julian_sec_to_date` counts from 1995-10-10T00:00:00 UTC (`g_date_time_new_utc(1995, 10, 10)`).
/// This is that day as a day number since the Unix epoch.
const GPS_EPOCH_DAYS: i64 = 9413;

const USAGE: &str = "gps [{-ro|-header|-crop=N} | row_number [start|s|end|e|middle|m]]";
const SEQ_USAGE: &str = "seqgps sequencename [-crop=N]";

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

/// `struct _qhy_struct`: the GPS metadata of one frame.
#[derive(Debug, Clone, Default, PartialEq)]
struct QhyHeader {
    sequence_number: u32,
    image_width: u16,
    image_height: u16,
    latitude: f64,
    longitude: f64,
    start_flag: u8,
    end_flag: u8,
    now_flag: u8,
    /// Seconds since the GPS epoch, microseconds included.
    start: Option<f64>,
    end: Option<f64>,
    now: Option<f64>,
    count_of_pps: u32,
    /// NINA writes the flags already shifted, the pixel row does not.
    flags_are_shifted: bool,
}

fn be16(b: &[u8], i: usize) -> u16 {
    (u16::from(b[i]) << 8) | u16::from(b[i + 1])
}

fn be24(b: &[u8], i: usize) -> u32 {
    (u32::from(b[i]) << 16) | (u32::from(b[i + 1]) << 8) | u32::from(b[i + 2])
}

fn be32(b: &[u8], i: usize) -> u32 {
    (u32::from(b[i]) << 24) | (u32::from(b[i + 1]) << 16) | (u32::from(b[i + 2]) << 8) | u32::from(b[i + 3])
}

/// `receiver_status`: the low two bits of the receiver flag, or the flag itself when shifted.
fn receiver_status(flag: u8, shifted: bool) -> &'static str {
    let receiver_flag = if shifted { flag } else { (flag & 48) >> 4 };
    match receiver_flag {
        0 => "just powered on",
        1 => "not locked",
        2 => "not locked but data valid",
        3 => "locked and valid",
        _ => "?",
    }
}

/// `time_is_accurate`: the receiver flag says the time is locked.
fn time_is_accurate(shifted_flag: u8) -> bool {
    shifted_flag == 3
}

/// The bytes the packed header is read from: the engine `memcpy`s the first pixels as WORDs and
/// decodes the fields big-endian, so pixel `w` contributes `(hi, lo)` in that order.
fn header_bytes(img: &Image) -> Result<Vec<u8>> {
    let Samples::Words(words) = cfa::plan_plane(img, 0) else {
        return Err(Error::param("gps", "GPS metadata can only be extracted on RAW images"));
    };
    Ok(words.iter().take(QHY_HEADER_BYTES / 2).flat_map(|w| [(w >> 8) as u8, (*w & 0xFF) as u8]).collect())
}

/// `parse_gps_image`: read the metadata from the first pixel row, without touching the image.
/// `Ok(None)` when the row does not hold plausible GPS data (the engine returns 1), `Err` when the
/// frame cannot carry the metadata at all (the engine returns -1).
fn parse_gps_image(img: &Image) -> Result<Option<QhyHeader>> {
    if img.meta.plan_float
        || !matches!(img.meta.source_format, Some(SampleFormat::U8 | SampleFormat::U16 | SampleFormat::I16))
        || img.width() < 128
    {
        return Err(Error::param("gps", "GPS metadata can only be extracted on RAW images"));
    }
    let b = header_bytes(img)?;
    if b.len() < QHY_HEADER_BYTES {
        return Err(Error::param("gps", "GPS metadata can only be extracted on RAW images"));
    }
    let mut q = QhyHeader { sequence_number: be32(&b, 0), image_width: be16(&b, 5), image_height: be16(&b, 7), ..QhyHeader::default() };
    let lat = be32(&b, 9);
    let mut latitude = f64::from((lat % 1_000_000_000) / 10_000_000) + f64::from(lat % 10_000_000) / 6_000_000.0;
    if lat > 1_000_000_000 {
        latitude = -latitude;
    }
    q.latitude = latitude;
    let lon = be32(&b, 13);
    let mut longitude = f64::from((lon % 1_000_000_000) / 1_000_000) + f64::from(lon % 1_000_000) / 600_000.0;
    if lon > 1_000_000_000 {
        longitude = -longitude;
    }
    q.longitude = longitude;

    // The seconds counters are Julian seconds since 1995-10-10 and the microseconds are stored
    // as tenths of a microsecond.
    let stamp = |secs: u32, us: u32| f64::from(secs) + f64::from(us) / 10.0 / 1e6;
    let js_start = be32(&b, 18);
    let js_end = be32(&b, 26);
    let js_now = be32(&b, 34);
    q.start_flag = b[17];
    q.end_flag = b[25];
    q.now_flag = b[33];
    q.start = Some(stamp(js_start, be24(&b, 22)));
    q.end = Some(stamp(js_end, be24(&b, 30)));
    q.now = Some(stamp(js_now, be24(&b, 38)));
    q.count_of_pps = be24(&b, 41);

    // Diagnose the validity of the metadata: SharpCap sets DATE-OBS to 0001-01-01T00:00:00 when
    // the GPS loses its lock, and that must not be read as an offset of two millennia.
    let exposure = img.meta.exposure().unwrap_or(0.0);
    let mut offset_s = 0.0f64;
    if let Some(date_obs) = img.meta.get_str("DATE-OBS").and_then(parse_fits_date_secs) {
        offset_s = (q.start.unwrap_or(0.0) - date_obs).round();
        if date_obs <= -(GPS_EPOCH_DAYS as f64) * 86_400.0 {
            offset_s = 0.0;
        }
    }
    let bad = f64::from(q.image_width) > 12000.0
        || f64::from(q.image_height) > 9000.0
        || !(-180.0..=360.0).contains(&q.longitude)
        || !(-90.0..=90.0).contains(&q.latitude)
        || js_end < js_start
        || f64::from(js_end - js_start) > exposure.round() + 1.0
        || !(-900.0..=900.0).contains(&offset_s);
    if bad {
        return Ok(None);
    }
    Ok(Some(q))
}

/// `parse_gps_from_header`: the same metadata from the `GPS_*` keywords NINA writes.
fn parse_gps_from_header(img: &Image) -> Result<QhyHeader> {
    let mut q = QhyHeader { flags_are_shifted: true, ..QhyHeader::default() };
    let flag = |keys: &[&str]| -> u8 { keys.iter().find_map(|k| img.meta.get_i64(k)).unwrap_or(0).clamp(0, 255) as u8 };
    q.image_width = img.meta.get_i64("GPS_W").unwrap_or(0).clamp(0, u16::MAX as i64) as u16;
    q.image_height = img.meta.get_i64("GPS_H").unwrap_or(0).clamp(0, u16::MAX as i64) as u16;
    q.latitude = img.meta.get_f64("GPS_LAT").unwrap_or(0.0);
    q.longitude = img.meta.get_f64("GPS_LON").unwrap_or(0.0);
    q.start_flag = flag(&["GPS_SFLG"]);
    q.end_flag = flag(&["GPS_EFLG"]);
    q.now_flag = flag(&["GPS_NFLG"]);
    q.count_of_pps = img.meta.get_i64("GPS_PPS").unwrap_or(0).clamp(0, i64::from(u32::MAX)) as u32;
    q.start = img.meta.get_str("GPS_SUTC").and_then(parse_fits_date_secs);
    q.end = img.meta.get_str("GPS_EUTC").and_then(parse_fits_date_secs);
    if q.start.is_none() || q.end.is_none() {
        return Err(Error::param("gps", "The loaded image does not have the expected QHY GPS headers from NINA"));
    }

    let exposure = img.meta.exposure().unwrap_or(0.0);
    let real_exposure = q.end.unwrap_or(0.0) - q.start.unwrap_or(0.0);
    let mut offset_s = 0.0f64;
    if let Some(date_obs) = img.meta.get_str("DATE-OBS").and_then(parse_fits_date_secs) {
        offset_s = (q.start.unwrap_or(0.0) - date_obs).round();
        if date_obs <= -(GPS_EPOCH_DAYS as f64) * 86_400.0 {
            offset_s = 0.0;
        }
    }
    let bad = f64::from(q.image_width) > 12000.0
        || f64::from(q.image_height) > 9000.0
        || !(-180.0..=360.0).contains(&q.longitude)
        || !(-90.0..=90.0).contains(&q.latitude)
        || real_exposure > exposure.round() + 1.0
        || real_exposure < 0.0
        || !(-900.0..=900.0).contains(&offset_s);
    if bad {
        return Err(Error::param("gps", "Extracted metadata seems incorrect, ignoring"));
    }
    if real_exposure == 0.0 && exposure > 0.001 {
        return Err(Error::param("gps", format!("Exposures don't match: {real_exposure:.3} from GPS, {exposure} in header")));
    }
    if !time_is_accurate(q.start_flag) || !time_is_accurate(q.end_flag) || !time_is_accurate(q.now_flag) {
        return Err(Error::param("gps", "Time is reported inaccurate, not using GPS data"));
    }
    Ok(q)
}

/// `print_qhy_data`: the log of `gps -ro` and `gps -header`.
fn print_qhy_data(q: &QhyHeader, out: &mut Vec<String>) {
    out.push(format!("sequence number: {}", q.sequence_number));
    out.push(format!("image dimensions: {} x {}", q.image_width, q.image_height));
    out.push(format!("lat/long: {}, {}", q.latitude, q.longitude));
    out.push(format!("start flag: receiver is {}", receiver_status(q.start_flag, q.flags_are_shifted)));
    out.push(format!("start date: {}", q.start.map(fits_date).unwrap_or_default()));
    out.push(format!("end flag: receiver is {}", receiver_status(q.end_flag, q.flags_are_shifted)));
    out.push(format!("end date: {}", q.end.map(fits_date).unwrap_or_default()));
    let exposure = q.end.unwrap_or(0.0) - q.start.unwrap_or(0.0);
    out.push(format!("measured exposure (end - start): {exposure} seconds"));
    if let Some(now) = q.now {
        out.push(format!("now flag: receiver is {}", receiver_status(q.now_flag, q.flags_are_shifted)));
        out.push(format!("now date: {}", fits_date(now)));
    }
    if q.count_of_pps != 0 {
        let state = if q.count_of_pps > 9_999_000 && q.count_of_pps < 10_000_000 { "ok" } else { "bad" };
        out.push(format!("PPS count: {} ({state})", q.count_of_pps));
    }
}

/// `update_fit_from_qhy_header`: replace `DATE-OBS` and `EXPTIME` with the GPS values.
fn update_from_qhy(img: &mut Image, q: &QhyHeader, out: &mut Vec<String>) -> Result<()> {
    let instrume = img.meta.get_str("INSTRUME").unwrap_or("").to_string();
    if instrume.contains("QHY268") || instrume.contains("QHY600") {
        // rolling shutter: the pixel row is not a metadata row
        return Ok(());
    }
    let real_exposure = q.end.unwrap_or(0.0) - q.start.unwrap_or(0.0);
    if real_exposure > 1801.0 || real_exposure <= 0.0 {
        return Err(Error::param("gps", "Extracted metadata seems incorrect, assuming this is not an image containing some"));
    }
    let configured = img.meta.exposure().unwrap_or(0.0);
    if ((configured + real_exposure) / (2.0 * real_exposure) - 1.0).abs() > 0.05 {
        return Err(Error::param(
            "gps",
            format!(
                "Discrepancy in configured ({configured:.3}) and actual exposure ({real_exposure:.4}), likely caused by a bad calibration, discarding data"
            ),
        ));
    }
    img.meta.set("EXPTIME", CardValue::Real(real_exposure), "");
    if let Some(start) = q.start {
        img.meta.set("DATE-OBS", CardValue::Str(fits_date(start)), "");
    }
    let shift = |flag: u8| if q.flags_are_shifted { flag } else { (flag & 48) >> 4 };
    let locked = shift(q.start_flag) == 3
        && shift(q.end_flag) == 3
        && shift(q.now_flag) == 3
        && q.count_of_pps > 9_999_000
        && q.count_of_pps < 10_000_000;
    out.push(if locked {
        "DATE-OBS and EXPTIME overwritten by GPS metadata. GPS_* keys untouched".to_string()
    } else {
        "Warning: DATE-OBS and EXPTIME overwritten by GPS metadata, but GPS was not locked. GPS_* keys untouched".to_string()
    });
    img.meta.push_history("DATE-OBS and EXPTIME overwritten by GPS metadata");
    Ok(())
}

/// `gps_extract_image_hook`: read the metadata, replace the two keywords and drop the row.
fn extract_hook(img: &mut Image, rows: usize, out: &mut Vec<String>) -> Result<()> {
    let q = parse_gps_image(img)?
        .ok_or_else(|| Error::param("gps", "Extracted metadata seems incorrect, assuming this is not an image containing some"))?;
    update_from_qhy(img, &q, out)?;
    let top_down = img.meta.get_str("ROWORDER").is_some_and(|r| r.trim().eq_ignore_ascii_case("TOP-DOWN"));
    let (w, h) = (img.width(), img.height());
    if rows >= h {
        return Err(Error::param("gps", "The metadata row is the whole image, aborting"));
    }
    let y = if top_down { 0 } else { rows };
    let (cropped, _) = super::geometry::crop_image(img, [0, y, w, h - rows], true)?;
    *img = cropped;
    Ok(())
}

/// `get_timestamp_for_pixel`, with the rolling-shutter keyword set of `read_qhy_gps_data`.
pub(super) fn rolling_shutter_stamp(img: &Image, row: i64, moment: &str, out: &mut Vec<String>) -> Result<f64> {
    let exposure = img
        .meta
        .get_f64("QHY_EXP")
        .ok_or_else(|| Error::param("gps", "The loaded image does not have the expected QHY GPS headers from NINA"))?;
    let line_period = img.meta.get_f64("QHY_LP").unwrap_or(0.0);
    let end_offset0 = img.meta.get_f64("QHY_OFF0").unwrap_or(0.0);
    let readout = img.meta.get_str("READOUTM").unwrap_or("").to_string();
    let end_vsync = img
        .meta
        .get_str("GPS_EUTC")
        .and_then(parse_fits_date_secs)
        .ok_or_else(|| Error::param("gps", "The loaded image does not have the expected QHY GPS headers from NINA"))?;
    let flag = img.meta.get_i64("GPS_EFLG").unwrap_or(0).clamp(0, 255) as u8;
    let configured = img.meta.exposure().unwrap_or(0.0);
    if configured > 0.0 && (exposure - configured).abs() > 1e-3 {
        out.push(format!(
            "Exposure mismatch between what the QHY SDK reported and what it in the regular FITS header ({exposure:.4} vs {configured:.4})"
        ));
    }
    if !time_is_accurate(flag) {
        return Err(Error::param("gps", format!("GPS timestamp will not be used because it's not locked (flag={flag})")));
    }
    // Y in the sensor's coordinates: a bottom-up image displays with the sensor's own rows.
    let ry = img.height() as i64;
    if !(0..ry).contains(&row) {
        return Err(Error::param("gps", "Line is outside image"));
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

// ----------------------------------------------------------------- the commands

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GpsParams {
    /// `extract`, `read` (`-ro`), `header` (`-header`) or `row`.
    action: String,
    #[serde(default)]
    row: i64,
    #[serde(default)]
    moment: String,
    #[serde(default)]
    crop: usize,
    /// The GPS window: `image`, or `sequence` (the window then runs `seqgps` on `seq`).
    #[serde(default = "on_image")]
    on: String,
    #[serde(default)]
    seq: String,
    #[serde(default = "seq_crop")]
    seqcrop: usize,
}

fn seq_crop() -> usize {
    6
}

fn on_image() -> String {
    "image".into()
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = GpsParams {
        action: "extract".into(),
        row: 0,
        moment: "middle".into(),
        crop: 1,
        on: on_image(),
        seq: String::new(),
        seqcrop: seq_crop(),
    };
    if args.len() > 2 {
        return Err(Error::param("gps", "Error parsing arguments, aborting."));
    }
    if let Some(first) = args.first() {
        let as_row = first.parse::<i64>().ok();
        match as_row {
            Some(row) => {
                if args.len() > 1 {
                    p.moment = match args[1].as_str() {
                        "start" | "s" => "start".to_string(),
                        "end" | "e" => "end".to_string(),
                        "middle" | "m" => "middle".to_string(),
                        other => return Err(Error::param("gps", format!("Unknown parameter {other}, aborting."))),
                    };
                }
                p.action = "row".into();
                p.row = row;
            }
            None => {
                if args.len() > 1 {
                    return Err(Error::param("gps", "Error parsing arguments, aborting."));
                }
                if first == "-header" {
                    p.action = "header".into();
                } else if first == "-ro" {
                    p.action = "read".into();
                } else if let Some(v) = first.strip_prefix("-crop=") {
                    let rows = words::int(v, "crop")?;
                    if !(0..=6).contains(&rows) {
                        return Err(Error::param("gps", "Invalid argument, aborting."));
                    }
                    p.crop = rows as usize;
                } else {
                    return Err(Error::param("gps", format!("Unknown parameter {first}, aborting.")));
                }
            }
        }
    }
    ser(&p)
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: GpsParams = de(v)?;
    let mut messages = Vec::new();
    match p.action.as_str() {
        "read" => {
            let q = parse_gps_image(e.image()?)?;
            let Some(q) = q else {
                return Err(Error::param("gps", "Extracted metadata seems incorrect, assuming this is not an image containing some"));
            };
            print_qhy_data(&q, &mut messages);
            Ok(Outcome { messages, data: None })
        }
        "header" => {
            let q = parse_gps_from_header(e.image()?)?;
            print_qhy_data(&q, &mut messages);
            Ok(Outcome { messages, data: None })
        }
        "row" => {
            let stamp = rolling_shutter_stamp(e.image()?, p.row, &p.moment, &mut messages)?;
            messages.push(format!("{:4}: {} (exposure {})", p.row, fits_date(stamp), p.moment));
            Ok(Outcome { messages, data: Some(json!({ "row": p.row, "date": fits_date(stamp) })) })
        }
        _ => {
            let rows = p.crop;
            extract_hook(e.image_mut()?, rows, &mut messages)?;
            messages.push(format!("Successfully extracted metadata and cropped {rows} row(s) of the image"));
            Ok(Outcome { messages, data: None })
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SeqGpsParams {
    seq: String,
    crop: usize,
}

fn parse_seqgps(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err(SEQ_USAGE));
    }
    let mut crop = 6usize;
    for a in &args[1..] {
        let Some(v) = a.strip_prefix("-crop=") else {
            return Err(Error::param("seqgps", format!("Unknown parameter {a}, aborting.")));
        };
        let rows = words::int(v, "crop")?;
        if !(0..=6).contains(&rows) {
            return Err(Error::param("seqgps", "Invalid argument, aborting."));
        }
        crop = rows as usize;
    }
    ser(&SeqGpsParams { seq: args[0].clone(), crop })
}

fn exec_seqgps(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqGpsParams = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let rows = p.crop;
    let job = SeqJob {
        description: "GPS metadata extraction",
        prefixes: vec!["gps_".to_string()],
        seq_for: Some(0),
        stop_on_error: true,
        format: seqproc::data_type_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, mut img| {
        let mut messages = Vec::new();
        extract_hook(&mut img, rows, &mut messages)?;
        Ok(vec![img])
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "gps",
            aliases: &[],
            usage: USAGE,
            summary: "Read the QHY GPS metadata of a frame, or the timestamp of one pixel row of a rolling-shutter frame",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: true,
            parse,
            exec,
            params: &[],
        },
        CommandSpec {
            name: "seqgps",
            aliases: &[],
            usage: SEQ_USAGE,
            summary: "Read the QHY GPS metadata of every frame of a sequence and remove the metadata rows",
            origins: &[Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_seqgps,
            exec: exec_seqgps,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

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

    /// The arguments of the reference: no option extracts, `-ro` reads, `-header` reads the
    /// keywords, a number computes the timestamp of a row.
    #[test]
    fn the_arguments_follow_the_reference() {
        let p: GpsParams = de(&parse(&args(&[])).expect("no argument")).expect("params");
        assert_eq!((p.action.as_str(), p.crop), ("extract", 1));
        let p: GpsParams = de(&parse(&args(&["-crop=3"])).expect("-crop")).expect("params");
        assert_eq!((p.action.as_str(), p.crop), ("extract", 3));
        let p: GpsParams = de(&parse(&args(&["-ro"])).expect("-ro")).expect("params");
        assert_eq!(p.action, "read");
        let p: GpsParams = de(&parse(&args(&["-header"])).expect("-header")).expect("params");
        assert_eq!(p.action, "header");
        let p: GpsParams = de(&parse(&args(&["1234", "s"])).expect("row")).expect("params");
        assert_eq!((p.action.as_str(), p.row, p.moment.as_str()), ("row", 1234, "start"));
        assert!(parse(&args(&["-crop=7"])).is_err(), "at most six rows");
        assert!(parse(&args(&["1", "2", "3"])).is_err(), "three words are refused");
        assert!(parse(&args(&["-bogus"])).is_err());
        assert!(parse(&args(&["10", "maybe"])).is_err());
        assert!(parse(&args(&["-ro", "-crop=2"])).is_err(), "only one option at a time");
    }

    /// A frame without the packed row is refused with the message of the reference.
    #[test]
    fn a_frame_without_the_row_is_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(64, 64, 1, 0.5).expect("the frame"));
        let err = e.exec_line("gps -ro").expect_err("too narrow to hold the header").to_string();
        assert!(err.contains("GPS metadata can only be extracted on RAW images"), "{err}");
    }

    /// A floating-point frame cannot hold the packed row either.
    #[test]
    fn a_float_frame_is_refused() {
        let mut img = Image::filled(256, 32, 1, 0.5).expect("the frame");
        img.meta.plan_float = true;
        let err = parse_gps_image(&img).expect_err("a float frame").to_string();
        assert!(err.contains("RAW images"), "{err}");
    }

    /// A row whose declared dimensions cannot be a real sensor is not applied, and the frame is
    /// left untouched.
    #[test]
    fn an_implausible_row_is_not_applied() {
        let mut img = Image::filled(256, 32, 1, 0.0).expect("the frame");
        img.meta.source_format = Some(SampleFormat::U16);
        img.meta.set("EXPTIME", CardValue::Real(10.0), "");
        let mut b = [0u8; QHY_HEADER_BYTES];
        b[5..7].copy_from_slice(&20000u16.to_be_bytes()); // wider than any QHY sensor
        let words: Vec<f32> = b.chunks(2).map(|p| f32::from(u16::from_be_bytes([p[0], p[1]])) / 65535.0).collect();
        img.plane_mut(0).expect("the plane")[..words.len()].copy_from_slice(&words);
        let mut messages = Vec::new();
        let err = extract_hook(&mut img, 1, &mut messages).expect_err("refused").to_string();
        assert!(err.contains("Extracted metadata seems incorrect"), "{err}");
        assert_eq!(img.height(), 32, "the image is left untouched");
    }

    /// The packed row is decoded as the engine does: big-endian fields over the two bytes of every
    /// pixel, latitude `SDDMMMMMMM` and longitude `SDDMMMMMMM` in ten-thousandths of a minute.
    #[test]
    fn the_packed_row_is_decoded_big_endian() {
        // 22 pixels of a 256 wide frame; the rest of the row stays at zero.
        let mut img = Image::filled(256, 8, 1, 0.0).expect("the frame");
        img.meta.source_format = Some(SampleFormat::U16);
        let mut b = [0u8; QHY_HEADER_BYTES];
        b[0..4].copy_from_slice(&4242u32.to_be_bytes()); // sequence number
        b[5..7].copy_from_slice(&1936u16.to_be_bytes()); // width
        b[7..9].copy_from_slice(&1024u16.to_be_bytes()); // height
        let lat = 45u32 * 10_000_000 + 28u32 * 100_000; // 45 deg 28 min
        b[9..13].copy_from_slice(&lat.to_be_bytes());
        let lon = 9u32 * 1_000_000 + 11u32 * 10_000; // 9 deg 11 min
        b[13..17].copy_from_slice(&lon.to_be_bytes());
        b[17] = 51; // receiver flag 3 in bits 4-5: locked
        b[18..22].copy_from_slice(&1_000u32.to_be_bytes());
        b[22..25].copy_from_slice(&[0, 0, 0]);
        b[25] = 51;
        b[26..30].copy_from_slice(&1_020u32.to_be_bytes());
        b[30..33].copy_from_slice(&[0, 0, 0]);
        b[33] = 51;
        b[34..38].copy_from_slice(&1_020u32.to_be_bytes());
        b[41..44].copy_from_slice(&[0x98, 0x96, 0x7F]); // 9_999_999
        let words: Vec<f32> = b.chunks(2).map(|p| f32::from(u16::from_be_bytes([p[0], p[1]])) / 65535.0).collect();
        // FITS row 0 is the first row of the engine's memory order, and the test frames are stored
        // bottom-up, so it starts at index 0.
        img.plane_mut(0).expect("the plane")[..words.len()].copy_from_slice(&words);
        img.meta.set("EXPTIME", CardValue::Real(20.0), "");

        let q = parse_gps_image(&img).expect("the row decodes").expect("the row is plausible");
        assert_eq!((q.sequence_number, q.image_width, q.image_height), (4242, 1936, 1024));
        assert!((q.latitude - 45.466_667).abs() < 1e-5, "{}", q.latitude);
        assert!((q.longitude - 9.183_333).abs() < 1e-5, "{}", q.longitude);
        assert_eq!(q.count_of_pps, 9_999_999);
        assert!((q.end.unwrap() - q.start.unwrap() - 20.0).abs() < 1e-6);
        let mut messages = Vec::new();
        print_qhy_data(&q, &mut messages);
        assert!(messages.iter().any(|m| m.contains("receiver is locked and valid")), "{messages:?}");
    }

    /// The extraction replaces the two keywords, adds the history entry and removes the row.
    #[test]
    fn the_extraction_rewrites_the_header_and_drops_the_row() {
        let mut img = Image::filled(256, 32, 1, 0.0).expect("the frame");
        img.meta.source_format = Some(SampleFormat::U16);
        let mut b = [0u8; QHY_HEADER_BYTES];
        b[5..7].copy_from_slice(&1936u16.to_be_bytes());
        b[7..9].copy_from_slice(&1024u16.to_be_bytes());
        b[17] = 51;
        b[18..22].copy_from_slice(&1_000u32.to_be_bytes());
        b[25] = 51;
        b[26..30].copy_from_slice(&1_060u32.to_be_bytes());
        b[33] = 51;
        b[34..38].copy_from_slice(&1_060u32.to_be_bytes());
        b[41..44].copy_from_slice(&[0x98, 0x96, 0x7F]);
        let words: Vec<f32> = b.chunks(2).map(|p| f32::from(u16::from_be_bytes([p[0], p[1]])) / 65535.0).collect();
        img.plane_mut(0).expect("the plane")[..words.len()].copy_from_slice(&words);
        img.meta.set("EXPTIME", CardValue::Real(60.0), "");

        let mut messages = Vec::new();
        extract_hook(&mut img, 1, &mut messages).expect("the extraction");
        assert_eq!(img.height(), 31, "one metadata row is removed");
        assert_eq!(img.meta.exposure(), Some(60.0));
        assert_eq!(img.meta.get_str("DATE-OBS"), Some("1995-10-10T00:16:40"), "the GPS start, not the old DATE-OBS");
        assert!(img.meta.history.iter().any(|h| h.contains("overwritten by GPS metadata")), "{:?}", img.meta.history);
    }

    /// A rolling-shutter frame without the QHY timing keywords is refused.
    #[test]
    fn a_rolling_shutter_frame_needs_the_nina_keywords() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(64, 64, 1, 0.1).expect("the frame"));
        let err = e.exec_line("gps 10").expect_err("no QHY headers").to_string();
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

    #[test]
    fn seqgps_extracts_qhy_metadata_across_a_sequence() {
        let dir = std::env::temp_dir().join(format!("astrot-seqgps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut frame = Image::filled(256, 32, 1, 0.0).expect("frame");
        frame.meta.source_format = Some(SampleFormat::U16);
        let mut b = [0u8; QHY_HEADER_BYTES];
        b[5..7].copy_from_slice(&1936u16.to_be_bytes());
        b[7..9].copy_from_slice(&1024u16.to_be_bytes());
        b[17] = 51;
        b[18..22].copy_from_slice(&1_000u32.to_be_bytes());
        b[25] = 51;
        b[26..30].copy_from_slice(&1_060u32.to_be_bytes());
        b[33] = 51;
        b[34..38].copy_from_slice(&1_060u32.to_be_bytes());
        b[41..44].copy_from_slice(&[0x98, 0x96, 0x7F]);
        let words: Vec<f32> = b.chunks(2).map(|p| f32::from(u16::from_be_bytes([p[0], p[1]])) / 65535.0).collect();
        frame.plane_mut(0).unwrap()[..words.len()].copy_from_slice(&words);
        frame.meta.set("EXPTIME", CardValue::Real(60.0), "");
        for i in 1..=2 {
            astrot_io::save(
                dir.join(format!("light_{i:05}.fit")),
                &frame,
                &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), sample: SampleFormat::U16, ..Default::default() },
            )
            .unwrap();
        }
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("seqgps light_ -crop=1").expect("seqgps");
        assert!(out.messages.iter().any(|m| m.contains("Sequence processing")), "{:?}", out.messages);
        let first = astrot_io::load(dir.join("gps_light_00001.fit")).unwrap();
        assert_eq!(first.height(), 31);
        assert_eq!(first.meta.get_str("DATE-OBS"), Some("1995-10-10T00:16:40"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
