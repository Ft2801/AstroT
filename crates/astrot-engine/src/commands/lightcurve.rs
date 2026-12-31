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

use std::path::{Path, PathBuf};

use astrot_core::cfmt::fmt_g;
use astrot_core::{CardValue, Error, Image, Result, SampleFormat};
use astrot_stats::imstats::quickmedian_f64;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::sequence::load_sequence;
use super::stars::{PsfBox, PsfFraming, has_usable_registration, measure_image_fwhm, phot_prefs, run_seqpsf};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::words;
use crate::{Engine, Outcome, PhotometrySet};

#[derive(Debug, Serialize, Deserialize)]
struct LcParams {
    #[serde(deserialize_with = "crate::commands::de_words")]
    words: Vec<String>,
}

/// Whether the line measures the images of a folder instead of a sequence.
fn in_folder(args: &[String]) -> bool {
    args.iter().any(|a| a.starts_with("-folder="))
}

fn parse_light_curve(args: &[String]) -> Result<Value> {
    if in_folder(args) {
        super::timeseries::check(args)?;
        return ser(&LcParams { words: args.to_vec() });
    }
    if args.len() < 3 {
        return Err(words::usage_err(
            "light_curve sequencename channel [-autoring] {-at=x,y | -wcs=ra,dec} {-refat=x,y | -refwcs=ra,dec} ... | -ninastars=file [-maxrefs=19]",
        ));
    }
    ser(&LcParams { words: args.to_vec() })
}

// ---------------------------------------------------------------------------------------------
// dates

/// A `DATE-OBS` as `FITS_date_to_date_time` reads it (`%04d-%02d-%02dT%02d:%02d:%lf`, UTC, the
/// second separator also accepted as `-`), normalised the way a `GDateTime` would be.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FitsDate {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    min: i64,
    sec: i64,
    micro: i64,
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

fn parse_fits_date(text: &str) -> Option<FitsDate> {
    let b = text.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |at: usize, n: usize| -> Option<i64> {
        let mut v = 0i64;
        for &c in b.get(at..at + n)? {
            if !c.is_ascii_digit() {
                return None;
            }
            v = v * 10 + i64::from(c - b'0');
        }
        Some(v)
    };
    let colon = b[13] == b':' && b[16] == b':';
    let dash = b[13] == b'-' && b[16] == b'-';
    if b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b'-') || !(colon || dash) {
        return None;
    }
    let mut d = FitsDate { year: num(0, 4)?, month: num(5, 2)?, day: num(8, 2)?, hour: num(11, 2)?, min: num(14, 2)?, sec: 0, micro: 0 };
    // `%lf`: the seconds and their fractional part.
    let tail: String = text[17..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let sec: f64 = tail.parse().ok()?;
    d.sec = sec.trunc() as i64;
    d.micro = ((sec - sec.trunc()) * 1e6).round() as i64;
    Some(d)
}

impl FitsDate {
    /// `g_date_time_add_seconds(dt, seconds)` for a non negative delay, then carried over the
    /// calendar.
    fn add_seconds(&mut self, seconds: f64) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        let total = self.micro + (seconds * 1e6).round() as i64;
        self.micro = total % 1_000_000;
        let mut carry = total / 1_000_000;
        if carry == 0 {
            return;
        }
        self.sec += carry;
        carry = self.sec / 60;
        self.sec %= 60;
        if carry == 0 {
            return;
        }
        self.min += carry;
        carry = self.min / 60;
        self.min %= 60;
        if carry == 0 {
            return;
        }
        self.hour += carry;
        carry = self.hour / 24;
        self.hour %= 24;
        while carry > 0 {
            self.day += 1;
            if self.day > days_in_month(self.year, self.month) {
                self.day = 1;
                self.month += 1;
                if self.month > 12 {
                    self.month = 1;
                    self.year += 1;
                }
            }
            carry -= 1;
        }
    }

    /// `date_time_to_Julian` (`core/`date`.c`), with its integer divisions and its
    /// millisecond truncation.
    fn julian(&self) -> f64 {
        let (year, month, day) = (self.year, self.month, self.day);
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
            (((365.25 * (year - 1) as f64) as i64), ((30.6001 * (month + 13) as f64) as i64))
        } else {
            (((365.25 * year as f64) as i64), ((30.6001 * (month + 1) as f64) as i64))
        };
        let ms = self.micro / 1000;
        let mut jd = 1720994.5 + d1 as f64 + d2 as f64 + day as f64;
        jd += self.hour as f64 / 24.0;
        jd += self.min as f64 / 1440.0;
        jd += self.sec as f64 / 86400.0;
        jd += ms as f64 / 86_400_000.0;
        if before { jd } else { jd + 2.0 - (year / 100) as f64 + (year / 400) as f64 }
    }
}

/// `DATE-OBS` and the exposure of one frame, read from its header alone.
fn frame_date_and_exposure(seq: &astrot_seq::Sequence, i: usize) -> (Option<FitsDate>, f64) {
    let Ok(meta) = seq.frame_metadata(i) else { return (None, 0.0) };
    let cards = meta.cards;
    let card = |key: &str| cards.iter().find(|c| c.key == key).map(|c| &c.value);
    let date = card("DATE-OBS").and_then(CardValue::as_str).and_then(|s| parse_fits_date(s.trim()));
    let exposure = card("EXPTIME").and_then(CardValue::as_f64).or_else(|| card("EXPOSURE").and_then(CardValue::as_f64)).unwrap_or(0.0);
    (date, exposure)
}

// ---------------------------------------------------------------------------------------------
// the curve itself

/// The metadata of a NINA comparison star file (`# Pipeline: ...` in its header), kept in the
/// subtitle of the light curve as the reference does.
#[derive(Debug, Default, Clone)]
struct LcMetadata {
    nb_comp_stars: i64,
    delta_vmag: f64,
    delta_bv: f64,
    max_emag: f64,
    aavso_chartid: Option<String>,
}

