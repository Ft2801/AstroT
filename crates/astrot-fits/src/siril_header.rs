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
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// -----------------------------------------------------------------------------

//! The primary header the engine writes (`save_fits_header` of `io/image_format_fits.c` with
//! the keyword table of `io/fits_keywords.c`): the cards are first read into the known keyword
//! slots (aliases included, later cards overriding earlier ones), then written back as
//!
//! 1. the known keywords in table order, with the table comment and the table type, a keyword
//!    left at its default (or unparsable) being dropped;
//! 2. the WCS block (`save_wcs_keywords`);
//! 3. the HISTORY cards;
//! 4. the unknown cards in file order (COMMENT included).
//!
//! The cards the engine never keeps (CHECKSUM, DATASUM, `TRn_m`, `CROTAn`, the cfitsio
//! structural, scaling and WCS-class keywords, DATE) are dropped.

use astrot_core::{Card, CardValue, Metadata, SampleFormat};

/// Type of a known keyword slot (`KTYPE_*`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ty {
    Int,
    Uint,
    Ushort,
    Double,
    Float,
    Str,
    Date,
}

/// How an alias feeds its slot.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Feed {
    /// Same value, same type.
    Same,
    /// `flength_handler_read`: metres, stored as millimetres.
    Metres,
    /// `sitelat_handler_read` / `sitelong_handler_read`: sexagesimal string or number.
    Sexagesimal,
}

struct Slot {
    key: &'static str,
    ty: Ty,
    comment: &'static str,
    aliases: &'static [(&'static str, Feed)],
}

const fn slot(key: &'static str, ty: Ty, comment: &'static str, aliases: &'static [(&'static str, Feed)]) -> Slot {
    Slot { key, ty, comment, aliases }
}

use Feed::{Metres, Same, Sexagesimal};

