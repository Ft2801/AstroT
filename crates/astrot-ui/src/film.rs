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

//! The frames of a folder run like a film in the Blink Comparator, to find the ones a cloud, a
//! plane or the wind has spoiled. All are drawn with the stretch of the first one, so a change of
//! the sky shows. A key marks a frame; the marked ones move to a subfolder of their folder (and
//! back), or are left out in the Stacking window the film was opened from. Nothing is deleted.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use astrot_stretch::display::{DisplayMode, DisplayOptions};
use egui::{Color32, Key, Ui};
use serde_json::{Value, json};

use crate::l10n::t;
use crate::qt;
use crate::tstar_dialogs::Form;

/// The subfolder the marked frames move to.
pub(crate) const DISCARDED: &str = "discarded";
/// The memory the pictures of a film take, and the sides they are drawn at.
const BUDGET: usize = 400 << 20;
const SIDES: (usize, usize) = (480, 1200);

/// A frame as it is shown: one byte per pixel for one channel, three for a colour frame.
pub(crate) struct Picture {
    size: [usize; 2],
    full: [usize; 2],
    bytes: Vec<u8>,
    pub(crate) top_down: bool,
}

impl Picture {
    pub(crate) fn color_image(&self) -> egui::ColorImage {
        let pixels = if self.bytes.len() == self.size[0] * self.size[1] {
            self.bytes.iter().map(|v| Color32::from_gray(*v)).collect()
        } else {
            self.bytes.as_chunks::<3>().0.iter().map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect()
        };
        egui::ColorImage::new(self.size, pixels)
    }
}

pub(crate) type Slot = OnceLock<Result<Picture, String>>;

/// The folder shown in a window, its pictures as they are read, and the marks.
pub(crate) struct Film {
    dir: PathBuf,
    names: Vec<String>,
    marked: Vec<bool>,
    at: usize,
    playing: bool,
    /// When the shown frame came on.
    since: f64,
    slots: Arc<Vec<Slot>>,
    stop: Arc<AtomicBool>,
    texture: Option<(usize, egui::TextureHandle)>,
    status: String,
    /// The list follows the shown frame.
    follow: bool,
}

impl Drop for Film {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn read(
    path: &Path,
    side: usize,
    lock: Option<&[astrot_stretch::mtf::MtfParams; 3]>,
) -> Result<(Picture, [astrot_stretch::mtf::MtfParams; 3]), String> {
    let img = astrot_core::catch_panic("blink", || astrot_io::load_plan(path)).map_err(|e| e.to_string())?;
    let full = [img.width(), img.height()];
    // The means of even blocks: a colour mosaic comes out grey, without its pattern.
    let step = full[0].max(full[1]).div_ceil(side).max(1).next_multiple_of(if img.channels() == 1 { 2 } else { 1 });
    let small = crate::mdi::box_proxy(&img, full[0].max(full[1]).div_ceil(step)).unwrap_or(img);
    // Each channel on its own: the calibrated frames of a colour camera would be all green.
    let mut opt = DisplayOptions { mode: DisplayMode::AutoStretch, linked: false, ..Default::default() };
    let lock = lock.copied().unwrap_or_else(|| astrot_stretch::display::lock_of(&small, &opt));
    opt.lock = Some(lock);
    let shown = astrot_stretch::display::render(&small, &opt);
    let of = if small.channels() == 1 { 1 } else { 3 };
    let bytes = shown.rgba.as_chunks::<4>().0.iter().flat_map(|p| p[..of].iter().copied()).collect();
    Ok((Picture { size: [shown.width, shown.height], full, bytes, top_down: small.meta.display_top_down }, lock))
}

/// The frames of `dir`: the ones of the sequence `seq`, or every image of the folder.
fn list(dir: &Path, seq: &str) -> Vec<String> {
    if seq.is_empty() { astrot_seq::convert::folder_images(dir).1 } else { crate::seqtools::seq_frames(dir, seq) }
}

/// The folder holds the frames of a sequence file: none can leave it.
fn has_sequence(dir: &Path) -> bool {
    astrot_core::disk::entries(dir).iter().any(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("seq")))
}