impl LcMetadata {
    /// `generate_lc_subtitle(metadata, FALSE)`.
    fn subtitle(&self) -> String {
        let mut out = String::new();
        let mut first = true;
        if self.nb_comp_stars > 0 && self.delta_vmag != 0.0 && self.delta_bv != 0.0 && self.max_emag != 0.0 {
            out.push_str(&format!(
                "#{} stars within delta Vmag = {:.2}, delta BV = {:.2}, max e_mag = {:.2}",
                self.nb_comp_stars, self.delta_vmag, self.delta_bv, self.max_emag
            ));
            first = false;
        }
        if let Some(chart) = &self.aavso_chartid {
            out.push_str(&format!("{}AAVSO chart {chart}", if first { "#" } else { " - " }));
            first = false;
        }
        if !first {
            out.push('\n');
        }
        out
    }
}

/// One point of the curve: the Julian date, the calibrated magnitude and its error.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LcPoint {
    pub(super) date: f64,
    pub(super) mag: f64,
    pub(super) err: f64,
}

/// The output of `new_light_curve` before it is written: the points sorted by date, the integer
/// part of the first date and the subtitle of the file header.
#[derive(Debug, Clone, PartialEq)]
struct LightCurve {
    points: Vec<LcPoint>,
    julian0: i64,
    subtitle: String,
}

/// `new_light_curve` (`algos/photometry.c`): the calibrated magnitude of the target star on
/// every frame where its photometry and the ones of all the validated reference stars are
/// available. `dates` holds the Julian date of every frame (`None` when the header had no
/// `DATE-OBS`), `included` the selection of the sequence and `exposure` the exposure the
/// reference uses to put the date in the middle of the frame.
fn build_light_curve(
    target: &PhotometrySet,
    refs: &[PhotometrySet],
    included: &[bool],
    dates: &[Option<f64>],
    force_radius: bool,
    metadata: Option<&LcMetadata>,
    messages: &mut Vec<String>,
) -> Result<LightCurve> {
    let n = target.magnitudes.len();
    let valid_at = |set: &PhotometrySet, i: usize| -> Option<f64> {
        set.magnitudes.get(i).copied().flatten().filter(|_| set.errors.get(i).copied().flatten().is_some())
    };
    // Images with a valid measurement of the variable star.
    let mut nb_images = 0usize;
    let mut ref_counts = vec![0usize; refs.len()];
    for i in 0..n {
        if !included.get(i).copied().unwrap_or(false) || valid_at(target, i).is_none() {
            continue;
        }
        nb_images += 1;
        for (r, set) in refs.iter().enumerate() {
            if valid_at(set, i).is_some() {
                ref_counts[r] += 1;
            }
        }
    }
    if nb_images < 1 {
        return Err(Error::message("There are not enough valid stars to make a photometric analysis."));
    }
    let needed = astrot_stats::robust::round_to_int(nb_images as f64 * 4.0 / 5.0);
    let validated: Vec<bool> = crate::parx::map_collect(&ref_counts[..], |&c| c as i64 >= i64::from(needed));
    let nb_ref_stars = validated.iter().filter(|&&v| v).count();
    if nb_ref_stars == 0 {
        return Err(Error::message(
            "The reference stars are not good enough, probably out of the configured valid pixel range, cannot calibrate the light curve",
        ));
    }
    if nb_ref_stars == 1 {
        messages.push("Only one reference star was validated, this will not result in an accurate light curve. Try to add more reference stars or check the configured valid pixel range".into());
    } else {
        messages.push(format!("Using {nb_ref_stars} stars to calibrate the light curve"));
    }

    let mut points: Vec<LcPoint> = Vec::new();
    let mut min_date = f64::MAX;
    for i in 0..n {
        if !included.get(i).copied().unwrap_or(false) {
            continue;
        }
        let Some(target_mag) = valid_at(target, i) else { continue };
        let target_err = target.errors.get(i).copied().flatten().unwrap_or(9.999);
        let date = match dates.get(i).copied().flatten() {
            Some(jd) => {
                if jd < min_date {
                    min_date = jd;
                }
                jd
            }
            None => (i + 1) as f64,
        };
        // the fluxes of the references and their variances, as the reference does
        let mut cflux = 0.0f64;
        let mut cvar = 0.0f64;
        let mut nb_ref = 0usize;
        for (r, set) in refs.iter().enumerate() {
            if !validated[r] {
                continue;
            }
            if let Some(mag) = valid_at(set, i) {
                // Pogson's law inverted: the flux of the reference star.
                let flux = 10f64.powf(-0.4 * mag);
                let s_flux = flux * set.errors.get(i).copied().flatten().unwrap_or(9.999);
                cflux += flux;
                cvar += s_flux * s_flux;
                nb_ref += 1;
            }
        }
        // An image where not all the references are valid would change the mean of the fluxes.
        if nb_ref != nb_ref_stars {
            continue;
        }
        let cmag = -2.5 * (cflux / nb_ref as f64).log10();
        let cerr = cvar.sqrt() / cflux;
        points.push(LcPoint { date, mag: target_mag - cmag, err: (target_err * target_err + cerr * cerr).sqrt().min(9.999) });
    }
    let nb_valid = points.len();
    if nb_valid == 0 {
        return Err(Error::message("No image has a valid photometry for the variable and all the reference stars"));
    }

    if !force_radius && nb_valid > 0 {
        let mut errs: Vec<f64> = crate::parx::map_collect(&points[..], |p| p.err);
        let (mut smallest, mut largest) = (f64::MAX, f64::MIN);
        for &e in &errs {
            smallest = smallest.min(e);
            largest = largest.max(e);
        }
        let median_err = quickmedian_f64(&mut errs);
        let mut snrs: Vec<f64> = (0..n)
            .filter(|&i| included.get(i).copied().unwrap_or(false) && valid_at(target, i).is_some())
            .filter_map(|i| target.snrs.get(i).copied().flatten())
            .collect();
        if !snrs.is_empty() {
            let (mut smin, mut smax) = (f64::MAX, f64::MIN);
            for &v in &snrs {
                smin = smin.min(v);
                smax = smax.max(v);
            }
            let median_snr = quickmedian_f64(&mut snrs);
            messages.push(format!(
                "Error bars-- ({nb_valid} images) median: {:.2}mmag, max: {:.2}mmag, min: {:.2}mmag",
                1000.0 * median_err,
                1000.0 * largest,
                1000.0 * smallest
            ));
            messages.push(format!(
                "Variable star SNR-- ({nb_valid} images) median: {:.2}dB, max: {:.2}dB, min: {:.2}dB",
                median_snr, smax, smin
            ));
        }
    }
    let julian0 = if min_date != f64::MAX { min_date as i64 } else { 0 };
    let selected = included.iter().filter(|&&v| v).count();
    messages.push(format!(
        "Calibrated data for {} points of the light curve, {} excluded because of invalid photometry",
        nb_valid,
        selected.saturating_sub(nb_valid)
    ));
    let subtitle = metadata.map(LcMetadata::subtitle).unwrap_or_default();
    // Ascending dates, as `plot_sort_x` leaves them.
    crate::parx::sort_stable(&mut points[..], |a, b| a.date.total_cmp(&b.date));
    Ok(LightCurve { points, julian0, subtitle })
}

