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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The AAVSO submission of the Magnitude Tool: the last measurement becomes one row per band
//! (TB/TG/TR for a colour frame, the filter of the header for a mono one), the rows of a target
//! gather in a batch, the batch is written as an AAVSO Extended file.

use astrot_core::{Error, Metadata as Meta, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// One row of the report (`AavsoRow`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AavsoRow {
    pub name: String,
    pub date_jd: f64,
    pub mag: f64,
    pub filt: String,
    pub merr: Option<f64>,
    pub kname: String,
    pub kmag: Option<f64>,
    pub amass: Option<f64>,
    /// The target coordinates of the header of the file.
    pub ra: f64,
    pub dec: f64,
}

impl AavsoRow {
    /// `to_fields`: NAME,DATE,MAG,MERR,FILT,TRANS,MTYPE,CNAME,CMAG,KNAME,KMAG,AMASS,GROUP,CHART,NOTES.
    pub fn fields(&self) -> String {
        let num = |x: Option<f64>, d: usize| x.filter(|v| v.is_finite()).map_or("na".to_string(), |v| format!("{v:.d$}"));
        [
            self.name.clone(),
            num(Some(self.date_jd), 5),
            num(Some(self.mag), 3),
            num(self.merr, 3),
            self.filt.clone(),
            "NO".into(),
            "STD".into(),
            "ENSEMBLE".into(),
            "na".into(),
            self.kname.clone(),
            num(self.kmag, 3),
            num(self.amass, 3),
            "na".into(),
            "na".into(),
            "MAG via ensemble ZP: m = m_inst + ZP".into(),
        ]
        .join(",")
    }
}

/// `SkyCoord.to_string(sep=":", pad=True)`: hours with two decimals of a second, degrees with one
/// and a sign.
fn sexagesimal(v: f64, hours: bool) -> String {
    let neg = v < 0.0;
    let x = if hours { v.rem_euclid(360.0) / 15.0 } else { v.abs() };
    let decimals = if hours { 2 } else { 1 };
    let scale = 10f64.powi(decimals) as i64;
    let total = (x * 3600.0 * scale as f64).round() as i64;
    let (d, rest) = (total / (3600 * scale), total % (3600 * scale));
    let (m, s) = (rest / (60 * scale), rest % (60 * scale));
    let sec = format!("{:0w$.p$}", s as f64 / scale as f64, w = 3 + decimals as usize, p = decimals as usize);
    if hours { format!("{d:02}:{m:02}:{sec}") } else { format!("{}{d:02}:{m:02}:{sec}", if neg { "-" } else { "+" }) }
}

/// `format_aavso_extended`: the header block and the rows.
pub fn format_extended(rows: &[AavsoRow], obscode: &str) -> Result<String> {
    let first = rows.first().ok_or_else(|| Error::param("aavso_batch", "No rows to write."))?;
    let mut out = vec![
        "#TYPE=EXTENDED".to_string(),
        format!("#OBSCODE={obscode}"),
        format!("#SOFTWARE=AstroT {}", env!("CARGO_PKG_VERSION")),
        "#DELIM=,".into(),
        "#DATE=JD".into(),
        "#OBSTYPE=CCD".into(),
    ];
    // the header holds the place of the star only when it is known
    if first.ra.is_finite() && first.dec.is_finite() {
        out.push(format!("#RA={}", sexagesimal(first.ra, true)));
        out.push(format!("#DEC={}", sexagesimal(first.dec, false)));
    }
    out.push("#NAME,DATE,MAG,MERR,FILT,TRANS,MTYPE,CNAME,CMAG,KNAME,KMAG,AMASS,GROUP,CHART,NOTES".into());
    out.extend(rows.iter().map(AavsoRow::fields));
    Ok(out.join("\n") + "\n")
}