// The comments of EXPTIME and FOCALLEN hold a no-break space (two UTF-8 bytes) after the unit,
// which cfitsio `ffprec` writes as two blanks.
const SLOTS: &[Slot] = &[
    slot("MIPS-HI", Ty::Ushort, "Lower visualization cutoff", &[("CWHITE", Same)]),
    slot("MIPS-LO", Ty::Ushort, "Upper visualization cutoff", &[("CBLACK", Same)]),
    slot("MIPS-FLO", Ty::Float, "Lower visualization cutoff", &[]),
    slot("MIPS-FHI", Ty::Float, "Upper visualization cutoff", &[]),
    slot("PROGRAM", Ty::Str, "Software that created this HDU", &[("SWCREATE", Same)]),
    slot("FILENAME", Ty::Str, "", &[]),
    slot("DATE", Ty::Date, "UTC date that FITS file was created", &[]),
    slot("DATE-OBS", Ty::Date, "YYYY-MM-DDThh:mm:ss observation start, UT", &[]),
    slot("IMAGETYP", Ty::Str, "Type of image", &[("FRAMETYP", Same)]),
    slot("ROWORDER", Ty::Str, "Order of the rows in image array", &[]),
    slot("EXPTIME", Ty::Double, "[s]  Exposure time duration", &[("EXPOSURE", Same)]),
    slot("TELESCOP", Ty::Str, "Telescope used to acquire this image", &[]),
    slot("OBSERVER", Ty::Str, "Observer name", &[]),
    slot("FILTER", Ty::Str, "Active filter name", &[("FILT-1", Same)]),
    slot("APERTURE", Ty::Double, "Aperture of the instrument", &[]),
    slot("ISOSPEED", Ty::Double, "ISO camera setting", &[]),
    slot("FOCALLEN", Ty::Double, "[mm]  Focal length", &[("FOCAL", Same), ("FLENGTH", Metres)]),
    slot("CENTALT", Ty::Double, "[deg] Altitude of telescope", &[("OBJCTALT", Same)]),
    slot("CENTAZ", Ty::Double, "[deg] Azimuth of telescope", &[("OBJCTAZ", Same)]),
    slot("XBINNING", Ty::Uint, "Camera binning mode", &[("BINX", Same)]),
    slot("YBINNING", Ty::Uint, "Camera binning mode", &[("BINY", Same)]),
    slot("XPIXSZ", Ty::Double, "[um] Pixel X axis size", &[("XPIXELSZ", Same), ("PIXSIZE1", Same), ("PIXSIZEX", Same), ("XPIXSIZE", Same)]),
    slot("YPIXSZ", Ty::Double, "[um] Pixel Y axis size", &[("YPIXELSZ", Same), ("PIXSIZE2", Same), ("PIXSIZEY", Same), ("YPIXSIZE", Same)]),
    slot("INSTRUME", Ty::Str, "Instrument name", &[]),
    slot("CCD-TEMP", Ty::Double, "[degC] CCD temperature", &[("CCD_TEMP", Same), ("CCDTEMP", Same), ("TEMPERAT", Same), ("CAMTCCD", Same)]),
    slot("SET-TEMP", Ty::Double, "[degC] CCD temperature setpoint", &[]),
    slot("GAIN", Ty::Uint, "Sensor gain", &[]),
    slot("OFFSET", Ty::Uint, "Sensor gain offset", &[("BLKLEVEL", Same)]),
    slot("CVF", Ty::Double, "[e-/ADU] Electrons per A/D unit", &[("EGAIN", Same)]),
    slot("BAYERPAT", Ty::Str, "Bayer color pattern", &[]),
    slot("XBAYROFF", Ty::Int, "X offset of Bayer array", &[]),
    slot("YBAYROFF", Ty::Int, "Y offset of Bayer array", &[]),
    slot("FOCNAME", Ty::Str, "Focusing equipment name", &[]),
    slot("FOCPOS", Ty::Int, "[step] Focuser position", &[("FOCUSPOS", Same)]),
    slot("FOCUSSZ", Ty::Int, "[um] Focuser step size", &[]),
    slot("FOCTEMP", Ty::Double, "[degC] Focuser temperature", &[("FOCUSTEM", Same)]),
    slot("STACKCNT", Ty::Uint, "Stack frames", &[("NCOMBINE", Same)]),
    slot("LIVETIME", Ty::Double, "[s] Exposure time after deadtime correction", &[]),
    slot("EXPSTART", Ty::Double, "[JD] Exposure start time (standard Julian date)", &[]),
    slot("EXPEND", Ty::Double, "[JD] Exposure end time (standard Julian date)", &[]),
    slot("OBJECT", Ty::Str, "Name of the object of interest", &[]),
    slot("AIRMASS", Ty::Double, "Airmass at frame center (Gueymard 1993)", &[]),
    // SITELAT/SITELONG as strings are shadowed by the double entries of the same name.
    slot("SITELAT", Ty::Double, "[deg] Observation site latitude", &[("SITE-LAT", Sexagesimal), ("OBSLAT", Sexagesimal)]),
    slot("SITELONG", Ty::Double, "[deg] Observation site longitude", &[("SITE-LON", Sexagesimal), ("OBSLONG", Sexagesimal)]),
    slot("SITEELEV", Ty::Double, "[m] Observation site elevation", &[]),
    slot("DFTTYPE", Ty::Str, "Module/Phase of a Discrete Fourier Transform", &[]),
    slot("DFTORD", Ty::Str, "Low/High spatial freq. are located at image center", &[]),
    slot("DFTNORM1", Ty::Double, "Normalisation value for channel #1", &[]),
    slot("DFTNORM2", Ty::Double, "Normalisation value for channel #2", &[]),
    slot("DFTNORM3", Ty::Double, "Normalisation value for channel #3", &[]),
    slot("OBJCTRA", Ty::Str, "Image center Right Ascension (hms)", &[]),
    slot("OBJCTDEC", Ty::Str, "Image center Declination (dms)", &[]),
    // RA/DEC as strings are shadowed by the double entries of the same name.
    slot("RA", Ty::Double, "Image center Right Ascension (deg)", &[("RA_D", Same)]),
    slot("DEC", Ty::Double, "Image center Declination (deg)", &[("DEC_D", Same)]),
];

/// Known keys read and never written: `DATAMAX` (secondary of its own slot), `CTYPE3` (fixed),
/// `PLTSOLVD` (written by the WCS block) and the table's WCS group.
fn known_unsaved(key: &str) -> bool {
    matches!(key, "DATAMAX" | "CTYPE3" | "PLTSOLVD" | "EQUINOX") || is_wcs_table(key)
}