/// Moves the files, none over another one; the number moved, or the first error.
fn shift(names: &[String], from: &Path, to: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    if let Some(taken) = names.iter().find(|n| to.join(n).exists()) {
        return Err(t("%1 is already there").replace("%1", &to.join(taken).display().to_string()));
    }
    for (done, n) in names.iter().enumerate() {
        std::fs::rename(from.join(n), to.join(n)).map_err(|e| format!("{n}: {e} ({done}/{})", names.len()))?;
    }
    Ok(names.len())
}

/// Reads the images on threads of their own, `side` pixels at most a side, all with the stretch of
/// the first one that can be read. The threads end when `stop` is set.
pub(crate) fn reel(paths: Vec<PathBuf>, most: usize, ctx: &egui::Context) -> Result<(Arc<Vec<Slot>>, Arc<AtomicBool>), std::io::Error> {
    let slots: Arc<Vec<Slot>> = Arc::new(paths.iter().map(|_| OnceLock::new()).collect());
    let stop = Arc::new(AtomicBool::new(false));
    let answer = (slots.clone(), stop.clone());
    if paths.is_empty() {
        return Ok(answer);
    }
    let ctx = ctx.clone();
    std::thread::Builder::new().name("astrot-blink".into()).spawn(move || {
        // Three bytes per pixel at most, and frames in the shape 3 by 2.
        let side = ((BUDGET / paths.len()) as f64 / 2.0).sqrt() as usize;
        let side = side.clamp(SIDES.0, most);
        let mut lock = None;
        let mut first = 0;
        // The first frame that can be read gives the stretch of all.
        while lock.is_none() && first < paths.len() && !stop.load(Ordering::Relaxed) {
            let made = read(&paths[first], side, None).map(|(p, l)| {
                lock = Some(l);
                p
            });
            let _ = slots[first].set(made);
            first += 1;
            ctx.request_repaint();
        }
        let next = AtomicUsize::new(first);
        let work = || {
            while !stop.load(Ordering::Relaxed) {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = paths.get(i) else { break };
                let _ = slots[i].set(read(path, side, lock.as_ref()).map(|r| r.0));
                ctx.request_repaint();
            }
        };
        // A few whole frames in memory at a time.
        std::thread::scope(|s| {
            for _ in 0..astrot_seq::parallel::max_threads().clamp(1, 4) {
                s.spawn(work);
            }
        });
    })?;
    Ok(answer)
}

impl Film {
    fn open(dir: PathBuf, seq: &str, ctx: &egui::Context) -> Self {
        let names = list(&dir, seq);
        let started = reel(names.iter().map(|n| dir.join(n)).collect(), SIDES.1, ctx);
        let status = started.as_ref().err().map(ToString::to_string).unwrap_or_default();
        let (slots, stop) = started.unwrap_or_default();
        Self {
            marked: vec![false; names.len()],
            at: 0,
            playing: false,
            since: 0.0,
            slots,
            stop,
            texture: None,
            status,
            follow: true,
            names,
            dir,
        }
    }

    fn loaded(&self) -> usize {
        self.slots.iter().filter(|s| s.get().is_some()).count()
    }

    fn go(&mut self, to: usize, time: f64) {
        self.at = to.min(self.names.len().saturating_sub(1));
        self.since = time;
        self.follow = true;
    }

    fn step(&mut self, by: isize, time: f64) {
        if !self.names.is_empty() {
            self.go((self.at as isize + by).rem_euclid(self.names.len() as isize) as usize, time);
        }
    }

    /// Marks the shown frame or clears its mark, and goes on when it marks.
    fn mark(&mut self, time: f64) {
        if let Some(m) = self.marked.get_mut(self.at) {
            *m = !*m;
            if *m && !self.playing && self.at + 1 < self.names.len() {
                self.step(1, time);
            }
        }
    }