/// `filter_to_aavso`: the AAVSO code of a FITS FILTER value and how sure the guess is.
pub fn filter_to_aavso(raw: &str) -> (Option<&'static str>, &'static str) {
    const JUNK: [&str; 19] = [
        "astrodon",
        "baader",
        "chroma",
        "optolong",
        "antlia",
        "svbony",
        "zwo",
        "playerone",
        "player one",
        "bessell",
        "bessel",
        "johnson",
        "cousins",
        "sloan",
        "photometric",
        "filter",
        "generic",
        "nm",
        "",
    ];
    const HIGH: [(&str, &str); 30] = [
        ("u", "U"),
        ("b", "B"),
        ("v", "V"),
        ("rc", "R"),
        ("ic", "I"),
        ("u'", "SU"),
        ("g'", "SG"),
        ("r'", "SR"),
        ("i'", "SI"),
        ("z'", "SZ"),
        ("up", "SU"),
        ("gp", "SG"),
        ("rp", "SR"),
        ("ip", "SI"),
        ("zp", "SZ"),
        ("su", "SU"),
        ("sg", "SG"),
        ("sr", "SR"),
        ("si", "SI"),
        ("sz", "SZ"),
        ("cv", "CV"),
        ("cr", "CR"),
        ("tg", "TG"),
        ("tb", "TB"),
        ("tr", "TR"),
        ("j", "J"),
        ("k", "K"),
        ("", ""),
        ("", ""),
        ("", ""),
    ];
    const LOW: [(&str, &str); 18] = [
        ("r", "R"),
        ("i", "I"),
        ("g", "SG"),
        ("z", "SZ"),
        ("l", "CV"),
        ("lum", "CV"),
        ("luminance", "CV"),
        ("clear", "CV"),
        ("c", "CV"),
        ("cls", "CV"),
        ("uvir", "CV"),
        ("uvircut", "CV"),
        ("h", "H"),
        ("red", "TR"),
        ("green", "TG"),
        ("grn", "TG"),
        ("blue", "TB"),
        ("blu", "TB"),
    ];
    const CODES: [&str; 18] = ["U", "B", "V", "R", "I", "SU", "SG", "SR", "SI", "SZ", "CV", "CR", "TG", "TB", "TR", "J", "H", "K"];
    const CODES_HIGH: [&str; 8] = ["U", "B", "V", "CV", "CR", "TG", "TB", "TR"];
    let s = raw.trim();
    if s.is_empty() {
        return (None, "none");
    }
    let mut norm = s.to_lowercase();
    for j in JUNK.iter().filter(|j| !j.is_empty()) {
        norm = norm.replace(j, "");
    }
    norm.retain(|c| !c.is_whitespace() && c != '_' && c != '-' && c != '/');
    if norm.is_empty() {
        return (None, "none");
    }
    let narrow = ["o3", "oiii", "s2", "sii", "n2", "nii", "hb", "hbeta", "hei", "heii", "siii", "ha", "halpha"].contains(&norm.as_str())
        || ["halpha", "ha", "hbeta", "oiii", "sii", "nii"].iter().any(|p| norm.starts_with(p));
    if narrow {
        return (None, "none");
    }
    if let Some((_, c)) = HIGH.iter().find(|(k, _)| !k.is_empty() && *k == norm) {
        return (Some(c), "high");
    }
    if let Some((_, c)) = LOW.iter().find(|(k, _)| *k == norm) {
        return (Some(c), "low");
    }
    let up = s.to_uppercase();
    match CODES.iter().find(|c| **c == up) {
        Some(c) => (Some(c), if CODES_HIGH.contains(c) { "high" } else { "low" }),
        None => (None, "none"),
    }
}

/// Days of a civil date and time `YYYY-MM-DD[Thh:mm:ss[.s]][Z|+hh:mm|-hhmm]` as a Julian date (UTC).
pub(super) fn julian(text: &str) -> Option<f64> {
    let t = text.trim();
    let (body, offset) = match t.rfind(['+', '-']).filter(|i| *i > 10) {
        Some(i) => {
            let z = t[i + 1..].replace(':', "");
            let (hh, mm) = (z.get(0..2)?.parse::<f64>().ok()?, z.get(2..4).unwrap_or("0").parse::<f64>().ok()?);
            let sign = if &t[i..=i] == "-" { -1.0 } else { 1.0 };
            (&t[..i], sign * (hh + mm / 60.0))
        }
        None => (t.trim_end_matches('Z'), 0.0),
    };
    let (date, time) = body.split_once('T').or_else(|| body.split_once(' ')).unwrap_or((body, "00:00:00"));
    let mut d = date.split('-').map(|x| x.parse::<i64>());
    let (y, m, day) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let mut c = time.split(':').map(|x| x.parse::<f64>().unwrap_or(0.0));
    let secs = c.next().unwrap_or(0.0) * 3600.0 + c.next().unwrap_or(0.0) * 60.0 + c.next().unwrap_or(0.0);
    // Fliegel and Van Flandern: the Julian day number of the civil date at noon
    let a = (14 - m) / 12;
    let (yy, mm) = (y + 4800 - a, m + 12 * a - 3);
    let jdn = day + (153 * mm + 2) / 5 + 365 * yy + yy / 4 - yy / 100 + yy / 400 - 32045;
    Some(jdn as f64 - 0.5 + (secs - offset * 3600.0) / 86400.0)
}