/// ``plot_save_`ETD_light_curve`: the title lines, `# JD_UT V-C err`, then one row per
/// point, the date with six decimals and the other two columns with `%g`.
fn light_curve_dat(curve: &LightCurve) -> String {
    let mut text = format!("{}#JD_UT (+ {})\n# JD_UT V-C err", curve.subtitle, curve.julian0);
    for p in &curve.points {
        text.push_str(&format!("\n{:.6} {} {}", p.date, fmt_g(p.mag), fmt_g(p.err)));
    }
    text
}

/// The letters of the plot, five dots by seven, one row in each number.
const GLYPHS: [(char, [u8; 7]); 24] = [
    ('0', [14, 17, 19, 21, 25, 17, 14]),
    ('1', [4, 12, 4, 4, 4, 4, 14]),
    ('2', [14, 17, 1, 2, 4, 8, 31]),
    ('3', [31, 2, 4, 2, 1, 17, 14]),
    ('4', [2, 6, 10, 18, 31, 2, 2]),
    ('5', [31, 16, 30, 1, 1, 17, 14]),
    ('6', [6, 8, 16, 30, 17, 17, 14]),
    ('7', [31, 1, 2, 4, 8, 8, 8]),
    ('8', [14, 17, 17, 14, 17, 17, 14]),
    ('9', [14, 17, 17, 15, 1, 2, 12]),
    ('.', [0, 0, 0, 0, 0, 12, 12]),
    ('-', [0, 0, 0, 31, 0, 0, 0]),
    ('+', [0, 4, 4, 31, 4, 4, 0]),
    ('J', [7, 2, 2, 2, 2, 18, 12]),
    ('D', [28, 18, 17, 17, 17, 18, 28]),
    ('m', [0, 0, 26, 21, 21, 21, 21]),
    ('a', [0, 0, 14, 1, 15, 17, 15]),
    ('g', [0, 15, 17, 17, 15, 1, 14]),
    ('(', [2, 4, 8, 8, 8, 4, 2]),
    (')', [8, 4, 2, 2, 2, 4, 8]),
    ('p', [0, 0, 30, 17, 30, 16, 16]),
    ('h', [16, 16, 22, 25, 17, 17, 17]),
    ('s', [0, 0, 14, 16, 14, 1, 30]),
    ('e', [0, 0, 14, 17, 31, 16, 14]),
];