/// `KEYWORD_WCS` names: the WCS group of the table, known and read by the WCS routine.
fn is_wcs_table(key: &str) -> bool {
    matches!(
        key,
        "CTYPE1"
            | "CTYPE2"
            | "CUNIT1"
            | "CUNIT2"
            | "EQUINOX"
            | "CRPIX1"
            | "CRPIX2"
            | "CRVAL1"
            | "CRVAL2"
            | "LONPOLE"
            | "CDELT1"
            | "CDELT2"
            | "PC1_1"
            | "PC1_2"
            | "PC2_1"
            | "PC2_2"
            | "CD1_1"
            | "CD1_2"
            | "CD2_1"
            | "CD2_2"
            | "A_ORDER"
            | "B_ORDER"
            | "AP_ORDER"
            | "BP_ORDER"
    ) || sip_term(key)
}

fn sip_term(key: &str) -> bool {
    let rest = ["AP_", "BP_", "A_", "B_"].iter().find_map(|p| key.strip_prefix(p));
    rest.is_some_and(|r| {
        let mut it = r.split('_');
        matches!((it.next(), it.next(), it.next()), (Some(a), Some(b), None) if a.len() == 1 && b.len() == 1 && a.chars().all(|c| c.is_ascii_digit()) && b.chars().all(|c| c.is_ascii_digit()))
    })
}

/// `keyword_is_protected`: DATE and the cfitsio structural, compression, scaling and WCS
/// classes (`ffgkcl`).
/// cfitsio `ffgkcl`: the COMMENT lines a new primary array carries (the 2001 wording and the
/// 1993 to 2001 ones) are structural, so the engine never reads them back as user comments and
/// the writer's own copy is the only one in the file. The text starts after `COMMENT ` (column 9).
fn structural_comment(text: &str) -> bool {
    const LEADS: [&str; 5] = [
        "  and Astrophysics', volume 376, page 3",
        "  FITS (Flexible Image Transport System",
        "  Astrophysics Supplement Series v44/p3",
        "  Contact the NASA Science Office of St",
        "  FITS Definition document #100 and oth",
    ];
    LEADS.iter().any(|l| text.trim_start().starts_with(l.trim_start()))
}

fn protected(key: &str) -> bool {
    if key == "DATE" {
        return true;
    }
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let numbered = |p: &str| key.strip_prefix(p).is_some_and(digits);
    matches!(
        key,
        "SIMPLE"
            | "BITPIX"
            | "NAXIS"
            | "EXTEND"
            | "BLOCKED"
            | "GROUPS"
            | "PCOUNT"
            | "GCOUNT"
            | "END"
            | "XTENSION"
            | "BSCALE"
            | "BZERO"
            | "WCSAXES"
    ) || numbered("NAXIS")
        || key.starts_with('Z')
        || ["CTYPE", "CUNIT", "CRVAL", "CRPIX", "CROTA", "CDELT"].iter().any(|p| numbered(p))
        || key.starts_with("LONPOLE")
        || key.starts_with("LATPOLE")
        || cd_pv(key)
}

/// `CDj_i`, `PVj_m` (with an optional alternate letter).
fn cd_pv(key: &str) -> bool {
    let Some(rest) = key.strip_prefix("CD").or_else(|| key.strip_prefix("PV")) else {
        return false;
    };
    let rest = rest.strip_suffix(|c: char| c.is_ascii_uppercase()).unwrap_or(rest);
    let mut it = rest.split('_');
    matches!((it.next(), it.next(), it.next()), (Some(a), Some(b), None) if !a.is_empty() && !b.is_empty() && a.chars().all(|c| c.is_ascii_digit()) && b.chars().all(|c| c.is_ascii_digit()))
}

/// The value text cfitsio `fits_parse_value` hands to `g_ascii_strtod`, from the card value.
fn value_text(v: &CardValue) -> Option<String> {
    match v {
        CardValue::Int(i) => Some(i.to_string()),
        CardValue::Real(f) => Some(f.to_string()),
        CardValue::Logical(b) => Some(if *b { "T" } else { "F" }.into()),
        CardValue::Str(_) | CardValue::None => None,
    }
}

/// `g_ascii_strtod` on the value: a number, or nothing when the value does not start with one
/// (a quoted string never does).
fn number(v: &CardValue) -> Option<f64> {
    match v {
        CardValue::Int(i) => Some(*i as f64),
        CardValue::Real(f) => Some(*f),
        _ => None,
    }
}