/// `obs_jd_from_header`: the time of the header, moved to the middle of the exposure.
pub fn obs_jd(meta: &Meta) -> Option<f64> {
    let start = ["UT-OBS", "DATE-OBS", "DATE-END"]
        .iter()
        .find_map(|k| meta.get_str(k).and_then(julian))
        .or_else(|| meta.get_f64("MJD-OBS").map(|m| m + 2_400_000.5))
        .or_else(|| meta.get_f64("JD").or_else(|| meta.get_f64("JD-OBS")))?;
    let exp = ["EXPTIME", "EXPOSURE", "EXP_TIME", "EXPOSED"].iter().find_map(|k| meta.get_f64(k).filter(|v| *v > 0.0));
    Some(start + exp.map_or(0.0, |e| e / 2.0 / 86400.0))
}

/// `airmass_from_header`: a card of the airmass, of the altitude, or the site, the time and the
/// target; `None` without any of them.
pub fn airmass(meta: &Meta, ra: f64, dec: f64) -> Option<f64> {
    let sec = |alt: f64| 1.0 / alt.clamp(0.1, 90.0).to_radians().sin();
    if let Some(a) = ["AIRMASS", "SECZ"].iter().find_map(|k| meta.get_f64(k).filter(|v| *v >= 1.0)) {
        return Some(a);
    }
    if let Some(alt) = ["ALT-OBS", "OBJCTALT", "CENTALT", "ALTITUDE", "EL"].iter().find_map(|k| meta.get_f64(k)) {
        return Some(sec(alt));
    }
    let deg = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            meta.get_f64(k).or_else(|| {
                let s = meta.get_str(k)?.replace(':', " ");
                let parts: Vec<f64> = s.split_whitespace().map(|p| p.parse::<f64>().ok()).collect::<Option<_>>()?;
                let sign = if parts.first().is_some_and(|p| *p < 0.0) { -1.0 } else { 1.0 };
                Some(sign * parts.iter().enumerate().map(|(i, v)| v.abs() / 60f64.powi(i as i32)).sum::<f64>())
            })
        })
    };
    let lat = deg(&["SITELAT", "LAT-OBS", "GEOLAT", "OBSGEO-B", "LATITUDE"])?;
    let lon = deg(&["SITELONG", "LONG-OBS", "GEOLONG", "OBSGEO-L", "LONGITUD"])?;
    let t = ["UT-OBS", "DATE-OBS", "DATE-END"].iter().find_map(|k| meta.get_str(k).and_then(julian))?;
    let seconds = (t - 2_440_587.5) * 86400.0;
    let (alt, _) = astrot_ops::sky::alt_az(ra, dec, lat, astrot_ops::sky::lst_deg(seconds, lon));
    (alt > 0.0).then(|| sec(alt))
}