/// The plot of the curve: the points with their errors and, in grey, the ones of the check star,
/// brighter up, the days counted from the first one; `folded` when the times are phases.
pub(super) fn light_curve_png(points: &[LcPoint], check: &[(f64, f64)], width: usize, height: usize, folded: bool) -> Result<Image> {
    let mut px = vec![255u8; width * height * 3];
    let put = |px: &mut Vec<u8>, x: isize, y: isize, c: [u8; 3]| {
        if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
            let i = ((y as usize) * width + x as usize) * 3;
            px[i..i + 3].copy_from_slice(&c);
        }
    };
    let zoom = if width >= 1000 { 2isize } else { 1 };
    let write = |px: &mut Vec<u8>, text: &str, x: isize, y: isize| {
        for (k, ch) in text.chars().enumerate() {
            let Some((_, rows)) = GLYPHS.iter().find(|g| g.0 == ch) else { continue };
            for (r, bits) in rows.iter().enumerate() {
                for c in 0..5isize {
                    if bits & (16 >> c) != 0 {
                        for d in 0..zoom * zoom {
                            let at = x + (k as isize * 6 + c) * zoom + d % zoom;
                            put(px, at, y + r as isize * zoom + d / zoom, [40, 40, 40]);
                        }
                    }
                }
            }
        }
    };
    let wide = |text: &str| text.chars().count() as isize * 6 * zoom;
    let (x0, y0, x1, y1) = (56 * zoom, 20 * zoom, width as isize - 20 * zoom, height as isize - 40 * zoom);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for (m, e) in points.iter().map(|p| (p.mag, p.err)).chain(check.iter().map(|c| (c.1, 0.0))) {
        lo = lo.min(m - e);
        hi = hi.max(m + e);
    }
    if points.is_empty() || !hi.is_finite() || hi <= lo {
        lo = 0.0;
        hi = 1.0;
    }
    let pad = (hi - lo) * 0.05;
    let (lo, hi) = (lo - pad, hi + pad);
    let (d0, d1) = (points.first().map(|p| p.date).unwrap_or(0.0), points.last().map(|p| p.date).unwrap_or(1.0));
    let span = if d1 > d0 { d1 - d0 } else { 1.0 };
    let x_of = |d: f64| x0 as f64 + (0.02 + 0.96 * (d - d0) / span) * (x1 - x0) as f64;
    // The magnitude axis grows downwards, as the plot of the reference (`revertY`).
    let y_of = |m: f64| y0 as f64 + (m - lo) / (hi - lo) * (y1 - y0) as f64;
    // the marks, with their numbers
    let (step, decimals) = super::timeseries::axis_step(hi - lo, 8.0);
    let mut m = (lo / step).ceil() * step;
    while m <= hi {
        let y = y_of(m).round() as isize;
        for x in x0..=x1 {
            put(&mut px, x, y, [228, 228, 228]);
        }
        let text = format!("{:.decimals$}", if m.abs() < step * 1e-6 { 0.0 } else { m });
        write(&mut px, &text, x0 - 6 - wide(&text), y - 3 * zoom);
        m += step;
    }
    let day = d0.floor();
    let (step, decimals) = super::timeseries::axis_step(span, 7.0);
    let mut d = ((d0 - day) / step).ceil() * step;
    while d <= d1.max(d0) - day {
        let x = x_of(day + d).round() as isize;
        for y in y0..=y1 {
            put(&mut px, x, y, [228, 228, 228]);
        }
        let text = format!("{d:.decimals$}");
        write(&mut px, &text, x - wide(&text) / 2, y1 + 6 * zoom);
        d += step;
    }
    let axis = if folded { "phase".to_string() } else { format!("JD - {day:.0}") };
    write(&mut px, &axis, (x0 + x1 - wide(&axis)) / 2, y1 + 22 * zoom);
    write(&mut px, "mag", x0, y0 - 12 * zoom);
    for x in x0..=x1 {
        put(&mut px, x, y1, [40, 40, 40]);
        put(&mut px, x, y0, [200, 200, 200]);
    }
    for y in y0..=y1 {
        put(&mut px, x0, y, [40, 40, 40]);
        put(&mut px, x1, y, [200, 200, 200]);
    }
    let r = 1 + zoom;
    let dot = |px: &mut Vec<u8>, x: isize, y: isize, c: [u8; 3]| {
        for dx in -r..=r {
            for dy in -r..=r {
                if dx * dx + dy * dy <= r * r + 1 {
                    put(px, x + dx, y + dy, c);
                }
            }
        }
    };
    for (d, m) in check {
        dot(&mut px, x_of(*d).round() as isize, y_of(*m).round() as isize, [170, 170, 170]);
    }
    for p in points {
        let x = x_of(p.date).round() as isize;
        let ya = y_of(p.mag - p.err).round() as isize;
        let yb = y_of(p.mag + p.err).round() as isize;
        for y in ya.min(yb)..=ya.max(yb) {
            put(&mut px, x, y, [150, 150, 200]);
        }
    }
    for p in points {
        dot(&mut px, x_of(p.date).round() as isize, y_of(p.mag).round() as isize, [20, 60, 160]);
    }
    let planes: Vec<f32> = (0..3).flat_map(|c| px.iter().skip(c).step_by(3).map(|&v| f32::from(v) / 255.0).collect::<Vec<_>>()).collect();
    Image::from_planar(width, height, 3, planes)
}

/// `replace_ext(filename, ".png")`.
fn png_name() -> &'static str {
    "light_curve.png"
}

// ---------------------------------------------------------------------------------------------
// star selection

/// `parse_star_position_arg`: the box around a star given in pixels (`-at=`, `-refat=`) or in
/// equatorial coordinates (`-wcs=`, `-refwcs=`), in the coordinates of the reference frame.
#[allow(clippy::too_many_arguments)]
pub(super) fn star_area(
    arg: &str,
    rx: i64,
    ry: i64,
    outer: f64,
    wcs: Option<&astrot_core::wcs::Wcs>,
    messages: &mut Vec<String>,
) -> Result<Option<(PsfBox, Option<String>)>> {
    let start = 1.5 * outer;
    let size = 3.0 * outer;
    let mut target_descr = None;
    let (cx, cy) = if let Some(v) = arg.strip_prefix("-at=").or_else(|| arg.strip_prefix("-refat=")) {
        let Some((sx, sy)) = v.split_once(',') else {
            return Err(Error::message(format!("Invalid argument {arg}, aborting.")));
        };
        let (Some(x), Some(y)) = (super::stars::strtoll_prefix(sx), super::stars::strtoll_prefix(sy)) else {
            return Err(Error::message(format!("Invalid argument {arg}, aborting.")));
        };
        if arg.starts_with("-at=") {
            target_descr = Some(format!("at {x}, {y}"));
        }
        (x as f64, y as f64)
    } else if let Some(v) = arg.strip_prefix("-wcs=").or_else(|| arg.strip_prefix("-refwcs=")) {
        let Some((sra, sdec)) = v.split_once(',') else {
            return Err(Error::message(format!("Invalid argument to {arg}, aborting.")));
        };
        let (Ok(ra), Ok(dec)) = (sra.parse::<f64>(), sdec.parse::<f64>()) else {
            return Err(Error::message(format!("Invalid argument to {arg}, aborting.")));
        };
        let Some(wcs) = wcs else {
            return Err(Error::message(
                "The reference image of the sequence does not have the WCS information required for star selection by equatorial coordinates",
            ));
        };
        let Some([fx, fy]) = wcs.world_to_pixel(ra, dec) else {
            return Err(Error::message("The given coordinates are not in the image, aborting"));
        };
        // `wcs2pix2`: the grid of WCSLIB is 1-based, the one of the reference is half a pixel
        // lower, so the coordinates of the message and of the box are offset by 0.5.
        let (fx, fy) = (fx - 0.5, fy - 0.5);
        let (dx, dy) = (fx, ry as f64 - fy);
        messages.push(format!("Coordinates of the star: {dx:.1}, {dy:.1}"));
        if arg.starts_with("-wcs=") {
            target_descr = Some(format!("at {ra}, {dec}"));
        }
        (dx, dy)
    } else {
        return Err(Error::message(format!("Invalid argument {arg}, aborting.")));
    };
    let mut area = PsfBox { x: (cx - start) as i64, y: (cy - start) as i64, w: size as i64, h: size as i64 };
    if area.x < 0 || area.y < 0 || area.h <= 0 || area.w <= 0 || area.x + area.w >= rx || area.y + area.h >= ry {
        return Err(Error::message("The given coordinates are not in the image, aborting"));
    }
    if area.enforce(rx, ry) {
        return Err(Error::message("Selection was not completely inside the first image of the sequence, aborting."));
    }
    Ok(Some((area, target_descr)))
}