    fn marked_names(&self) -> Vec<String> {
        self.names.iter().zip(&self.marked).filter(|(_, m)| **m).map(|(n, _)| n.clone()).collect()
    }

    /// The marked frames go to the subfolder; the pictures of the others stay.
    fn discard(&mut self) {
        let names = self.marked_names();
        let to = self.dir.join(DISCARDED);
        self.status = if has_sequence(&self.dir) {
            t("This folder holds a sequence, whose frames cannot be moved: open the film from the Stacking window to leave them out.")
                .to_string()
        } else {
            match shift(&names, &self.dir, &to) {
                Ok(n) => {
                    let slots = std::mem::take(&mut self.slots);
                    // The workers are done with a film that is fully read; otherwise it is read again.
                    match Arc::try_unwrap(slots) {
                        Ok(old) => {
                            let marked = &self.marked;
                            self.slots = Arc::new(old.into_iter().enumerate().filter(|(i, _)| !marked[*i]).map(|(_, s)| s).collect());
                        }
                        Err(_) => self.slots = Arc::default(),
                    }
                    let marked = std::mem::take(&mut self.marked);
                    let mut keep = marked.iter().map(|m| !m);
                    self.names.retain(|_| keep.next().unwrap_or(true));
                    self.marked = vec![false; self.names.len()];
                    self.at = self.at.min(self.names.len().saturating_sub(1));
                    self.texture = None;
                    t("Moved to %2: %1").replace("%1", &n.to_string()).replace("%2", &to.display().to_string())
                }
                Err(e) => e,
            }
        };
    }

    /// The frames of the subfolder come back.
    fn bring_back(&mut self) {
        let from = self.dir.join(DISCARDED);
        let names = astrot_seq::convert::folder_images(&from).1;
        self.status = match shift(&names, &from, &self.dir) {
            Ok(n) => {
                let _ = std::fs::remove_dir(&from);
                self.slots = Arc::default();
                t("Back in the folder: %1").replace("%1", &n.to_string())
            }
            Err(e) => e,
        };
    }

    /// The pictures no longer match the frames: the folder is read again.
    fn stale(&self) -> bool {
        self.slots.len() != self.names.len()
    }
}

/// Where the film of the window `id` is kept.
fn key(id: u64) -> egui::Id {
    egui::Id::unique(("blink.film", id))
}

/// The film of a window that closes goes with it.
pub(crate) fn forget(ctx: &egui::Context, id: u64) {
    ctx.data_mut(|d| d.remove::<Arc<Mutex<Film>>>(key(id)));
}

fn answer_key(window: u64) -> egui::Id {
    egui::Id::unique(("blink.film.answer", window))
}

/// The frames marked in a film opened from the Stacking window `window`, once.
pub(crate) fn marked_for(ctx: &egui::Context, window: u64) -> Option<Vec<String>> {
    ctx.data_mut(|d| d.remove_temp::<Vec<String>>(answer_key(window)))
}

fn wide(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    let mut b = egui::Button::new(egui::RichText::new(t(text)).color(Color32::WHITE));
    if on {
        b = b.fill(qt::HIGHLIGHT);
    }
    ui.add_sized([246.0, qt::ROW_H], b)
}

/// The two ways of the Blink Comparator; true for the frames of a folder.
pub(crate) fn mode_ui(f: &mut Form, ui: &mut Ui) -> bool {
    let mut frames = f.values.get("frames").and_then(Value::as_bool).unwrap_or(false);
    qt::row(ui, |ui| {
        for (on, text, name) in [(false, "Open Images", "blink_images"), (true, "Frames of a Folder", "blink_frames")] {
            let r = ui.selectable_label(frames == on, t(text));
            f.notes.push((name, r.rect));
            if r.clicked() {
                frames = on;
                f.set("frames", json!(on));
            }
        }
    });
    frames
}