/// `parse_dms`: `d m s` or `d:m:s`.
fn parse_dms(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let south = s.starts_with('-');
    let parts: Vec<&str> = if s.contains(':') { s.split(':').collect() } else { s.split_whitespace().collect() };
    if parts.len() < 3 {
        return None;
    }
    let d: i64 = leading_int(parts[0])?;
    let m: i64 = leading_int(parts[1])?;
    let sec: f64 = leading_f64(parts[2])?;
    Some(if (d == 0 && !south) || d > 0 { sec / 3600.0 + m as f64 / 60.0 + d as f64 } else { -(sec / 3600.0) - m as f64 / 60.0 + d as f64 })
}

fn leading_int(s: &str) -> Option<i64> {
    let s = s.trim_start();
    let end = s.char_indices().take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))).count();
    s[..end].parse().ok()
}

fn leading_f64(s: &str) -> Option<f64> {
    let s = s.trim_start();
    (1..=s.len()).rev().filter(|&n| s.is_char_boundary(n)).find_map(|n| s[..n].parse::<f64>().ok().filter(|v| v.is_finite()))
}

/// `sitelat_handler_read`: the colon form is rebuilt as `d:m:s.` before `parse_dms`; a value
/// that is not sexagesimal is read as a number.
fn sexagesimal(s: &str) -> Option<f64> {
    let tokens: Vec<&str> = s.split(':').collect();
    let dms = if tokens.len() > 1 {
        let mut buf = String::new();
        for (i, t) in tokens.iter().enumerate() {
            buf.push_str(t);
            if i < 3 {
                buf.push_str(if i < 2 { ":" } else { "." });
            }
        }
        parse_dms(&buf)
    } else {
        parse_dms(s)
    };
    dms.or_else(|| leading_f64(s))
}

/// The value of a slot after reading.
#[derive(Clone)]
enum Val {
    Num(f64),
    Text(String),
}

/// `FITS_date_to_date_time` then `date_time_to_FITS_date`: `%Y-%m-%dT%H:%M:%S`, with `.%f`
/// (microseconds) when they are not zero; NULL (dropped) when the text does not parse.
fn fits_date(s: &str) -> Option<String> {
    let s = s.trim();
    let (date, time) = s.split_once('T')?;
    let mut d = date.splitn(3, '-');
    let (y, mo, da): (i32, u32, u32) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, leading_int(d.next()?)?.try_into().ok()?);
    let sep = if time.matches(':').count() >= 2 { ':' } else { '-' };
    let mut t = time.splitn(3, sep);
    let (h, mi) = (leading_int(t.next()?)?, leading_int(t.next()?)?);
    let sec = leading_f64(t.next()?)?;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&da) || !(0..24).contains(&h) || !(0..60).contains(&mi) || !(0.0..60.0).contains(&sec)
    {
        return None;
    }
    // `g_date_time_new`: microseconds truncated, corrected when the value one second up rounds
    // one microsecond higher.
    let mut usec = (sec * 1e6) as i64;
    let usecd = ((sec + 1.0) * 1e6) as i64 - 1_000_000;
    if usecd - usec == 1 {
        usec = usecd;
    }
    let (whole, frac) = (usec / 1_000_000, usec % 1_000_000);
    let base = format!("{y:04}-{mo:02}-{da:02}T{h:02}:{mi:02}:{whole:02}");
    Some(if frac != 0 { format!("{base}.{frac:06}") } else { base })
}

/// cfitsio `ffgkcl` / the regex of `read_fits_keywords`: cards dropped on read.
fn dropped_unknown(card: &Card) -> bool {
    let k = card.key.as_str();
    if matches!(k, "HISTORY" | "CHECKSUM" | "DATASUM") {
        return true;
    }
    // `TR[0-9]+_[0-9]+|CROTA[0-9]` anywhere in the card text.
    let text: String = crate::card::format_card(card).concat();
    let b = text.as_bytes();
    for i in 0..b.len() {
        if b[i..].starts_with(b"CROTA") && b.get(i + 5).is_some_and(u8::is_ascii_digit) {
            return true;
        }
        if b[i..].starts_with(b"TR") {
            let mut j = i + 2;
            let d1 = j;
            while b.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            if j > d1 && b.get(j) == Some(&b'_') && b.get(j + 1).is_some_and(u8::is_ascii_digit) {
                return true;
            }
        }
    }
    false
}

