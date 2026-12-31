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

//! The masters taken like the lights of the Calibration window, chosen from what their headers
//! say: size, exposure, gain, offset, temperature and filter, and the night for the flats. The
//! ones beside the lights are found by themselves.

use crate::app::AstroTApp;
use crate::l10n::t;
use crate::seqtools::PrepForm;
use astrot_engine::frames::{Frame, FrameKind, Shot, day_of, distance, masters_in, read_frame};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn is_fits(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["fit", "fits", "fts", "fz"].contains(&e.to_ascii_lowercase().as_str()))
}

/// The masters that go with a light: how it was taken and what was found.
struct Found {
    light: Frame,
    masters: Vec<Frame>,
}

/// The search of the masters beside the lights, on a thread of its own.
pub(crate) struct Search {
    window: u64,
    lights: String,
    found: Arc<Mutex<Option<Found>>>,
}

/// The masters near the folder of the lights: the ones of the masters folder, of a `masters`
/// folder, and the files named as masters in the folders beside.
fn near(library: &str, folder: &str) -> Vec<Frame> {
    let lights = PathBuf::from(folder);
    let around: Vec<PathBuf> = std::iter::once(lights.clone()).chain(lights.parent().map(Path::to_path_buf)).collect();
    let mut dirs: Vec<PathBuf> = around.iter().map(|d| d.join("masters")).collect();
    if !library.trim().is_empty() {
        dirs.insert(0, PathBuf::from(library.trim()));
    }
    dirs.retain(|d| d.is_dir());
    let mut out: Vec<Frame> = dirs.iter().flat_map(|d| masters_in(d)).collect();
    let beside = around.iter().flat_map(|d| astrot_core::disk::entries(d)).filter(|p| p.is_dir() && !dirs.contains(p));
    for dir in around.iter().cloned().chain(beside) {
        let mut files = astrot_core::disk::entries(&dir);
        files.retain(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            is_fits(p) && (name.contains("master") || name.contains("stacked"))
        });
        out.extend(files.iter().filter_map(|p| read_frame(p, &dir).ok()).filter(|f| f.kind.is_some_and(|k| k != FrameKind::Light)));
    }
    out.retain(|f| is_fits(&f.path));
    out
}

fn describe(s: &Shot, kind: FrameKind) -> String {
    let mut out = Vec::new();
    if s.size != (0, 0) {
        out.push(format!("{}x{}", s.size.0, s.size.1));
    }
    if let Some(v) = s.exposure.filter(|_| kind == FrameKind::Dark) {
        out.push(format!("{v} s"));
    }
    if kind == FrameKind::Flat {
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
        let light = self.first_light().and_then(|p| read_frame(Path::new(&p), Path::new(&self.lights_folder)).ok());
        let Some(light) = light else {
            self.log = vec![format!("error: {}", t("Choose the lights first: the masters are matched to the header of the first one"))];
            return;
        };
        self.log = Vec::new();
        let mut masters = masters_in(&dir);
        masters.retain(|m| is_fits(&m.path));
        self.use_masters(&Found { light, masters }, false);
    }

    /// Fills the fields with the masters closest to the light. `empty`: only the fields with
    /// nothing in them, without a word on what is missing.
    fn use_masters(&mut self, found: &Found, empty: bool) {
        let (shot, day) = (&found.light.shot, day_of(&found.light.night));
        let mut lines = Vec::new();
        for (kind, name) in [(FrameKind::Bias, "Bias"), (FrameKind::Dark, "Dark"), (FrameKind::Flat, "Flat")] {
            let best = found
                .masters
                .iter()
                .filter(|m| m.kind == Some(kind))
                .filter_map(|m| distance(kind, &m.shot, day_of(&m.night), shot, day, self.dark_optim).map(|d| (d, m)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, m)| m);
            let (field, on) = match kind {
                FrameKind::Bias => (&mut self.bias, &mut self.use_bias),
                FrameKind::Dark => (&mut self.dark, &mut self.use_dark),
                _ => (&mut self.flat, &mut self.use_flat),
            };
            if empty && !field.trim().is_empty() {
                continue;
            }
            let Some(m) = best else {
                if !empty {
                    let text = t("%1: no master in the folder goes with the lights (%2)");
                    lines.push(text.replace("%1", name).replace("%2", &describe(shot, kind)));
                }
                continue;
            };
            let file = m.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            lines.push(format!("{name}: {file} ({})", describe(&m.shot, kind)));
            (*field, *on) = (m.path.display().to_string(), true);
        }
        if empty && !lines.is_empty() {
            self.log.push(t("Masters found for these lights:").to_string());
        }
        self.log.extend(lines);
    }
}

