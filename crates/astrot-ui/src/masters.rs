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

//! The images and the projects opened last, newest first, for the Open and Project menus of
//! the toolbar. They live in `recent.json` beside the settings, apart from them: the Settings

//! The masters of a folder that were taken like the lights of the Calibration window, chosen
//! from what their headers say: size, exposure, gain, offset, temperature and filter, and the
//! night for the flats.

use crate::l10n::t;
use crate::seqtools::PrepForm;
use crate::stack_advice::{Shot, shot_of};
use std::path::{Path, PathBuf};

/// How many files are read at most, and how deep the folders are followed.
const MAX_FILES: usize = 5000;
const MAX_DEPTH: usize = 4;
/// The temperatures of a dark and of the lights that still go together, in degrees.
const WARMER: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bias,
    Dark,
    Flat,
}

#[derive(Debug, Clone)]
struct Master {
    path: PathBuf,
    kind: Kind,
    shot: Shot,
    /// The day it was taken, counted from a fixed one.
    day: Option<i64>,
    /// The header or the name says that it is a stack.
    stacked: bool,
}

/// The kind a header value or a name tells. A dark of the flats is none of the three.
fn kind_of(text: &str) -> Option<Option<Kind>> {
    let s = text.to_lowercase();
    match (s.contains("dark"), s.contains("flat")) {
        (true, true) => Some(None),
        (true, false) => Some(Some(Kind::Dark)),
        (false, true) => Some(Some(Kind::Flat)),
        _ if s.contains("bias") || s.contains("zero") || s.contains("offset") => Some(Some(Kind::Bias)),
        _ if s.contains("light") => Some(None),
        _ => None,
    }
}

fn day_of(date: &str) -> Option<i64> {
    let day = chrono::NaiveDate::parse_from_str(date.trim().get(..10)?, "%Y-%m-%d").ok()?;
    Some(chrono::Datelike::num_days_from_ce(&day).into())
}

fn is_fits(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["fit", "fits", "fts", "fz"].contains(&e.to_ascii_lowercase().as_str()))
}

fn files_in(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if out.len() >= MAX_FILES {
            return;
        }
        if p.is_dir() {
            if depth < MAX_DEPTH {
                files_in(&p, depth + 1, out);
            }
        } else if is_fits(&p) {
            out.push(p);
        }
    }
}

fn read(path: &Path) -> Option<Master> {
    let (meta, w, h) = astrot_fits::read_metadata(path).ok()?;
    let name = path.file_stem()?.to_string_lossy().to_lowercase();
    let folder = path.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let header = meta.get_str("IMAGETYP").or_else(|| meta.get_str("FRAMETYP")).and_then(kind_of);
    // the dark of the flats often says only "dark" in its header
    let kind = match kind_of(&name) {
        Some(None) => None,
        named => header.or(named).or_else(|| kind_of(&folder)).flatten(),
    }?;
    let mut shot = shot_of(&meta, w, h);
    if shot.filter.is_empty()
        && kind == Kind::Flat
        && let Some(f) = name.split(|c: char| !c.is_alphanumeric()).find(|w| FILTERS.contains(w))
    {
        shot.filter = f.to_string();
    }
    let count = ["STACKCNT", "NCOMBINE"].iter().find_map(|k| meta.get_i64(k)).unwrap_or(1);
    Some(Master {
        path: path.to_path_buf(),
        kind,
        shot,
        day: meta.get_str("DATE-OBS").and_then(day_of),
        stacked: count > 1 || name.contains("master") || name.contains("stack"),
    })
}

/// The names of filters looked for in the name of a flat whose header has none.
const FILTERS: [&str; 14] = ["l", "r", "g", "b", "lum", "luminance", "red", "green", "blue", "ha", "oiii", "o3", "sii", "s2"];

/// The masters of `dir`. Three files alike or more, none of them a stack, are single frames.
fn masters_in(dir: &Path) -> Vec<Master> {
    let mut files = Vec::new();
    files_in(dir, 0, &mut files);
    let all: Vec<Master> = crate::parx::tasks(&files[..], |p| read(p)).into_iter().flatten().collect();
    let alike = |a: &Master, b: &Master| {
        a.kind == b.kind
            && !b.stacked
            && Shot { temperature: None, ..a.shot.clone() } == Shot { temperature: None, ..b.shot.clone() }
            && a.shot.temperature.zip(b.shot.temperature).is_none_or(|(a, b)| (a - b).abs() < 1.5)
    };
    all.iter().filter(|m| m.stacked || all.iter().filter(|o| alike(m, o)).count() < 3).cloned().collect()
}