/// The rows of the last measurement: TB, TG, TR for a colour frame (B, G, R order), one row in
/// the filter of the frame for a mono one.
pub fn rows_of(
    last: &Value,
    star: &str,
    filt: Option<&str>,
    kname: &str,
    kmag: Option<f64>,
    amass: Option<f64>,
    jd: f64,
) -> Result<Vec<AavsoRow>> {
    let (ra, dec) = (last["ra"].as_f64().unwrap_or(f64::NAN), last["dec"].as_f64().unwrap_or(f64::NAN));
    let row = |mag: f64, merr: Option<f64>, f: &str, kmag: Option<f64>| AavsoRow {
        name: star.to_string(),
        date_jd: jd,
        mag,
        filt: f.to_string(),
        merr,
        kname: kname.to_string(),
        kmag,
        amass,
        ra,
        dec,
    };
    let mags = &last["mags"];
    let errs = &last["merrs"];
    if last["mode"] == "rgb" {
        let kmags = &last["check"]["kmags"];
        let mut out = Vec::new();
        for (ch, f) in [("B", "TB"), ("G", "TG"), ("R", "TR")] {
            let Some(m) = mags[ch].as_f64().filter(|m| m.is_finite()) else { continue };
            // the catalogue magnitude of the check star in the band of the channel, else the one given
            let k = if kname == last["check"]["name"].as_str().unwrap_or("") { kmags[ch].as_f64().or(kmag) } else { kmag };
            out.push(row(m, errs[ch].as_f64(), f, k));
        }
        return Ok(out);
    }
    let f = filt
        .map(str::to_string)
        .or_else(|| (last["filter_conf"] == "high").then(|| last["filter_aavso"].as_str().map(str::to_string)).flatten())
        .ok_or_else(|| Error::param("filter", "the header gives no AAVSO filter: choose one with -filter="))?;
    let m = mags["L"].as_f64().filter(|m| m.is_finite()).ok_or_else(|| Error::param("aavso_batch", "the measurement has no magnitude"))?;
    Ok(vec![row(m, errs["L"].as_f64(), &f, kmag)])
}