/// `get_photo_area_from_ra_dec`: the box of a star of a NINA file, in the coordinates of the
/// reference frame.
fn area_from_ra_dec(wcs: &astrot_core::wcs::Wcs, ra: f64, dec: f64, rx: i64, ry: i64, outer: f64) -> Option<PsfBox> {
    let [fx, fy] = wcs.world_to_pixel(ra, dec)?;
    let (fx, fy) = (fx - 0.5, fy - 0.5);
    let (dx, dy) = (fx, ry as f64 - fy);
    let start = 1.5 * outer;
    let size = 3.0 * outer;
    // The NINA file rounds the corner, the `-wcs` argument truncates it, as the reference does.
    let area = PsfBox {
        x: i64::from(astrot_stats::robust::round_to_int(dx - start)),
        y: i64::from(astrot_stats::robust::round_to_int(dy - start)),
        w: size as i64,
        h: size as i64,
    };
    if area.x < 0 || area.y < 0 || area.h <= 0 || area.w <= 0 || area.x + area.w >= rx || area.y + area.h >= ry {
        return None;
    }
    Some(area)
}

/// `area_is_unique`: two boxes do not overlap by more than half their size.
fn area_is_unique(area: &PsfBox, areas: &[PsfBox]) -> bool {
    let half = area.w / 2;
    !areas.iter().any(|a| (area.x - a.x).abs() < half && (area.y - a.y).abs() < half)
}

/// `parse_nina_stars_file_using_WCS`: the comparison star file of NINA, with its
/// `Type,Name,RA,Dec` columns and its `# Pipeline:` metadata line.
#[allow(clippy::too_many_arguments)]
/// `MAX_REF_STARS`: the stars of a light curve, the variable one included.
pub(super) const MAX_REF_STARS: usize = 50;
/// `DEFAULT_MAX_REF_STARS`: the reference stars taken from a star list by default.
const DEFAULT_MAX_REF_STARS: usize = 19;

/// `parse_nina_stars_file_using_WCS`: the target and at most `max_refs` comparison stars.
fn read_nina_file(
    path: &Path,
    wcs: &astrot_core::wcs::Wcs,
    rx: i64,
    ry: i64,
    outer: f64,
    max_refs: usize,
    messages: &mut Vec<String>,
) -> Result<(Vec<PsfBox>, Option<String>, Option<LcMetadata>)> {
    // the target uses one of the MAX_REF_STARS slots
    let max_refs = if (1..MAX_REF_STARS).contains(&max_refs) { max_refs } else { MAX_REF_STARS - 1 };
    let text = match astrot_core::textfile::read_table(path) {
        Ok(t) => t,
        Err(e) => {
            let reason = match e.kind() {
                std::io::ErrorKind::NotFound => "No such file or directory".to_string(),
                _ => e.to_string(),
            };
            return Err(Error::message(format!("Could not open the catalog ({reason})")));
        }
    };
    let mut metadata: Option<LcMetadata> = None;
    let mut header: Option<Vec<String>> = None;
    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            // the header of the lists this suite writes, and of those of the reference
            if let Some(rest) = rest.strip_prefix(" Pipeline: ").or_else(|| rest.strip_prefix(" Siril: ")) {
                let parsed = (|| {
                    let (n, r) = rest.split_once(" stars, dVmag ")?;
                    let (dv, r) = r.split_once(", dBV ")?;
                    let (dbv, r) = r.split_once(", max e_mag ")?;
                    Some(LcMetadata {
                        nb_comp_stars: n.trim().parse().ok()?,
                        delta_vmag: dv.trim().parse().ok()?,
                        delta_bv: dbv.trim().parse().ok()?,
                        max_emag: r.trim().parse().ok()?,
                        aavso_chartid: None,
                    })
                })();
                metadata = parsed;
            }
            continue;
        }
        if header.is_none() {
            header = Some(line.split(',').map(|f| f.trim().to_string()).collect());
            continue;
        }
        rows.push(line.split(',').map(|f| f.trim().to_string()).collect());
    }
    let Some(header) = header else {
        return Err(Error::message("No columns found in the catalogue"));
    };
    let column = |name: &str| header.iter().position(|c| c.eq_ignore_ascii_case(name));
    let (Some(type_col), Some(ra_col), Some(dec_col)) = (column("type"), column("ra"), column("dec")) else {
        return Err(Error::message("Missing column in the catalogue"));
    };
    let name_col = column("name");
    let mut areas: Vec<PsfBox> = Vec::new();
    let mut target_descr = None;
    let mut target_acquired = false;
    let mut nb_refs = 0usize;
    for row in &rows {
        if row.len() != header.len() {
            return Err(Error::message(format!("Malformed line found {}", row.join(","))));
        }
        let kind = row[type_col].to_ascii_lowercase();
        let (Ok(ra), Ok(dec)) = (row[ra_col].parse::<f64>(), row[dec_col].parse::<f64>()) else {
            return Err(Error::message(format!("Malformed line found {}", row.join(","))));
        };
        let name = name_col.map(|c| row[c].clone()).unwrap_or_default();
        if kind == "target" {
            target_descr = Some(name.clone());
            match area_from_ra_dec(wcs, ra, dec, rx, ry, outer) {
                Some(area) => {
                    areas.insert(0, area);
                    target_acquired = true;
                    messages.push(format!("Target star identified: {name}"));
                }
                None => {
                    messages.push("There was a problem finding the target star in the image, cannot continue with the light curve".into());
                    break;
                }
            }
        } else if nb_refs < max_refs && (kind == "comp1" || kind == "comp2") {
            match area_from_ra_dec(wcs, ra, dec, rx, ry, outer) {
                None => messages.push(format!("Star {name} could not be used because it's on the borders or outside")),
                Some(area) if area_is_unique(&area, &areas) => {
                    areas.push(area);
                    nb_refs += 1;
                    messages.push(format!("star {name} [{kind}] added as a reference star"));
                }
                Some(_) => messages.push(format!("Star {name} ignored because it was too close to another")),
            }
        }
        if target_acquired && nb_refs == max_refs {
            break;
        }
    }
    if !target_acquired {
        areas.clear();
        target_descr = None;
    }
    Ok((areas, target_descr, metadata))
}