/// How far `m` is from the lights, `None` when it does not go with them. A value missing in one
/// of the two headers weighs more than any difference allowed.
fn distance(m: &Master, light: &Shot, day: Option<i64>, any_exposure: bool) -> Option<f64> {
    const UNKNOWN: f64 = 1000.0;
    let s = &m.shot;
    if s.size != light.size {
        return None;
    }
    let near = |a: Option<f64>, b: Option<f64>, by: f64| match a.zip(b) {
        Some((a, b)) => ((a - b).abs() <= by).then(|| (a - b).abs()),
        None => Some(UNKNOWN),
    };
    let mut d = m.day.zip(day).map_or(0.0, |(a, b)| (a - b).abs() as f64 / 365.0);
    if m.kind == Kind::Flat {
        return match (s.filter.is_empty(), light.filter.is_empty()) {
            (false, false) => s.filter.eq_ignore_ascii_case(&light.filter).then_some(d),
            (true, true) => Some(d),
            _ => Some(d + UNKNOWN),
        };
    }
    d += near(s.gain, light.gain, 0.5)? + near(s.offset, light.offset, 0.5)?;
    if m.kind == Kind::Bias {
        // the bias changes little with the temperature
        return Some(d + s.temperature.zip(light.temperature).map_or(0.0, |(a, b)| (a - b).abs()));
    }
    d += near(s.temperature, light.temperature, WARMER)?;
    d += match s.exposure.zip(light.exposure) {
        // a dark that is scaled is better longer than the lights than shorter
        Some((a, b)) if any_exposure => 100.0 * (a - b).abs() / a.max(b) + if a < b { 50.0 } else { 0.0 },
        Some((a, b)) => ((a - b).abs() <= 0.05 * b).then(|| 100.0 * (a - b).abs() / b)?,
        None => UNKNOWN,
    };
    Some(d)
}

fn describe(s: &Shot, kind: Kind) -> String {
    let mut out = vec![format!("{}x{}", s.size.0, s.size.1)];
    if let Some(v) = s.exposure.filter(|_| kind == Kind::Dark) {
        out.push(format!("{v} s"));
    }
    if kind == Kind::Flat {
        if !s.filter.is_empty() {
            out.push(s.filter.clone());
        }
    } else {
        for (name, v) in [("Gain", s.gain), ("Offset", s.offset)] {
            if let Some(v) = v {
                out.push(format!("{} {v}", t(name)));
            }
        }
        if let Some(v) = s.temperature {
            out.push(format!("{v:.0} °C"));
        }
    }
    out.join(", ")
}

