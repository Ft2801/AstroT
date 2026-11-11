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

//! The AstroBin Exporter of SASPro (`astrobin_exporter.py`): the headers of the light frames are
//! grouped by night, filter and exposure into the acquisition rows AstroBin imports as CSV. The
//! values the headers do not carry (f-number, calibration frame counts, Bortle, SQM, FWHM) come
//! from the window; filter names can be mapped on AstroBin filter IDs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The columns of the AstroBin acquisition CSV, in its order.
const COLUMNS: [&str; 17] = [
    "date",
    "filter",
    "number",
    "duration",
    "gain",
    "iso",
    "binning",
    "sensorCooling",
    "fNumber",
    "darks",
    "flats",
    "flatDarks",
    "bias",
    "bortle",
    "meanSqm",
    "meanFwhm",
    "temperature",
];

/// What the exporter reads from one frame (`_read_headers`).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Frame {
    pub filter: String,
    pub exposure: f64,
    pub gain: String,
    pub iso: String,
    pub binning: String,
    pub ccd_temp: f64,
    pub foc_temp: f64,
    pub dark: String,
    pub flat: String,
    pub flat_dark: String,
    pub bias: String,
    pub bortle: String,
    pub sqm: String,
    pub fwhm: String,
    pub date_obs: String,
}

/// A card as text: strings as they are, numbers without a needless fraction.
fn text_of(meta: &astrot_core::Metadata, key: &str) -> Option<String> {
    let card = meta.card(key)?;
    if let Some(s) = card.value.as_str() {
        return Some(s.trim().to_string());
    }
    card.value.as_f64().map(|v| if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{v}") })
}

pub(crate) fn frame_of(meta: &astrot_core::Metadata) -> Frame {
    let t = |k: &str| text_of(meta, k).unwrap_or_else(|| "0".to_string());
    let binning =
        ["XBINNING", "XBIN", "CCDXBIN"].iter().find_map(|k| meta.get_f64(k).map(|v| format!("{}", v as i64))).unwrap_or_else(|| "0".into());
    Frame {
        filter: text_of(meta, "FILTER").filter(|s| !s.is_empty()).unwrap_or_else(|| "Unknown".into()),
        exposure: meta.get_f64("EXPOSURE").or_else(|| meta.get_f64("EXPTIME")).unwrap_or(0.0),
        gain: t("GAIN"),
        iso: t("ISO"),
        binning,
        ccd_temp: meta.get_f64("CCD-TEMP").unwrap_or(0.0),
        foc_temp: meta.get_f64("FOCTEMP").unwrap_or(0.0),
        dark: t("DARK"),
        flat: t("FLAT"),
        flat_dark: t("FLATDARK"),
        bias: t("BIAS"),
        bortle: t("BORTLE"),
        sqm: t("MEAN_SQM"),
        fwhm: t("MEAN_FWHM"),
        date_obs: text_of(meta, "DATE-OBS").unwrap_or_default(),
    }
}

/// `_night_date_str`: the observation date in local time, one night from noon to noon when
/// `noon_to_noon` (a frame taken after midnight belongs to the evening before).
pub(crate) fn night_date(date_obs: &str, noon_to_noon: bool, offset: chrono::FixedOffset) -> String {
    let s = date_obs.trim();
    if s.is_empty() || s == "0" {
        return "0".into();
    }
    let parsed = chrono::DateTime::parse_from_rfc3339(s)
        .map(|d| d.naive_utc())
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f"))
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"));
    let Ok(utc) = parsed else { return s.split('T').next().unwrap_or(s).to_string() };
    let mut local = utc + chrono::Duration::seconds(i64::from(offset.local_minus_utc()));
    if noon_to_noon {
        local -= chrono::Duration::hours(12);
    }
    local.date().format("%Y-%m-%d").to_string()
}

/// One acquisition row being built: its fields, the frames counted, the sum and the count of the
/// focuser temperatures.
type Group<'a> = (BTreeMap<&'a str, String>, usize, f64, usize);

/// The values of the window the headers fall back on (`_fallback`).
#[derive(Debug, Clone, Default)]
pub(crate) struct Globals {
    pub fnumber: String,
    pub darks: String,
    pub flats: String,
    pub flat_darks: String,
    pub bias: String,
    pub bortle: String,
    pub sqm: String,
    pub fwhm: String,
}

fn fallback(header: &str, global: &str) -> String {
    let (h, g) = (header.trim(), global.trim());
    if matches!(h, "" | "0" | "0.0") && !g.is_empty() {
        return g.to_string();
    }
    if h.is_empty() { "0".into() } else { h.to_string() }
}

fn has_gain(v: &str) -> bool {
    let v = v.trim();
    !v.is_empty() && v.parse::<f64>().map(|g| g != 0.0).unwrap_or(true)
}