impl AstroTApp {
    /// Looks for the masters of the lights of the Calibration window `id` when they change, and
    /// puts the ones found in its empty fields.
    pub(crate) fn look_for_masters(&mut self, ctx: &egui::Context, id: u64, f: &mut PrepForm) {
        let lights = f.lights.first().unwrap_or(&f.lights_folder).clone();
        if f.searched.as_ref() != Some(&lights) {
            f.searched = Some(lights.clone());
            self.masters_search = None;
            let Some(first) = f.first_light().map(PathBuf::from) else { return };
            // lights chosen one by one can be out of the folder of the window
            let folder = first.parent().map(|p| p.display().to_string()).unwrap_or_default();
            let library = f.masters_dir.clone();
            let work = move || {
                let light = read_frame(&first, Path::new(&folder)).ok()?;
                Some(Found { light, masters: near(&library, &folder) })
            };
            let found = Arc::new(Mutex::new(None));
            if self.background_jobs {
                let (there, ctx) = (found.clone(), ctx.clone());
                let _ = std::thread::Builder::new().name("astrot-masters".into()).spawn(move || {
                    let result = work();
                    if let Ok(mut place) = there.lock() {
                        *place = result;
                    }
                    ctx.request_repaint();
                });
            } else if let Ok(mut place) = found.lock() {
                *place = work();
            }
            self.masters_search = Some(Search { window: id, lights: lights.clone(), found });
        }
        let ready = self.masters_search.as_ref().filter(|s| s.window == id && s.lights == lights);
        if let Some(found) = ready.and_then(|s| s.found.lock().ok()?.take()) {
            self.masters_search = None;
            f.use_masters(&found, true);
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
        assert!(found[0].kind == Some(FrameKind::Dark) && found[0].shot.size == (64, 48));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The masters beside the lights fill the empty fields when the lights change, and the choices
    /// of the user stay.
    #[test]
    fn the_masters_beside_the_lights_are_found() {
        let dir = std::env::temp_dir().join(format!("astrot_beside_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cam = |kind: &'static str| [("IMAGETYP", kind), ("EXPTIME", "300.0"), ("GAIN", "100")];
        fits(&dir.join("lights/l1.fit"), &cam("'LIGHT   '"));
        fits(&dir.join("masters/dark_stacked.fit"), &cam("'DARK    '"));
        fits(&dir.join("masters/pp_flat_stacked.fit"), &cam("'FLAT    '"));
        fits(&dir.join("biases/master_bias.fit"), &cam("'BIAS    '"));
        let mut app = AstroTApp::new();
        app.settings.masters_dir = String::new();
        let mut f = PrepForm::new(dir.join("lights").display().to_string());
        f.flat = "mine.fit".into();
        app.look_for_masters(&egui::Context::default(), 1, &mut f);
        assert!(f.dark.ends_with("dark_stacked.fit") && f.bias.ends_with("master_bias.fit"), "{} {}", f.dark, f.bias);
        assert_eq!((f.flat.as_str(), f.log.len()), ("mine.fit", 3), "{:?}", f.log);
        // the master of the flats calibrated by a script
        f.flat.clear();
        f.searched = None;
        app.look_for_masters(&egui::Context::default(), 1, &mut f);
        assert!(f.flat.ends_with("pp_flat_stacked.fit"), "{}", f.flat);
        // a field emptied by hand stays empty
        f.dark.clear();
        app.look_for_masters(&egui::Context::default(), 1, &mut f);
        assert!(f.dark.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