impl PrepForm {
    /// Puts in the window the masters of its folder that go with the first light, and says in the
    /// log which ones, and what is missing. A field with no match keeps what it has.
    pub(crate) fn match_masters(&mut self) {
        let dir = PathBuf::from(self.masters_dir.trim());
        if !dir.is_dir() {
            self.log = vec![format!("error: {}", t("The masters folder does not exist: %1").replace("%1", &dir.display().to_string()))];
            return;
        }
        let light = self.first_light().and_then(|p| astrot_fits::read_metadata(&p).ok());
        let Some((meta, w, h)) = light else {
            self.log = vec![format!("error: {}", t("Choose the lights first: the masters are matched to the header of a FITS light"))];
            return;
        };
        let (shot, day) = (shot_of(&meta, w, h), meta.get_str("DATE-OBS").and_then(day_of));
        let masters = masters_in(&dir);
        self.log = Vec::new();
        for (kind, name) in [(Kind::Bias, "Bias"), (Kind::Dark, "Dark"), (Kind::Flat, "Flat")] {
            let best = masters
                .iter()
                .filter(|m| m.kind == kind)
                .filter_map(|m| distance(m, &shot, day, self.dark_optim).map(|d| (d, m)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, m)| m);
            let Some(m) = best else {
                let text = t("%1: no master in the folder goes with the lights (%2)");
                self.log.push(text.replace("%1", name).replace("%2", &describe(&shot, kind)));
                continue;
            };
            let path = m.path.display().to_string();
            let file = m.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.log.push(format!("{name}: {file} ({})", describe(&m.shot, kind)));
            let (field, on) = match kind {
                Kind::Bias => (&mut self.bias, &mut self.use_bias),
                Kind::Dark => (&mut self.dark, &mut self.use_dark),
                Kind::Flat => (&mut self.flat, &mut self.use_flat),
            };
            (*field, *on) = (path, true);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn fits(path: &Path, cards: &[(&str, &str)]) {
        let mut head: Vec<String> =
            ["SIMPLE  =                    T", "BITPIX  =                    8", "NAXIS   =                    2"].map(String::from).into();
        head.push("NAXIS1  =                    4".into());
        head.push("NAXIS2  =                    2".into());
        head.extend(cards.iter().map(|(k, v)| format!("{k:<8}= {v:>20}")));
        head.push("END".into());
        let mut text: String = head.iter().map(|c| format!("{c:<80}")).collect();
        text.push_str(&" ".repeat(2880 - text.len() % 2880));
        let mut bytes = text.into_bytes();
        bytes.resize(bytes.len() + 2880, 0);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn the_masters_that_go_with_the_lights_are_chosen() {
        let dir = std::env::temp_dir().join(format!("astrot_match_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cam = |exp: &'static str, temp: &'static str| [("EXPTIME", exp), ("GAIN", "100"), ("OFFSET", "50"), ("CCD-TEMP", temp)];
        let with = |a: &[(&'static str, &'static str)], b: &[(&'static str, &'static str)]| [a, b].concat();
        fits(&dir.join("lights/l1.fit"), &with(&cam("300.0", "-10.0"), &[("FILTER", "'Ha      '"), ("DATE-OBS", "'2026-10-02T22:00:00'")]));
        let m = dir.join("lib");
        fits(&m.join("master_dark_300_warm.fit"), &cam("300.0", "-7.0"));
        fits(&m.join("master_dark_300.fit"), &cam("300.0", "-10.2"));
        fits(&m.join("master_dark_120.fit"), &cam("120.0", "-10.0"));
        fits(&m.join("master_darkflat.fit"), &with(&cam("300.0", "-10.0"), &[("IMAGETYP", "'DARK    '")]));
        fits(&m.join("bias/master.fit"), &[("GAIN", "0"), ("OFFSET", "50")]);
        for (name, filter, day) in
            [("a", "'Ha      '", "'2026-01-01'"), ("b", "'Ha      '", "'2026-10-01'"), ("c", "'OIII    '", "'2026-10-02'")]
        {
            fits(&m.join(format!("{name}.fit")), &[("IMAGETYP", "'FLAT    '"), ("STACKCNT", "20"), ("FILTER", filter), ("DATE-OBS", day)]);
        }
        // single frames, closer than any master
        for i in 0..4 {
            fits(&m.join(format!("raw/dark_{i}.fit")), &cam("300.0", "-10.0"));
        }
        let mut f = PrepForm::new(dir.join("lights").display().to_string());
        f.bias = "mine.fit".into();
        f.masters_dir = m.display().to_string();
        f.match_masters();
        let name = |p: &str| Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!((name(&f.dark), name(&f.flat)), ("master_dark_300.fit".into(), "b.fit".into()), "{:?}", f.log);
        assert_eq!(f.bias, "mine.fit", "another gain: the field keeps what it has");
        assert_eq!(f.log.len(), 3);
        // a dark that is scaled needs no equal exposure
        std::fs::remove_file(m.join("master_dark_300.fit")).unwrap();
        std::fs::remove_file(m.join("master_dark_300_warm.fit")).unwrap();
        f.dark_optim = true;
        f.match_masters();
        assert_eq!(name(&f.dark), "master_dark_120.fit");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_compressed_master_is_in_the_library() {
        let dir = std::env::temp_dir().join(format!("astrot_master_fz_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut img = astrot_core::Image::from_planar(64, 48, 1, (0..64 * 48).map(|i| (i % 50) as f32 / 500.0).collect()).unwrap();
        img.meta.set("IMAGETYP", astrot_core::CardValue::Str("DARK".into()), "");
        img.meta.set("EXPTIME", astrot_core::CardValue::Real(300.0), "");
        let mut e = astrot_engine::Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img);
        e.run_script("set32bits\nsetcompress 1 -type=rice 16\nsave master_dark").unwrap();
        assert!(dir.join("master_dark.fit.fz").is_file());
        let found = masters_in(&dir);
        assert_eq!(found.len(), 1);
        // the size is the one of the image, not of the table that holds it
        assert!(found[0].kind == Kind::Dark && found[0].shot.size == (64, 48));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