/// The column of the film: the folder, the list, the playback and what happens to the marked
/// frames. `active`: the keys belong to this window.
pub(crate) fn column(f: &mut Form, ui: &mut Ui, time: f64, active: bool) {
    let dir = f.values.get("frames_dir").and_then(Value::as_str).unwrap_or_default().to_string();
    // Another folder is no longer the one of the Stacking window.
    let home = f.values.get("frames_home").and_then(Value::as_str) == Some(dir.as_str());
    let seq = f.values.get("frames_seq").and_then(Value::as_str).filter(|_| home).unwrap_or_default().to_string();
    let window = f.values.get("frames_window").and_then(Value::as_u64).filter(|_| home);
    let r = wide(ui, "Choose Folder...", false);
    f.notes.push(("film_folder", r.rect));
    if r.clicked() {
        f.pick = Some("frames_dir");
    }
    if dir.is_empty() {
        qt::note(ui, "Choose a folder of frames: they run like a film, and a key discards the bad ones before the stacking.");
        return;
    }
    let ctx = ui.ctx().clone();
    let film: Option<Arc<Mutex<Film>>> = ctx.data(|d| d.get_temp(key(f.id)));
    let film = film.filter(|x| x.lock().is_ok_and(|x| x.dir == Path::new(&dir) && !x.stale())).unwrap_or_else(|| {
        let mut new = Film::open(PathBuf::from(&dir), &seq, &ctx);
        // the words on what has just been moved stay
        if let Some(old) = ctx.data(|d| d.get_temp::<Arc<Mutex<Film>>>(key(f.id)))
            && let Ok(old) = old.lock()
            && old.dir == new.dir
        {
            new.status = old.status.clone();
        }
        let new = Arc::new(Mutex::new(new));
        ctx.data_mut(|d| d.insert_temp(key(f.id), new.clone()));
        new
    });
    let Ok(mut film) = film.lock() else { return };
    let film = &mut *film;
    let shown = qt::elide(ui, &dir, 240.0);
    qt::label(ui, &shown).on_hover_text(&dir);
    let n = film.names.len();
    if n == 0 {
        qt::note(ui, "There are no images in this folder.");
    }
    let rate = f.values.get("rate").and_then(Value::as_f64).unwrap_or(500.0).max(50.0) / 1000.0;
    if film.playing && n > 1 {
        let next = (film.at + 1) % n;
        let left = film.since + rate - time;
        if left <= 0.0 && film.slots[next].get().is_some() {
            film.step(1, time);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.clamp(0.01, rate)));
    }
    if active && n > 0 && !ctx.egui_wants_keyboard_input() {
        let pressed = |k: Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        if pressed(Key::ArrowRight) || pressed(Key::ArrowDown) {
            film.playing = false;
            film.step(1, time);
        }
        if pressed(Key::ArrowLeft) || pressed(Key::ArrowUp) {
            film.playing = false;
            film.step(-1, time);
        }
        if pressed(Key::Space) {
            film.playing = !film.playing;
            film.since = time;
        }
        if pressed(Key::X) || pressed(Key::Delete) {
            film.mark(time);
        }
    }
    let list_h = (ui.available_height() - 11.0 * (qt::ROW_H + qt::SPACING)).max(90.0);
    egui::Frame::NONE.fill(qt::BASE).inner_margin(4.0).show(ui, |ui| {
        let row_h = 20.0;
        let mut area = egui::ScrollArea::vertical().id_salt(("film.list", f.id)).max_height(list_h).auto_shrink([false, false]);
        if std::mem::take(&mut film.follow) {
            area = area.vertical_scroll_offset((film.at as f32 * (row_h + ui.spacing().item_spacing.y) - list_h / 2.0).max(0.0));
        }
        area.show_rows(ui, row_h, n, |ui, rows| {
            for i in rows {
                let mark = if film.marked[i] { "\u{d7} " } else { "" };
                let color = if film.marked[i] { crate::theme::PALETTE.log_error } else { Color32::WHITE };
                let width = ui.available_width();
                let r = ui.allocate_ui(egui::vec2(width, row_h), |ui| {
                    ui.set_min_height(row_h);
                    qt::name_row(ui, i == film.at, &format!("{mark}{}", film.names[i]), Some(color), width)
                });
                if r.inner.clicked() {
                    film.playing = false;
                    film.at = i;
                    film.since = time;
                }
            }
        });
    });
    let (loaded, marked) = (film.loaded(), film.marked.iter().filter(|m| **m).count());
    qt::label(ui, &t("Frames: %1, discarded: %2").replace("%1", &n.to_string()).replace("%2", &marked.to_string()));
    if loaded < n {
        ui.add(egui::ProgressBar::new(loaded as f32 / n as f32).desired_width(246.0).text(format!("{loaded}/{n}")));
    }
    qt::row(ui, |ui| {
        qt::label(ui, "Blink Rate (ms):");
        f.mark("rate");
        let mut ms = rate * 1000.0;
        let width = ui.available_width() - 8.0;
        if qt::spin(ui, &mut ms, 50.0, 5000.0, 0, 50.0, width).changed() {
            f.set("rate", json!(ms.round()));
        }
    });
    qt::row(ui, |ui| {
        let b = |ui: &mut Ui, text: &str| {
            ui.add_enabled(
                n > 0,
                egui::Button::new(egui::RichText::new(t(text)).color(Color32::WHITE)).min_size(egui::vec2(76.0, qt::ROW_H)),
            )
        };
        let (prev, play, next) = (b(ui, "Previous"), b(ui, if film.playing { "Pause" } else { "Play" }), b(ui, "Next"));
        f.notes.extend([("film_prev", prev.rect), ("film_play", play.rect), ("film_next", next.rect)]);
        if prev.clicked() || next.clicked() {
            film.playing = false;
            film.step(if next.clicked() { 1 } else { -1 }, time);
        }
        if play.clicked() {
            film.playing = !film.playing;
            film.since = time;
        }
        prev.on_hover_text(t("Left arrow"));
        play.on_hover_text(t("Space bar"));
        next.on_hover_text(t("Right arrow"));
    });
    let here = film.marked.get(film.at).copied().unwrap_or(false);
    let r = wide(ui, if here { "Keep This Frame (X)" } else { "Discard This Frame (X)" }, here);
    f.notes.push(("film_mark", r.rect));
    if r.clicked() {
        film.mark(time);
    }
    ui.add_space(6.0);
    ui.add_enabled_ui(marked > 0, |ui| {
        if let Some(window) = window {
            let r = wide(ui, "Leave Them Out in Stacking", false);
            f.notes.push(("film_untick", r.rect));
            if r.clicked() {
                let names = film.marked_names();
                film.status = t("Left out in the Stacking window: %1").replace("%1", &names.len().to_string());
                ctx.data_mut(|d| d.insert_temp(answer_key(window), names));
            }
        } else {
            let r = wide(ui, "Move the Discarded Frames", false).on_hover_text(
                t("Moves them to the subfolder %1 of their folder, where no step reads them. Nothing is deleted.").replace("%1", DISCARDED),
            );
            f.notes.push(("film_move", r.rect));
            if r.clicked() {
                film.discard();
            }
        }
    });
    if window.is_none() && film.dir.join(DISCARDED).is_dir() {
        let r = wide(ui, "Bring Back the Discarded Frames", false);
        f.notes.push(("film_back", r.rect));
        if r.clicked() {
            film.bring_back();
        }
    }
    if !film.status.is_empty() {
        qt::note(ui, &film.status.clone());
    }
}