fn parse(args: &[String]) -> Result<Value> {
    let action = args.first().map(|a| a.to_ascii_lowercase()).unwrap_or_else(|| "list".into());
    if !matches!(action.as_str(), "add" | "list" | "remove" | "clear" | "export") {
        return Err(words::usage_err("aavso_batch {add|list|remove|clear|export}"));
    }
    let rest = args.get(1..).unwrap_or_default();
    let o = |k: &str| words::opt(rest, k).map(str::to_string);
    let num = |k: &str| o(k).map(|v| words::num(&v, k)).transpose();
    Ok(json!({
        "action": action,
        "starid": o("starid"),
        "kname": o("kname"),
        "kmag": num("kmag")?,
        "filter": o("filter"),
        "airmass": num("airmass")?,
        "jd": num("jd")?,
        "index": o("index"),
        "obscode": o("obscode"),
        "out": o("out"),
    }))
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let s = |k: &str| p[k].as_str().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
    match p["action"].as_str().unwrap_or("list") {
        "add" => {
            let last = e.aavso_last.clone().ok_or_else(|| Error::param("aavso_batch", "Measure a region first."))?;
            if !last["ra"].as_f64().is_some_and(f64::is_finite) {
                return Err(Error::param("aavso_batch", "No target coordinates (need a WCS): plate-solve the image first."));
            }
            let jd = p["jd"]
                .as_f64()
                .or(last["jd"].as_f64())
                .ok_or_else(|| Error::param("jd", "No DATE-OBS in the header: give the Julian Date of mid-exposure with -jd="))?;
            let star = s("starid").ok_or_else(|| Error::param("starid", "give the AAVSO STARID of the target with -starid="))?;
            let check_name = last["check"]["name"].as_str().map(str::to_string);
            let kname = s("kname").or(check_name).unwrap_or_else(|| "na".into());
            let kmag = p["kmag"].as_f64().or_else(|| last["check"]["vmag"].as_f64().filter(|_| s("kname").is_none()));
            let amass = p["airmass"].as_f64().or(last["amass"].as_f64());
            let rows = rows_of(&last, &star, s("filter").as_deref(), &kname, kmag, amass, jd)?;
            let n = rows.len();
            e.aavso_rows.extend(rows);
            Ok(Outcome {
                messages: vec![format!("Added {n} row(s) for {star}. Batch now has {} row(s).", e.aavso_rows.len())],
                data: Some(json!({ "rows": e.aavso_rows })),
            })
        }
        "remove" => {
            let text = s("index").ok_or_else(|| Error::param("index", "give the rows to delete with -index=1,3"))?;
            let mut idx: Vec<usize> = text.split(',').filter_map(|v| v.trim().parse::<usize>().ok()).collect();
            idx.sort_unstable();
            idx.dedup();
            for i in idx.into_iter().rev() {
                if i < e.aavso_rows.len() {
                    e.aavso_rows.remove(i);
                }
            }
            Ok(Outcome {
                messages: vec![format!("Batch now has {} row(s).", e.aavso_rows.len())],
                data: Some(json!({ "rows": e.aavso_rows })),
            })
        }
        "clear" => {
            e.aavso_rows.clear();
            Ok(Outcome { messages: vec!["Batch cleared.".into()], data: Some(json!({ "rows": e.aavso_rows })) })
        }
        "export" => {
            if e.aavso_rows.is_empty() {
                return Err(Error::param("aavso_batch", "Batch is empty."));
            }
            let mut names: Vec<&str> = e.aavso_rows.iter().map(|r| r.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            if names.len() > 1 {
                return Err(Error::param(
                    "aavso_batch",
                    format!(
                        "This batch mixes STARIDs: {}. AAVSO Extended files are per-target. Export one target at a time (delete the others first).",
                        names.join(", ")
                    ),
                ));
            }
            let code = s("obscode").ok_or_else(|| Error::param("obscode", "give the AAVSO observer code with -obscode="))?.to_uppercase();
            let out = s("out").ok_or_else(|| Error::param("out", "give the file with -out="))?;
            let text = format_extended(&e.aavso_rows, &code)?;
            let path = e.resolve(&out);
            astrot_core::atomic::save(&path, text).map_err(|err| Error::param("out", format!("Failed to write file: {err}")))?;
            Ok(Outcome {
                messages: vec![format!("Wrote {} row(s) to {}", e.aavso_rows.len(), path.display())],
                data: Some(json!({ "file": path.display().to_string(), "rows": e.aavso_rows })),
            })
        }
        _ => {
            Ok(Outcome { messages: vec![format!("Batch has {} row(s).", e.aavso_rows.len())], data: Some(json!({ "rows": e.aavso_rows })) })
        }
    }
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "aavso_batch",
        aliases: &[],
        usage: "aavso_batch add -starid=NAME [-kname=] [-kmag=] [-filter=V] [-airmass=] [-jd=] | list | remove -index=i,j | clear | export -obscode=XXX -out=file.txt",
        summary: "AAVSO submission of the Magnitude Tool: the last measurement as AAVSO rows, a batch per target, an AAVSO Extended file",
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

    #[test]
    fn the_coordinates_and_the_rows_follow_the_extended_format() {
        assert_eq!(sexagesimal(83.8221, true), "05:35:17.30");
        assert_eq!(sexagesimal(-5.3911, false), "-05:23:28.0");
        let row = AavsoRow {
            name: "V1 Ori".into(),
            date_jd: 2_460_000.123_456,
            mag: 12.3456,
            filt: "TG".into(),
            merr: Some(0.0213),
            kname: "na".into(),
            kmag: None,
            amass: None,
            ra: 83.8221,
            dec: -5.3911,
        };
        assert_eq!(
            row.fields(),
            "V1 Ori,2460000.12346,12.346,0.021,TG,NO,STD,ENSEMBLE,na,na,na,na,na,na,MAG via ensemble ZP: m = m_inst + ZP"
        );
        let text = format_extended(&[row], "ABC").unwrap_or_default();
        assert!(text.starts_with("#TYPE=EXTENDED\n#OBSCODE=ABC\n"), "{text}");
        assert!(text.contains("#RA=05:35:17.30\n#DEC=-05:23:28.0\n"));
    }

    #[test]
    fn the_filter_card_and_the_date_become_aavso_codes_and_days() {
        assert_eq!(filter_to_aavso("Astrodon V"), (Some("V"), "high"));
        assert_eq!(filter_to_aavso("Lum"), (Some("CV"), "low"));
        assert_eq!(filter_to_aavso("Ha 7nm"), (None, "none"));
        assert_eq!(filter_to_aavso("g'"), (Some("SG"), "high"));
        assert_eq!(julian("2000-01-01T12:00:00"), Some(2_451_545.0));
        assert_eq!(julian("2000-01-01T13:00:00+01:00"), Some(2_451_545.0));
    }
}