/// The cards between `BSCALE` and `END` of a primary HDU.
pub(crate) fn primary_cards(meta: &Metadata, format: SampleFormat, program: &str, date: &str) -> Vec<Card> {
    let mut vals: Vec<Option<Val>> = vec![None; SLOTS.len()];
    let mut date_obs: Option<String> = None;
    let mut time_obs: Option<String> = None;
    let mut unknown: Vec<&Card> = Vec::new();
    let mut history: Vec<&Card> = Vec::new();
    let mut wcs: Vec<&Card> = Vec::new();
    let mut pltsolvd: Option<&Card> = None;
    let mut pixelkey = false;
    let mut focalkey = false;
    for c in &meta.cards {
        let k = c.key.trim().to_ascii_uppercase();
        if k == "HISTORY" {
            history.push(c);
            continue;
        }
        if k == "COMMENT" && structural_comment(&c.comment) {
            continue;
        }
        if k == "DATE-OBS" {
            date_obs = c.value.as_str().map(str::to_string);
            continue;
        }
        if k == "TIME-OBS" {
            time_obs = c.value.as_str().map(str::to_string);
        }
        if protected(&k) {
            if is_wcs_table(&k) || k.starts_with("CROTA") || cd_pv(&k) {
                wcs.push(c);
            }
            continue;
        }
        let hit = SLOTS
            .iter()
            .enumerate()
            .find_map(|(i, s)| if s.key == k { Some((i, Same)) } else { s.aliases.iter().find(|(a, _)| *a == k).map(|(_, f)| (i, *f)) });
        let Some((i, feed)) = hit else {
            if k == "PLTSOLVD" {
                pltsolvd = Some(c);
            } else if is_wcs_table(&k) {
                wcs.push(c);
            } else if !known_unsaved(&k) && !dropped_unknown(c) {
                unknown.push(c);
            }
            continue;
        };
        let s = &SLOTS[i];
        let v = match (s.ty, feed) {
            (Ty::Str, _) => {
                Some(Val::Text(c.value.as_str().map_or_else(|| value_text(&c.value).unwrap_or_default(), |t| t.trim().to_string())))
            }
            (Ty::Date, _) => None,
            (_, Metres) => number(&c.value).map(|m| Val::Num(m * 1000.0)),
            (_, Sexagesimal) => c.value.as_str().and_then(sexagesimal).or_else(|| number(&c.value)).map(Val::Num),
            (Ty::Int, _) => number(&c.value).map(|d| Val::Num(f64::from(d as i32))),
            (Ty::Uint, _) => number(&c.value).map(|d| Val::Num(f64::from(d as u32))),
            (Ty::Ushort, _) => number(&c.value).map(|d| Val::Num(f64::from(d as u16))),
            (Ty::Float, _) => number(&c.value).map(|d| Val::Num(f64::from(d as f32))),
            (Ty::Double, _) => number(&c.value).map(Val::Num),
        };
        if let Some(v) = v {
            if let Val::Num(n) = v {
                match s.key {
                    "XPIXSZ" => pixelkey |= n > 0.0,
                    "FOCALLEN" => focalkey |= feed == Metres || n > 0.0,
                    _ => {}
                }
            }
            let v = match (s.key, v) {
                ("XBINNING" | "YBINNING", Val::Num(n)) if n <= 0.0 => Val::Num(1.0),
                ("BAYERPAT", Val::Text(t)) if t.contains("INVALID") || t.contains("NONE") => Val::Text(String::new()),
                (_, v) => v,
            };
            vals[i] = Some(v);
        }
    }
    // `new_fit_image` without `set_all_keywords_default`: the numeric keywords hold 0, which passes
    // the default tests of `save_fits_keywords` (0 > -999, 0 != INT_MAX), so they are written.
    if meta.zeroed_keywords {
        for (i, s) in SLOTS.iter().enumerate() {
            if vals[i].is_none() && matches!(s.ty, Ty::Int | Ty::Uint | Ty::Double) {
                vals[i] = Some(Val::Num(0.0));
            }
        }
    }
    let bayer = matches!(vals[slot_index("BAYERPAT")].as_ref(), Some(Val::Text(t)) if !t.is_empty());
    // `should_use_keyword` of 1.5: the cuts follow the BITPIX of the output, MIPS-FLO and MIPS-FHI
    // for 32-bit float, MIPS-HI and MIPS-LO for every other one
    let float = matches!(format, SampleFormat::F32);
    let ushort = !float;
    let mut out = Vec::new();
    for (i, s) in SLOTS.iter().enumerate() {
        let saved = match s.key {
            "MIPS-HI" | "MIPS-LO" => ushort,
            "MIPS-FLO" | "MIPS-FHI" => float,
            "ROWORDER" => matches!(vals[i].as_ref(), Some(Val::Text(t)) if t == "BOTTOM-UP" || t == "TOP-DOWN"),
            "XBAYROFF" | "YBAYROFF" => bayer,
            "XPIXSZ" | "YPIXSZ" => pixelkey,
            "FOCALLEN" => focalkey,
            _ => true,
        };
        if !saved {
            continue;
        }
        let value = match s.key {
            "PROGRAM" => Some(CardValue::Str(program.to_string())),
            "DATE" => Some(CardValue::Str(date.to_string())),
            "DATE-OBS" => {
                let mut t = date_obs.clone().unwrap_or_default();
                if !t.contains('T') {
                    if let Some(time) = &time_obs {
                        t = format!("{t}T{time}");
                    }
                }
                fits_date(&t).map(CardValue::Str)
            }
            "MIPS-FLO" | "MIPS-FHI" => float_cut(meta, s.key, vals[i].as_ref()),
            _ => match (s.ty, vals[i].as_ref()) {
                (Ty::Str, Some(Val::Text(t))) if !t.is_empty() => Some(CardValue::Str(t.clone())),
                (Ty::Int, Some(Val::Num(n))) if *n > -f64::from(i32::MAX) => Some(CardValue::Int(*n as i64)),
                (Ty::Uint, Some(Val::Num(n))) if *n != f64::from(i32::MAX) => Some(CardValue::Int(*n as i64)),
                (Ty::Ushort, Some(Val::Num(n))) if *n != 0.0 => Some(CardValue::Int(*n as i64)),
                (Ty::Double | Ty::Float, Some(Val::Num(n))) if *n > -999.0 => Some(CardValue::Real(*n)),
                _ => None,
            },
        };
        if let Some(v) = value {
            out.push(Card::new(s.key, v, s.comment));
        }
    }
    // `save_wcs_keywords`: OBJCTRA/OBJCTDEC and RA/DEC take the comments of the WCS block
    // (updated in place, appended when missing).
    let has = |out: &Vec<Card>, k: &str| out.iter().any(|c| c.key == k);
    if has(&out, "OBJCTRA") {
        set_or_append(&mut out, "OBJCTRA", CardValue::Str(String::new()), "[H M S] Image center Right Ascension");
        set_or_append(&mut out, "OBJCTDEC", CardValue::Str(String::new()), "[D M S] Image center Declination");
    }
    if out.iter().any(|c| c.key == "RA" && c.value.as_f64().is_some_and(|v| v > 0.0)) {
        set_or_append(&mut out, "RA", CardValue::Real(0.0), "[deg] Image center Right Ascension");
        set_or_append(&mut out, "DEC", CardValue::Real(0.0), "[deg] Image center Declination");
    }
    out.extend(wcs_block(&wcs));
    if let Some(p) = pltsolvd.filter(|p| matches!(p.value, CardValue::Logical(true))) {
        out.push(p.clone());
    }
    // `save_history_keywords`: the HISTORY of the file, then the lines of this session.
    let read: std::collections::HashSet<&str> = history.iter().map(|c| c.comment.as_str()).collect();
    let new: Vec<Card> =
        meta.history.iter().filter(|h| !read.contains(h.as_str())).map(|h| Card::new("HISTORY", CardValue::None, h.clone())).collect();
    out.extend(history.into_iter().cloned());
    out.extend(new);
    out.extend(unknown.into_iter().cloned());
    out
}