/// The name of the shown frame, for the bar above it.
pub(crate) fn title(ctx: &egui::Context, id: u64) -> Option<String> {
    let film: Arc<Mutex<Film>> = ctx.data(|d| d.get_temp(key(id)))?;
    let film = film.lock().ok()?;
    let name = film.names.get(film.at)?;
    let mark = if film.marked[film.at] { format!("  \u{d7} {}", t("discarded")) } else { String::new() };
    Some(format!("{}/{}  {name}{mark}", film.at + 1, film.names.len()))
}

/// The shown frame: its texture, the size of the file and whether its first row is the top one;
/// or the words to show in its place.
pub(crate) fn picture(ctx: &egui::Context, id: u64) -> Result<(egui::TextureHandle, [usize; 2], bool, bool), String> {
    let none = || t("No Image").to_string();
    let film: Arc<Mutex<Film>> = ctx.data(|d| d.get_temp(key(id))).ok_or_else(none)?;
    let mut film = film.lock().map_err(|_| none())?;
    let at = film.at;
    let marked = film.marked.get(at).copied().unwrap_or(false);
    let slots = film.slots.clone();
    let p = match slots.get(at).map(OnceLock::get) {
        None => return Err(none()),
        Some(None) => return Err(t("Loading...").to_string()),
        Some(Some(Err(e))) => return Err(e.clone()),
        Some(Some(Ok(p))) => p,
    };
    if film.texture.as_ref().is_none_or(|(i, _)| *i != at) {
        let image = p.color_image();
        match &mut film.texture {
            Some((i, tex)) => {
                tex.set(image, egui::TextureOptions::LINEAR);
                *i = at;
            }
            none => *none = Some((at, ctx.load_texture(format!("blink.film.{id}"), image, egui::TextureOptions::LINEAR))),
        }
    }
    let tex = film.texture.as_ref().map(|x| x.1.clone()).ok_or_else(none)?;
    Ok((tex, p.full, p.top_down, marked))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-film-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..4 {
            let data = (0..600).map(|k| 0.1 + 0.05 * i as f32 + (k % 7) as f32 * 0.001).collect();
            let img = astrot_core::Image::from_planar(30, 20, 1, data).unwrap();
            astrot_fits::write_image(dir.join(format!("l_{i}.fit")), &img, astrot_core::SampleFormat::F32).unwrap();
        }
        dir
    }

    fn wait(film: &Film) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while film.loaded() < film.names.len() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn the_frames_share_the_stretch_of_the_first() {
        let dir = folder("stretch");
        let film = Film::open(dir.clone(), "", &egui::Context::default());
        wait(&film);
        let mean = |i: usize| {
            let p = film.slots[i].get().unwrap().as_ref().unwrap();
            assert_eq!(p.full, [30, 20]);
            p.bytes.iter().map(|v| f64::from(*v)).sum::<f64>() / p.bytes.len() as f64
        };
        assert!(mean(1) > mean(0) + 5.0, "a brighter sky shows: {} {}", mean(0), mean(1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_marked_frames_leave_the_folder_and_come_back() {
        let dir = folder("move");
        let mut film = Film::open(dir.clone(), "", &egui::Context::default());
        wait(&film);
        film.go(1, 0.0);
        film.mark(0.0);
        assert_eq!(film.at, 2, "a mark goes on to the next frame");
        assert_eq!(film.marked_names(), ["l_1.fit"]);
        film.discard();
        assert_eq!(film.names, ["l_0.fit", "l_2.fit", "l_3.fit"]);
        assert!(dir.join(DISCARDED).join("l_1.fit").is_file() && !dir.join("l_1.fit").exists());
        film.bring_back();
        assert!(film.stale() && dir.join("l_1.fit").is_file() && !dir.join(DISCARDED).exists());
        // the frames of a sequence stay where they are
        std::fs::write(dir.join("l_.seq"), "").unwrap();
        let mut film = Film::open(dir.clone(), "", &egui::Context::default());
        film.mark(0.0);
        film.discard();
        assert!(dir.join("l_0.fit").is_file() && !film.status.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