// ---------------------------------------------------------------------------------------------
// the command

#[allow(clippy::too_many_lines)]
fn exec_light_curve(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: LcParams = de(v)?;
    if in_folder(&p.words) {
        return super::timeseries::exec(e, &p.words);
    }
    let mut it = p.words.iter();
    let Some(name) = it.next() else {
        return Err(Error::param("light_curve", "Sequence name is required as first argument"));
    };
    let Some(layer_word) = it.next() else {
        return Err(words::usage_err(
            "light_curve sequencename channel [-autoring] {-at=x,y | -wcs=ra,dec} {-refat=x,y | -refwcs=ra,dec} ... | -ninastars=file [-maxrefs=19]",
        ));
    };
    let seq = load_sequence(e, name)?;
    let nb_layers = seq.nb_layers.max(0) as usize;
    let layer = super::stars::strtoll_prefix(layer_word).unwrap_or(0).max(0) as usize;
    if layer >= nb_layers {
        return Err(Error::message(format!("PSF cannot be computed on channel {layer} for this sequence of {nb_layers} channels")));
    }
    let mut messages: Vec<String> = Vec::new();

    // `sequence_drifts`: a sequence that moved by a quarter of its width cannot be measured.
    if let Some(regs) = seq.regparam.get(layer).and_then(Option::as_ref) {
        let reference = seq.find_refimage().min(regs.len().saturating_sub(1));
        let (ox, oy) = ((seq.rx / 2) as f64, (seq.ry / 2) as f64);
        for i in 0..seq.number.max(0) as usize {
            if i >= regs.len() || i >= seq.imgparam.len() || !seq.imgparam[i].incl {
                continue;
            }
            let (mut x, mut y) = (ox, oy);
            super::seqreg::transf_point(&mut x, &mut y, &regs[i].h, &regs[reference].h, 1.0);
            let dist = ((x - ox) * (x - ox) + (y - oy) * (y - oy)).sqrt();
            if dist > (seq.rx / 4) as f64 {
                return Err(Error::message(format!(
                    "Warning: the sequence appears to have heavy drifted images ({} pixels for image {}), photometry will probably not be reliable. Check the sequence and exclude some images",
                    dist as i64, i
                )));
            }
        }
    } else {
        messages.push(format!("Sequence drift could not be checked as sequence has no regdata on layer {layer}"));
    }

    let refimage = seq.find_refimage();
    let ref_img = seq.load_image(refimage)?;
    let (rx, ry) = (seq.rx as i64, seq.ry as i64);

    // `-autoring`: the rings come from the FWHM of the reference frame.
    let mut rest = it.peekable();
    let autoring = rest.peek().is_some_and(|w| w.as_str() == "-autoring");
    if autoring {
        rest.next();
    }
    let phot = phot_prefs(e);
    let mut rings: Option<(f64, f64)> = None;
    let outer = if autoring {
        let fwhm = measure_image_fwhm(e, &ref_img, layer)?;
        if fwhm <= 0.0 {
            return Err(Error::message("Could not find stars in the reference image, aborting."));
        }
        let inner = phot.auto_inner_factor * f64::from(fwhm);
        let outer = phot.auto_outer_factor * f64::from(fwhm);
        messages.push(format!("Setting inner and outer photometry ring radii to {inner:.1} and {outer:.1} (FWHM is {fwhm:.6})"));
        if phot.force_radius && phot.aperture >= inner {
            return Err(Error::message(format!(
                "The forced aperture radius ({:.1}) is not smaller than the inner radius computed by -autoring ({inner:.1}). Use a dynamic or a smaller aperture, aborting.",
                phot.aperture
            )));
        }
        // the settings are not modified: the rings serve this run only (seqpsf_with_rings)
        rings = Some((inner, outer));
        outer
    } else {
        messages.push(format!("Using preconfigured inner and outer photometry ring radii of {:.1} and {:.1}", phot.inner, phot.outer));
        phot.outer
    };

    let wcs = astrot_core::wcs::Wcs::from_meta(&ref_img.meta);
    let args: Vec<&String> = rest.collect();
    let mut areas: Vec<PsfBox> = Vec::new();
    let mut target_descr: Option<String> = None;
    let mut metadata: Option<LcMetadata> = None;
    if let Some(first) = args.first() {
        if let Some(file) = first.strip_prefix("-ninastars=") {
            if file.is_empty() {
                return Err(Error::message(format!("Missing argument to {first}, aborting.")));
            }
            let Some(wcs) = wcs.as_ref() else {
                return Err(Error::message(
                    "No image in the sequence was found with the WCS information required for star selection by equatorial coordinates, plate solve the reference or the current",
                ));
            };
            // The reference resolves the file against the working directory of the sequence.
            let path = if Path::new(file).is_absolute() { PathBuf::from(file) } else { e.cwd.join(file) };
            // `-maxrefs=` right after the list: the number of reference stars taken from it
            let mut max_refs = DEFAULT_MAX_REF_STARS;
            if let Some(value) = args.get(1).and_then(|a| a.strip_prefix("-maxrefs=")) {
                max_refs = value.parse::<usize>().ok().filter(|v| (1..MAX_REF_STARS).contains(v)).ok_or_else(|| {
                    Error::message(format!("Invalid argument to -maxrefs=, it must be between 1 and {}, aborting.", MAX_REF_STARS - 1))
                })?;
            }
            let (a, descr, meta) = read_nina_file(&path, wcs, rx, ry, outer, max_refs, &mut messages)?;
            areas = a;
            target_descr = descr;
            metadata = meta;
        } else {
            for arg in &args {
                if let Some((area, descr)) = star_area(arg, rx, ry, outer, wcs.as_ref(), &mut messages)? {
                    areas.push(area);
                    if descr.is_some() {
                        target_descr = descr;
                    }
                }
            }
        }
    }
    if areas.is_empty() {
        return Err(Error::message("No photometry data found, error"));
    }

    // `light_curve_worker`: every box is measured by `seqpsf`, the registration data moving it
    // from frame to frame, or the star of the previous frame when there are none.
    let framing = if seq.regparam.get(layer).and_then(Option::as_ref).is_none() {
        PsfFraming::FollowStar
    } else if has_usable_registration(&seq, layer) {
        PsfFraming::Registered
    } else {
        PsfFraming::Original
    };
    let before = e.photometry.sets.len();
    let mut recorded = 0usize;
    // the rings of -autoring for the measurements of this run, the settings put back after it
    let saved_rings = rings.map(|(inner, outer)| {
        let old = (e.prefs.get("photometry.inner").cloned(), e.prefs.get("photometry.outer").cloned());
        e.prefs.insert("photometry.inner".into(), fmt_g(inner));
        e.prefs.insert("photometry.outer".into(), fmt_g(outer));
        old
    });
    let restore = |e: &mut Engine| {
        if let Some((inner, outer)) = &saved_rings {
            for (key, old) in [("photometry.inner", inner), ("photometry.outer", outer)] {
                match old {
                    Some(v) => e.prefs.insert(key.into(), v.clone()),
                    None => e.prefs.remove(key),
                };
            }
        }
    };
    for (star, area) in areas.iter().enumerate() {
        let measured = run_seqpsf(e, &seq, layer, *area, framing, Vec::new());
        if star == 0 && measured.is_err() {
            restore(e);
        }
        match measured {
            Ok(o) => {
                messages.extend(o.messages);
                recorded += 1;
            }
            Err(err) => {
                if star == 0 {
                    return Err(Error::message(format!("Failed to analyse the variable star photometry ({err})")));
                }
                messages.push(format!("Failed to analyse the photometry of reference star {star}"));
            }
        }
    }
    restore(e);
    let sets: Vec<PhotometrySet> = e.photometry.sets[before..before + recorded].to_vec();
    if sets.is_empty() {
        return Err(Error::message("No photometry data found, error"));
    }

    // Dates and exposures of the frames, read from their headers.
    let n = sets[0].magnitudes.len();
    let mut raws: Vec<Option<FitsDate>> = vec![None; n];
    let mut included = vec![false; n];
    let mut exposure = 0.0f64;
    for i in 0..n.min(seq.imgparam.len()) {
        included[i] = seq.imgparam[i].incl;
        let (date, exp) = frame_date_and_exposure(&seq, i);
        raws[i] = date;
        if exp > 0.0 {
            exposure = exp;
        }
    }
    // `g_date_time_add_seconds(tsi, seq->exposure * 0.5)`: the middle of the frame, with the
    // exposure the sequence ended up with.
    let dates: Vec<Option<f64>> = raws
        .into_iter()
        .map(|d| {
            d.map(|mut d| {
                d.add_seconds(exposure * 0.5);
                d.julian()
            })
        })
        .collect();

    let force_radius = phot.force_radius;
    let curve = build_light_curve(&sets[0], &sets[1..], &included, &dates, force_radius, metadata.as_ref(), &mut messages)?;
    let text = light_curve_dat(&curve);
    let dat = e.cwd.join("light_curve.dat");
    astrot_core::textfile::write(&dat, &text).map_err(|err| Error::io(&dat, err))?;
    messages.push("light_curve.dat has been saved.".into());
    let png = e.cwd.join(png_name());
    let plot = light_curve_png(&curve.points, &[], 800, 600, false)?;
    astrot_io::save(&png, &plot, &astrot_io::SaveOptions { sample: SampleFormat::U8, ..Default::default() })
        .map_err(|err| Error::message(err.to_string()))?;
    messages.push(format!("{} has been saved.", png_name()));
    Ok(Outcome {
        messages,
        data: Some(json!({
            "points": text.lines().filter(|l| !l.starts_with('#')).count(),
            "file": "light_curve.dat",
            "plot": png_name(),
            "target": target_descr,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "light_curve",
        aliases: &["ninalightcurve"],
        usage: "light_curve sequencename channel [-autoring] {-at=x,y | -wcs=ra,dec} {-refat=x,y | -refwcs=ra,dec} ... | -ninastars=file [-maxrefs=19] | -folder=folder {-at=x,y | -wcs=ra,dec} {-refat=x,y[,mag] | -refwcs=ra,dec[,mag] | -refat=auto} ... [-check=x,y | -checkwcs=ra,dec] [-channel=] [-ref=1] [-aperture=0] [-inner=0] [-outer=0] [-out=file] [-name=] [-filter=] [-aavso=observer] [-list]",
        summary: "The light curve of a variable star and its comparison stars, on a sequence or, with `-folder=`, on the images of a folder, registered or not. `-refat=auto` chooses the comparison stars, `-check=` measures a star that should not vary, `-list` only tells what the folder holds; the radii are in pixels, 0 taking them from the size of the stars",
        origins: &[Origin::Engine],
        needs_image: false,
        records_history: false,
        parse: parse_light_curve,
        exec: exec_light_curve,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn set(sequence: &str, mags: &[Option<f64>]) -> PhotometrySet {
        PhotometrySet {
            sequence: sequence.into(),
            magnitudes: mags.to_vec(),
            errors: mags.iter().map(|m| m.map(|_| 0.05)).collect(),
            snrs: mags.iter().map(|m| m.map(|_| 40.0)).collect(),
        }
    }

    #[test]
    fn a_wcs_star_is_positioned_in_the_reference_grid() {
        // The tangent point at the centre of a 200 x 200 frame, one thousandth of a degree per
        // pixel: the sky position of the pixel (50, 100) (0 based, top down) must come back as
        // `50.5, 99.5`, the coordinates `-wcs` prints and the ones the box is built from.
        let wcs = astrot_core::wcs::Wcs {
            crval: [150.0, 2.0],
            crpix: [100.0, 100.0],
            cd: [-0.001, 0.0, 0.0, 0.001],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        };
        let mut messages = Vec::new();
        let (area, descr) = star_area("-wcs=150.049030,2.000999", 200, 200, 20.0, Some(&wcs), &mut messages)
            .expect("a star inside the frame")
            .expect("an area");
        assert!(messages.iter().any(|m| m == "Coordinates of the star: 50.5, 99.5"), "{messages:?}");
        assert_eq!(descr.as_deref(), Some("at 150.04903, 2.000999"), "the variable star is the target");
        // start = 1.5 * outer = 30, size = 3 * outer = 60, truncating the corner.
        assert_eq!((area.x, area.y, area.w, area.h), (20, 69, 60, 60));
        let (_, descr) = star_area("-refwcs=150.049030,2.000999", 200, 200, 20.0, Some(&wcs), &mut messages)
            .expect("a reference star")
            .expect("an area");
        assert!(descr.is_none(), "a comparison star is never the target");
    }

    #[test]
    fn the_julian_date_of_a_date_obs() {
        let d = parse_fits_date("2026-10-19T20:30:15.250").expect("a FITS date");
        assert_eq!((d.year, d.month, d.day, d.hour, d.min, d.sec, d.micro), (2026, 10, 19, 20, 30, 15, 250_000));
        // JD 2451545.0 is 2000-01-01T12:00:00 TT/UTC.
        let j2000 = parse_fits_date("2000-01-01T12:00:00").expect("J2000").julian();
        assert!((j2000 - 2_451_545.0).abs() < 1e-9, "{j2000}");
        // The second form the reference accepts.
        assert!(parse_fits_date("2026-10-19T20-30-15").is_some());
        assert!(parse_fits_date("19/10/2026").is_none());
    }

    #[test]
    fn the_date_carries_the_half_exposure() {
        let mut d = parse_fits_date("2026-10-19T23:59:59").expect("a date");
        d.add_seconds(2.0);
        assert_eq!((d.day, d.hour, d.min, d.sec, d.micro), (20, 0, 0, 1, 0));
        let mut feb = parse_fits_date("2024-02-28T23:59:59").expect("a leap year");
        feb.add_seconds(2.0);
        assert_eq!((feb.month, feb.day), (2, 29));
    }

    #[test]
    fn the_curve_is_calibrated_with_every_validated_reference() {
        // Target 10.0 in three frames, one reference constant at 8.0 in all of them.
        let target = set("lights", &[Some(10.0), Some(10.1), Some(9.9)]);
        let reference = set("lights", &[Some(8.0), Some(8.0), Some(8.0)]);
        let mut messages = Vec::new();
        let curve = build_light_curve(
            &target,
            std::slice::from_ref(&reference),
            &[true, true, true],
            &[Some(2_460_000.5), Some(2_460_000.6), Some(2_460_000.4)],
            false,
            None,
            &mut messages,
        )
        .expect("a curve");
        // The single reference is a calibrated magnitude of its own: V-C is the difference.
        assert_eq!(curve.points.len(), 3);
        // Sorted by date: the first frame of the header (date .4) is the one at 9.9.
        assert!((curve.points[0].mag - 1.9).abs() < 1e-9);
        assert!((curve.points[1].mag - 2.0).abs() < 1e-9);
        assert!((curve.points[0].date - 2_460_000.4).abs() < 1e-9);
        assert!(messages.iter().any(|m| m.contains("Only one reference star")));
        assert!(messages.iter().any(|m| m == "Calibrated data for 3 points of the light curve, 0 excluded because of invalid photometry"));
    }

    #[test]
    fn a_reference_valid_in_less_than_four_fifths_of_the_frames_is_discarded() {
        let target = set("s", &[Some(10.0); 5]);
        let good = set("s", &[Some(8.0); 5]);
        let poor = set("s", &[Some(8.0), None, None, Some(8.0), None]);
        let mut messages = Vec::new();
        let curve = build_light_curve(&target, &[good, poor.clone()], &[true; 5], &[None; 5], false, None, &mut messages).expect("a curve");
        assert_eq!(curve.points.len(), 5);
        assert!(messages.iter().any(|m| m.contains("Only one reference star was validated")));
        // With no reference good enough the curve is refused.
        let err = build_light_curve(&target, &[poor], &[true; 5], &[None; 5], false, None, &mut messages)
            .expect_err("the reference is not good enough");
        assert!(err.to_string().contains("The reference stars are not good enough"));
    }

    #[test]
    fn the_dat_file_is_the_etd_format() {
        let curve = LightCurve {
            points: vec![LcPoint { date: 2_460_000.25, mag: 1.5, err: 0.05 }, LcPoint { date: 2_460_000.75, mag: -2.25, err: 0.125 }],
            julian0: 2_460_000,
            subtitle: String::new(),
        };
        assert_eq!(light_curve_dat(&curve), "#JD_UT (+ 2460000)\n# JD_UT V-C err\n2460000.250000 1.5 0.05\n2460000.750000 -2.25 0.125");
    }

    #[test]
    fn the_subtitle_is_the_one_of_the_comparison_star_file() {
        let m = LcMetadata { nb_comp_stars: 7, delta_vmag: 0.5, delta_bv: 0.25, max_emag: 0.03, aavso_chartid: None };
        assert_eq!(m.subtitle(), "#7 stars within delta Vmag = 0.50, delta BV = 0.25, max e_mag = 0.03\n");
        let empty = LcMetadata::default();
        assert_eq!(empty.subtitle(), "");
    }

    #[test]
    fn the_plot_of_the_curve_is_a_png_ready_image() {
        let curve = LightCurve {
            points: vec![LcPoint { date: 1.0, mag: 3.0, err: 0.1 }, LcPoint { date: 2.0, mag: 2.0, err: 0.2 }],
            julian0: 1,
            subtitle: String::new(),
        };
        let img = light_curve_png(&curve.points, &[], 200, 120, false).expect("a plot");
        assert_eq!((img.width(), img.height(), img.channels()), (200, 120, 3));
        assert!(img.data().iter().any(|&v| v < 0.5));
    }
}