/// The comment the engine writes for a known keyword (`None` for an unknown one).
pub fn known_comment(key: &str) -> Option<&'static str> {
    SLOTS.iter().find(|s| s.key.eq_ignore_ascii_case(key.trim())).map(|s| s.comment)
}

fn slot_index(key: &str) -> usize {
    SLOTS.iter().position(|s| s.key == key).unwrap_or(0)
}

/// Updates the comment of an existing card or appends the card with `value`.
fn set_or_append(out: &mut Vec<Card>, key: &str, value: CardValue, comment: &str) {
    if let Some(c) = out.iter_mut().find(|c| c.key == key) {
        c.comment = comment.to_string();
    } else {
        out.push(Card::new(key, value, comment));
    }
}

/// `flo_handler_save` of 1.5 on a 32-bit float output: both cuts come from the display cutoffs
/// `hi` and `lo` (`ushort_to_float_range`), and none is written while `hi` is 0. The cutoffs are
/// `MIPS-HI` and `MIPS-LO`, or for a float file that has none the ones its `MIPS-FHI` and
/// `MIPS-FLO` give (`fhi_handler_read`, `float_to_ushort_range`).
fn float_cut(meta: &Metadata, key: &str, _read: Option<&Val>) -> Option<CardValue> {
    let word = |k: &str, fk: &str| -> f64 {
        let v = meta.card(k).and_then(|c| c.value.as_f64()).unwrap_or(0.0);
        if v != 0.0 {
            return v;
        }
        meta.card(fk).and_then(|c| c.value.as_f64()).map_or(0.0, |f| f64::from(((f as f32) * 65535.0).round().clamp(0.0, 65535.0)))
    };
    let hi = word("MIPS-HI", "MIPS-FHI");
    if hi == 0.0 {
        return None;
    }
    let v = if key == "MIPS-FHI" { hi } else { word("MIPS-LO", "MIPS-FLO") };
    Some(CardValue::Real(f64::from(v as f32 * (1.0f32 / 65535.0))))
}