/// `_recompute` and `_rows_to_csv_str`: the frames grouped by night, filter and exposure, the
/// CSV text with the ISO column dropped when a row has a gain.
pub(crate) fn build_csv(
    frames: &[Frame],
    globals: &Globals,
    filter_map: &BTreeMap<String, String>,
    noon_to_noon: bool,
    offset: chrono::FixedOffset,
) -> (String, usize) {
    // key: (date, filter id, exposure in milliseconds)
    let mut groups: BTreeMap<(String, String, i64), Group> = BTreeMap::new();
    for f in frames {
        let date = night_date(&f.date_obs, noon_to_noon, offset);
        let filter = filter_map.get(&f.filter).cloned().unwrap_or_else(|| f.filter.clone());
        let key = (date.clone(), filter.clone(), (f.exposure * 1000.0).round() as i64);
        let entry = groups.entry(key).or_insert_with(|| (BTreeMap::new(), 0, 0.0, 0));
        let row = &mut entry.0;
        row.insert("date", date);
        row.insert("filter", filter);
        row.insert("duration", if f.exposure.fract() == 0.0 { format!("{:.1}", f.exposure) } else { format!("{}", f.exposure) });
        row.insert("gain", f.gain.clone());
        row.insert("iso", f.iso.clone());
        row.insert("binning", f.binning.clone());
        row.insert("sensorCooling", format!("{}", if f.ccd_temp != 0.0 { f.ccd_temp.round() as i64 } else { 0 }));
        row.insert("fNumber", if globals.fnumber.trim().is_empty() { "0".into() } else { globals.fnumber.trim().to_string() });
        row.insert("darks", fallback(&f.dark, &globals.darks));
        row.insert("flats", fallback(&f.flat, &globals.flats));
        row.insert("flatDarks", fallback(&f.flat_dark, &globals.flat_darks));
        row.insert("bias", fallback(&f.bias, &globals.bias));
        row.insert("bortle", fallback(&f.bortle, &globals.bortle));
        row.insert("meanSqm", fallback(&f.sqm, &globals.sqm));
        row.insert("meanFwhm", fallback(&f.fwhm, &globals.fwhm));
        entry.1 += 1;
        if f.foc_temp != 0.0 {
            entry.2 += f.foc_temp;
            entry.3 += 1;
        }
    }
    let mut rows: Vec<BTreeMap<&str, String>> = Vec::new();
    for (_, (mut row, count, temp_sum, temp_n)) in groups {
        row.insert("number", count.to_string());
        row.insert("temperature", if temp_n > 0 { format!("{}", (temp_sum / temp_n as f64).round() as i64) } else { "0".into() });
        if has_gain(row.get("gain").map(String::as_str).unwrap_or("")) {
            row.insert("iso", String::new());
        }
        rows.push(row);
    }
    let drop_iso = rows.iter().any(|r| has_gain(r.get("gain").map(String::as_str).unwrap_or("")));
    let fields: Vec<&str> = COLUMNS.iter().copied().filter(|c| !(drop_iso && *c == "iso")).collect();
    let quote = |v: &str| if v.contains([',', '"', '\n']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() };
    let mut out = fields.join(",") + "\r\n";
    for r in &rows {
        out += &crate::parx::map_collect(&fields[..], |f| quote(r.get(f).map(String::as_str).unwrap_or(""))).join(",");
        out += "\r\n";
    }
    (out, rows.len())
}

/// The light frames of a folder or a list, as the exporter accepts them.
fn frame_files(e: &Engine, p: &Value) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    if let Some(dir) = p.get("frames_dir").and_then(Value::as_str).filter(|d| !d.trim().is_empty()) {
        let dir = e.resolve(dir.trim());
        files.extend(std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| {
            p.extension().is_some_and(|x| matches!(x.to_string_lossy().to_ascii_lowercase().as_str(), "fit" | "fits" | "fts" | "xisf"))
        }));
    }
    match p.get("frames_files") {
        Some(Value::String(list)) => {
            files.extend(list.split([',', '\n', ';']).map(str::trim).filter(|s| !s.is_empty()).map(|f| e.resolve(f)))
        }
        Some(Value::Array(list)) => files.extend(list.iter().filter_map(Value::as_str).map(|f| e.resolve(f.trim()))),
        _ => {}
    }
    files.sort();
    files.dedup();
    files
}

fn read_frame(path: &Path) -> Result<Frame> {
    let is_xisf = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("xisf"));
    let meta = if is_xisf { astrot_io::load(path)?.meta } else { astrot_fits::read_metadata(path)?.0 };
    Ok(frame_of(&meta))
}

/// `"Ha=4655, OIII=4664"`: the AstroBin ID of each filter name.
fn filter_map_of(text: &str) -> BTreeMap<String, String> {
    text.split([',', '\n', ';'])
        .filter_map(|pair| pair.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect()
}

fn parse_astrobin(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(
            "astrobin_export -dir=folder [-files=a.fit,b.fit] [-out=acquisitions.csv] [-fnumber=] [-darks=] [-flats=] [-flatdarks=] [-bias=] [-bortle=] [-sqm=] [-fwhm=] [-filters=Name=ID,...] [-noon]",
        ));
    }
    let t = |k: &str| words::opt(args, k).unwrap_or("").to_string();
    Ok(json!({
        "frames_dir": t("dir"), "frames_files": t("files"), "out": t("out"),
        "fnumber": t("fnumber"), "darks": t("darks"), "flats": t("flats"), "flatdarks": t("flatdarks"),
        "bias": t("bias"), "bortle": t("bortle"), "sqm": t("sqm"), "fwhm": t("fwhm"),
        "filters": t("filters"), "noon": words::flag(args, "noon"),
    }))
}