/// The WCS cards in the order and with the comments of `save_wcs_keywords` (values as read).
fn wcs_block(cards: &[&Card]) -> Vec<Card> {
    let find = |k: &str| cards.iter().find(|c| c.key.trim().eq_ignore_ascii_case(k));
    if find("CTYPE1").is_none() {
        return Vec::new();
    }
    let sip = find("A_ORDER").is_some();
    let proj = if sip { "TAN (gnomic) projection + SIP distortions" } else { "TAN (gnomic) projection" };
    let fixed: &[(&str, &str)] = &[
        ("CTYPE1", proj),
        ("CTYPE2", proj),
        ("CUNIT1", "Unit of coordinates"),
        ("CUNIT2", "Unit of coordinates"),
        ("EQUINOX", "Equatorial equinox"),
        ("CRPIX1", "Axis1 reference pixel"),
        ("CRPIX2", "Axis2 reference pixel"),
        ("CRVAL1", "[deg]  Axis1 reference value"),
        ("CRVAL2", "[deg]  Axis2 reference value"),
        ("LONPOLE", "Native longitude of celestial pole"),
        ("CDELT1", "[deg]  X pixel size"),
        ("CDELT2", "[deg]  Y pixel size"),
        ("PC1_1", "Linear transformation matrix (1, 1)"),
        ("PC1_2", "Linear transformation matrix (1, 2)"),
        ("PC2_1", "Linear transformation matrix (2, 1)"),
        ("PC2_2", "Linear transformation matrix (2, 2)"),
        ("CD1_1", "Scale matrix (1, 1)"),
        ("CD1_2", "Scale matrix (1, 2)"),
        ("CD2_1", "Scale matrix (2, 1)"),
        ("CD2_2", "Scale matrix (2, 2)"),
    ];
    let mut out: Vec<Card> = fixed.iter().filter_map(|(k, cm)| find(k).map(|c| Card::new(*k, c.value.clone(), *cm))).collect();
    for (p, cm) in [
        ("A", "SIP polynomial degree, axis 1, pixel-to-sky"),
        ("B", "SIP polynomial degree, axis 2, pixel-to-sky"),
        ("AP", "SIP polynomial degree, axis 1, sky-to-pixel"),
        ("BP", "SIP polynomial degree, axis 2, sky-to-pixel"),
    ] {
        let Some(order) = find(&format!("{p}_ORDER")) else { continue };
        out.push(Card::new(format!("{p}_ORDER"), order.value.clone(), cm));
        let n = order.value.as_f64().unwrap_or(0.0) as i64;
        for i in 0..=n {
            for j in (0..=i).rev() {
                let key = format!("{p}_{j}_{}", i - j);
                let v = find(&key).map_or(CardValue::Real(0.0), |c| c.value.clone());
                out.push(Card::new(key, v, ""));
            }
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn meta(cards: Vec<Card>) -> Metadata {
        Metadata { cards, ..Metadata::default() }
    }

    #[test]
    fn known_keywords_take_the_table_order_name_and_comment() {
        let m = meta(vec![
            Card::new("CUSTOM", CardValue::Str("abc".into()), "mine"),
            Card::new("EGAIN", CardValue::Real(0.25), "e/adu"),
            Card::new("EXPTIME", CardValue::Real(30.0), "exposure"),
            Card::new("NCOMBINE", CardValue::Int(5), ""),
            Card::new("DATE-OBS", CardValue::Str("2024-01-02T03:04:05.123".into()), "start"),
            Card::new("HISTORY", CardValue::None, "h"),
            Card::new("CHECKSUM", CardValue::Str("x".into()), ""),
        ]);
        let c = primary_cards(&m, SampleFormat::F32, "P", "D");
        let keys: Vec<&str> = c.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["PROGRAM", "DATE", "DATE-OBS", "EXPTIME", "CVF", "STACKCNT", "HISTORY", "CUSTOM"]);
        assert_eq!(c[2].value.as_str(), Some("2024-01-02T03:04:05.123000"));
        assert_eq!(c[3].comment, "[s]  Exposure time duration");
        assert_eq!(c[7].comment, "mine");
    }

    #[test]
    fn float_cutoffs_are_written_only_when_the_high_cutoff_is_set() {
        let m = meta(vec![Card::new("MIPS-LO", CardValue::Int(1000), "")]);
        let c = primary_cards(&m, SampleFormat::F32, "P", "D");
        assert!(c.iter().all(|card| card.key != "MIPS-FLO" && card.key != "MIPS-FHI"));

        let m = meta(vec![Card::new("MIPS-LO", CardValue::Int(1000), ""), Card::new("MIPS-HI", CardValue::Int(40000), "")]);
        let c = primary_cards(&m, SampleFormat::F32, "P", "D");
        let keys: Vec<&str> = c.iter().map(|card| card.key.as_str()).collect();
        assert_eq!(keys, ["MIPS-FLO", "MIPS-FHI", "PROGRAM", "DATE"]);
        assert!((c[0].value.as_f64().unwrap() - 1000.0 / 65535.0).abs() < 1e-7);
        assert!((c[1].value.as_f64().unwrap() - 40000.0 / 65535.0).abs() < 1e-7);
    }

    #[test]
    fn defaults_and_conditional_keywords_are_dropped() {
        let m = meta(vec![
            Card::new("XBAYROFF", CardValue::Int(0), ""),
            Card::new("CCD-TEMP", CardValue::Str("cold".into()), ""),
            Card::new("FOCALLEN", CardValue::Real(0.0), ""),
            Card::new("ROWORDER", CardValue::Str("SIDEWAYS".into()), ""),
            Card::new("FLENGTH", CardValue::Real(0.5), ""),
        ]);
        let c = primary_cards(&m, SampleFormat::U16, "P", "D");
        let keys: Vec<&str> = c.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["PROGRAM", "DATE", "FOCALLEN"]);
        assert_eq!(c[2].value.as_f64(), Some(500.0));
    }

    #[test]
    fn dates_print_microseconds_only_when_present() {
        assert_eq!(fits_date("2024-01-02T03:04:05").as_deref(), Some("2024-01-02T03:04:05"));
        assert_eq!(fits_date("2024-01-02T03:04:05.5").as_deref(), Some("2024-01-02T03:04:05.500000"));
        assert_eq!(fits_date("garbage"), None);
    }

    #[test]
    fn site_coordinates_accept_the_sexagesimal_aliases() {
        assert!((sexagesimal("45:30:00").unwrap() - 45.5).abs() < 1e-12);
        assert!((sexagesimal("-10 30 0").unwrap() + 10.5).abs() < 1e-12);
        assert_eq!(sexagesimal("12.25"), Some(12.25));
    }
}