fn exec_astrobin(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let t = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let files = frame_files(e, p);
    if files.is_empty() {
        return Err(Error::param("astrobin_export", "No light frames: choose a folder or add files."));
    }
    let mut frames = Vec::new();
    let mut messages = Vec::new();
    let mut failed = 0;
    for f in &files {
        match read_frame(f) {
            Ok(frame) => frames.push(frame),
            Err(err) => {
                failed += 1;
                messages.push(format!("Failed to read {}: {err}", f.display()));
            }
        }
    }
    let globals = Globals {
        fnumber: t("fnumber"),
        darks: t("darks"),
        flats: t("flats"),
        flat_darks: t("flatdarks"),
        bias: t("bias"),
        bortle: t("bortle"),
        sqm: t("sqm"),
        fwhm: t("fwhm"),
    };
    let offset = *chrono::Local::now().offset();
    let noon = p.get("noon").and_then(Value::as_bool).unwrap_or(false);
    let (csv, rows) = build_csv(&frames, &globals, &filter_map_of(&t("filters")), noon, offset);
    messages.insert(
        0,
        format!(
            "Loaded {} file(s){}, {rows} acquisition row(s).",
            frames.len(),
            if failed > 0 { format!(" ({failed} failed)") } else { String::new() }
        ),
    );
    let out = t("out");
    if !out.trim().is_empty() {
        // A bare file name lands beside the frames.
        let frames_dir = t("frames_dir");
        let path = if Path::new(out.trim()).is_relative() && !frames_dir.trim().is_empty() {
            e.resolve(frames_dir.trim()).join(out.trim())
        } else {
            e.resolve(out.trim())
        };
        std::fs::write(&path, &csv).map_err(|err| Error::io(&path, err))?;
        messages.push(format!("AstroBin CSV written to {}", path.display()));
    }
    Ok(Outcome { messages, data: Some(json!({ "csv": csv, "rows": rows, "files": frames.len() })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "astrobin_export",
        aliases: &["astrobin_exporter"],
        usage: "astrobin_export -dir=folder [-files=a.fit,b.fit] [-out=acquisitions.csv] [-fnumber=] [-darks=] [-flats=] [-flatdarks=] [-bias=] [-bortle=] [-sqm=] [-fwhm=] [-filters=Name=ID,...] [-noon]",
        summary: "AstroBin Exporter: the light frames grouped by night, filter and exposure into the acquisition CSV of AstroBin",
        origins: &[Origin::Toolkit],
        needs_image: false,
        records_history: false,
        parse: parse_astrobin,
        exec: exec_astrobin,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn frame(filter: &str, exp: f64, date: &str) -> Frame {
        Frame {
            filter: filter.into(),
            exposure: exp,
            gain: "100".into(),
            iso: "0".into(),
            binning: "1".into(),
            ccd_temp: -10.2,
            date_obs: date.into(),
            dark: "0".into(),
            flat: "0".into(),
            flat_dark: "0".into(),
            bias: "0".into(),
            bortle: "0".into(),
            sqm: "0".into(),
            fwhm: "0".into(),
            foc_temp: 0.0,
        }
    }

    /// Frames of one night, filter and exposure make one row; the window values fill what the
    /// headers miss; the filter names become AstroBin IDs; the ISO column goes with a gain.
    #[test]
    fn the_frames_group_into_acquisition_rows() {
        let utc = chrono::FixedOffset::east_opt(0).unwrap();
        let frames = [
            frame("Ha", 300.0, "2026-03-01T22:00:00"),
            frame("Ha", 300.0, "2026-03-01T23:00:00"),
            frame("OIII", 300.0, "2026-03-01T23:30:00"),
        ];
        let globals = Globals { fnumber: "4.0".into(), darks: "30".into(), ..Globals::default() };
        let map = filter_map_of("Ha=4655");
        let (csv, rows) = build_csv(&frames, &globals, &map, false, utc);
        assert_eq!(rows, 2);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "date,filter,number,duration,gain,binning,sensorCooling,fNumber,darks,flats,flatDarks,bias,bortle,meanSqm,meanFwhm,temperature"
        );
        assert_eq!(lines[1], "2026-03-01,4655,2,300.0,100,1,-10,4.0,30,0,0,0,0,0,0,0");
        assert!(lines[2].starts_with("2026-03-01,OIII,1,"), "{csv}");
    }

    /// Noon to noon: a frame taken after midnight belongs to the night that began the evening before.
    #[test]
    fn noon_to_noon_keeps_a_night_on_its_evening_date() {
        let utc = chrono::FixedOffset::east_opt(0).unwrap();
        assert_eq!(night_date("2026-03-02T01:30:00", true, utc), "2026-03-01");
        assert_eq!(night_date("2026-03-02T01:30:00", false, utc), "2026-03-02");
        assert_eq!(night_date("", true, utc), "0");
    }
}
