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

//! The Export Animation window: a list of frames (open images or image files, in the order of
//! the list) drawn with one stretch, the one of the first frame, brought to one size and written
//! as an animated GIF, APNG or WebP. The frames are prepared in the background whenever the list
//! or the stretch changes, and play in the window before they are written.

use crate::qt::QuietScroll;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Color32, Rect, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, ViewTex};
use crate::qt;
use crate::session::LogLevel;
use crate::state::WindowKind;
use astrot_io::anim::{AnimFormat, AnimOptions};
use astrot_stretch::display::{DisplayMode, DisplayOptions};

/// What the Export Animation window holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimForm {
    /// 0 the open images, 1 image files.
    pub source: usize,
    /// The open images in the order of the animation, and whether each one is a frame.
    pub docs: Vec<(u64, bool)>,
    /// The image files in the order of the animation.
    pub files: Vec<String>,
    /// The row of the list the Up, Down and Remove buttons act on.
    pub row: Option<usize>,
    /// 0 Linear, 1 AutoStretch.
    pub stretch: usize,
    /// The longest side of the frames in pixels; 0 keeps the size of the first frame.
    pub max_side: u32,
    /// Frames shown per second.
    pub fps: f64,
    /// Play again from the start after the last frame.
    pub repeat: bool,
    /// 0 GIF, 1 APNG, 2 WebP.
    pub format: usize,
    /// The preview plays.
    pub playing: bool,
    /// The file to write when no dialog of the system asks it (the control channel and the tests).
    pub out: String,
}

impl Default for AnimForm {
    fn default() -> Self {
        Self {
            source: 0,
            docs: Vec::new(),
            files: Vec::new(),
            row: None,
            stretch: 1,
            max_side: 1024,
            fps: 10.0,
            repeat: true,
            format: 0,
            playing: true,
            out: String::new(),
        }
    }
}

const SOURCES: [&str; 2] = ["Open images", "Image files"];
const STRETCHES: [&str; 2] = ["Linear", "AutoStretch"];
const FORMATS: [&str; 3] = ["GIF", "APNG", "WebP"];
const CANCELLED: &str = "Cancelled.";

fn format_of(i: usize) -> AnimFormat {
    match i {
        1 => AnimFormat::Apng,
        2 => AnimFormat::Webp,
        _ => AnimFormat::Gif,
    }
}

/// A translated line with its `%1`, `%2`... filled in.
fn fill(text: &str, args: &[String]) -> String {
    let mut s = crate::l10n::t(text).to_string();
    for (i, a) in args.iter().enumerate().rev() {
        s = s.replace(&format!("%{}", i + 1), a);
    }
    s
}

/// One frame to prepare: an open image or a file.
enum Source {
    Image(String, Arc<astrot_core::Image>),
    File(String),
}

impl Source {
    fn name(&self) -> String {
        match self {
            Self::Image(name, _) => name.clone(),
            Self::File(path) => file_name(path),
        }
    }
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// The frames ready to play and to write.
#[derive(Debug, Clone)]
pub(crate) struct Prepared {
    key: String,
    width: usize,
    height: usize,
    frames: Arc<Vec<Vec<u8>>>,
    names: Vec<String>,
    /// Some frames had another shape than the first one and were brought to its size.
    resized: bool,
}

enum Done {
    Prepared(Result<Prepared, String>),
    Written(Result<String, String>),
}

/// The work of the window running in the background.
pub(crate) struct AnimJob {
    rx: Receiver<Done>,
    cancel: Arc<AtomicBool>,
    /// The frames being prepared (`None` while a file is written).
    key: Option<String>,
}

impl std::fmt::Debug for AnimJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnimJob").field("key", &self.key).finish()
    }
}

/// The state of the window outside its form: the frames, the job and the line of status.
#[derive(Debug, Default)]
pub(crate) struct AnimRun {
    prepared: Option<Prepared>,
    job: Option<AnimJob>,
    /// The last line of status, untranslated, with its arguments, and whether it is an error.
    status: Option<(String, Vec<String>, bool)>,
    /// The frames that could not be prepared, not tried again until something changes.
    failed: Option<String>,
}

impl AnimRun {
    /// Frames are being prepared or written.
    pub(crate) fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Asks the job to end: the frames left are not read, a file not written yet is not made.
    pub(crate) fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// The frames read, drawn with the stretch of the first one and brought to its size, at most
/// `max_side` pixels on the longest side.
fn prepare(sources: Vec<Source>, key: String, stretch: usize, max_side: u32, cancel: &AtomicBool) -> Result<Prepared, String> {
    let n = sources.len();
    let mut frames = Vec::with_capacity(n);
    let mut names = Vec::with_capacity(n);
    let mut tables: Option<Vec<Vec<u8>>> = None;
    let mut size: Option<(usize, usize)> = None;
    let mut resized = false;
    let mode = if stretch == 1 { DisplayMode::AutoStretch } else { DisplayMode::Linear };
    let opt = DisplayOptions { mode, max_width: 0, max_height: 0, ..Default::default() };
    for (i, src) in sources.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        astrot_core::live::progress("Preparing frames", i as f64 / n as f64);
        let name = src.name();
        let img = match src {
            Source::Image(_, img) => img,
            Source::File(path) => Arc::new(astrot_io::load(&path).map_err(|e| format!("{name}: {e}"))?),
        };
        if img.width() == 0 || img.height() == 0 {
            return Err(format!("{name}: the image is empty"));
        }
        let img = crate::viewcolor::on_screen(&img);
        // One stretch for every frame: the tables of the first one.
        let t = tables.get_or_insert_with(|| astrot_stretch::display::tables(&img, &opt));
        let drawn = astrot_stretch::display::render_with_tables(&img, &opt, Some(t));
        let (w, h) = (drawn.width, drawn.height);
        let mut rgba = drawn.rgba;
        if !img.meta.display_top_down {
            // rows stored from the bottom: the top row first, as the viewer shows it
            let row = w * 4;
            let mut flipped = vec![0u8; rgba.len()];
            crate::parx::chunks_mut_enum(&mut flipped[..], row, |y, out| {
                let src = (h - 1 - y) * row;
                out.copy_from_slice(&rgba[src..src + row]);
            });
            rgba = flipped;
        }
        let (tw, th) = *size.get_or_insert_with(|| {
            let long = w.max(h) as f64;
            let k = if max_side > 0 && long > f64::from(max_side) { f64::from(max_side) / long } else { 1.0 };
            (((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1))
        });
        // another shape than the first frame: it is stretched to its size
        if i > 0 && (w as f64 / h as f64 - tw as f64 / th as f64).abs() > 0.01 {
            resized = true;
        }
        frames.push(astrot_io::anim::resize_rgba(&rgba, w, h, tw, th));
        names.push(name);
    }
    astrot_core::live::progress("Preparing frames", 1.0);
    let (width, height) = size.ok_or("There are no frames.")?;
    Ok(Prepared { key, width, height, frames: Arc::new(frames), names, resized })
}

impl AstroTApp {
    pub(crate) fn open_anim_export(&mut self) {
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::AnimExport(_))).map(|w| w.id) {
            self.state.activate(existing);
            return;
        }
        let docs = self.session.docs.iter().map(|d| (d.id, true)).collect();
        let form = AnimForm { docs, ..AnimForm::default() };
        self.state.add_window("Export Animation", WindowKind::AnimExport(Box::new(form)), [1000.0, 660.0]);
    }

    /// The key of the frames of `f`: what they are made of, at which revision, with which stretch
    /// and size.
    fn anim_key(&self, f: &AnimForm) -> String {
        let mut key = format!("{}:{}:{}:", f.source, f.stretch, f.max_side);
        if f.source == 0 {
            for (id, on) in &f.docs {
                if let Some(d) = self.session.doc(*id).filter(|_| *on) {
                    key.push_str(&format!("{id}.{},", d.revision));
                }
            }
        } else {
            for p in &f.files {
                key.push_str(p);
                key.push('|');
            }
        }
        key
    }

    fn anim_sources(&self, f: &AnimForm) -> Vec<Source> {
        if f.source == 0 {
            f.docs
                .iter()
                .filter(|(_, on)| *on)
                .filter_map(|(id, _)| self.session.doc(*id))
                .map(|d| Source::Image(d.title.trim_end_matches('*').to_string(), Arc::new(d.image.clone())))
                .collect()
        } else {
            f.files.iter().map(|p| Source::File(p.clone())).collect()
        }
    }

    fn anim_status(&mut self, text: &str, args: Vec<String>, error: bool) {
        self.anim.status = Some((text.to_string(), args, error));
    }

    /// Starts preparing the frames of `f`, on the worker thread on the desktop, here otherwise.
    fn anim_prepare(&mut self, ctx: &egui::Context, f: &AnimForm) {
        let key = self.anim_key(f);
        let sources = self.anim_sources(f);
        if sources.is_empty() {
            self.anim.prepared = None;
            self.anim.status = None;
            return;
        }
        let (stretch, max_side) = (f.stretch, f.max_side);
        let cancel = Arc::new(AtomicBool::new(false));
        if !self.background_jobs {
            let done = prepare(sources, key.clone(), stretch, max_side, &cancel);
            self.anim_finish(Some(key), Done::Prepared(done));
            return;
        }
        let (tx, rx) = channel();
        let repaint = ctx.clone();
        let flag = cancel.clone();
        let k = key.clone();
        let spawned = std::thread::Builder::new().name("astrot-anim".into()).spawn(move || {
            let done = prepare(sources, k, stretch, max_side, &flag);
            let _ = tx.send(Done::Prepared(done));
            repaint.request_repaint();
        });
        match spawned {
            Ok(_) => {
                self.anim.job = Some(AnimJob { rx, cancel, key: Some(key) });
                self.anim_status("Preparing frames...", Vec::new(), false);
            }
            Err(e) => self.anim_status("The worker thread could not start: %1", vec![e.to_string()], true),
        }
    }

    /// Writes the prepared frames to `path` (with the extension of `format` when it has none).
    fn anim_write(&mut self, ctx: &egui::Context, path: String, format: AnimFormat, opt: AnimOptions) {
        let Some(p) = self.anim.prepared.clone() else { return };
        let path = astrot_core::paths::with_default_extension(path, format.extension()).to_string_lossy().into_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let job = move || {
            astrot_core::live::progress("Writing the animation", 0.5);
            let bytes = astrot_io::anim::encode_animation(format, p.width, p.height, &p.frames, opt).map_err(|e| e.to_string())?;
            if flag.load(Ordering::Relaxed) {
                return Err(CANCELLED.to_string());
            }
            astrot_core::atomic::write_atomic(std::path::Path::new(&path), &bytes).map(|()| path).map_err(|e| e.to_string())
        };
        if !self.background_jobs {
            let done = job();
            self.anim_finish(None, Done::Written(done));
            return;
        }
        self.show_console_temporarily(2.0);
        let (tx, rx) = channel();
        let repaint = ctx.clone();
        let spawned = std::thread::Builder::new().name("astrot-anim".into()).spawn(move || {
            let _ = tx.send(Done::Written(job()));
            repaint.request_repaint();
        });
        match spawned {
            Ok(_) => {
                self.anim.job = Some(AnimJob { rx, cancel, key: None });
                self.anim_status("Writing the animation...", Vec::new(), false);
            }
            Err(e) => self.anim_status("The worker thread could not start: %1", vec![e.to_string()], true),
        }
    }

    /// The end of a job: the frames, the file written or the error.
    fn anim_finish(&mut self, key: Option<String>, done: Done) {
        self.live_progress = None;
        match done {
            Done::Prepared(Ok(p)) => {
                self.anim.failed = None;
                let args = vec![p.frames.len().to_string(), p.width.to_string(), p.height.to_string()];
                self.anim_status("%1 frames of %2 x %3 pixels.", args, false);
                self.anim.prepared = Some(p);
            }
            Done::Prepared(Err(e)) if e == CANCELLED => {}
            Done::Prepared(Err(e)) => {
                self.anim.failed = key;
                self.session.log(LogLevel::Error, format!("Export Animation: {e}"));
                self.anim_status("The frames could not be prepared: %1", vec![e], true);
            }
            Done::Written(Ok(path)) => {
                self.session.log(LogLevel::Info, format!("Export Animation: saved '{path}'"));
                self.anim_status("Saved %1", vec![path], false);
            }
            Done::Written(Err(e)) if e == CANCELLED => {}
            Done::Written(Err(e)) => {
                self.session.log(LogLevel::Error, format!("Export Animation: {e}"));
                self.anim_status("The animation could not be written: %1", vec![e], true);
            }
        }
    }

    /// The job of the window, polled at every frame.
    pub(crate) fn pump_anim(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.anim.job else { return };
        match job.rx.try_recv() {
            Ok(done) => {
                let key = job.key.clone();
                self.anim.job = None;
                self.anim_finish(key, done);
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Err(TryRecvError::Disconnected) => {
                self.anim.job = None;
                self.live_progress = None;
                self.anim_status("The tool stopped without a result.", Vec::new(), true);
            }
        }
    }

    /// The Save dialog, then the file is written.
    fn anim_export(&mut self, ctx: &egui::Context, f: &AnimForm) {
        let format = format_of(f.format);
        let opt = AnimOptions { delay_ms: (1000.0 / f.fps.clamp(1.0, 50.0)).round() as u32, repeat: f.repeat };
        if !self.native_dialogs || !f.out.is_empty() {
            if f.out.is_empty() {
                self.anim_status("Choose the file to write.", Vec::new(), true);
            } else {
                self.anim_write(ctx, f.out.clone(), format, opt);
            }
            return;
        }
        if self.file_sheet.is_some() {
            return;
        }
        let name = format!("animation.{}", format.extension());
        let ctx = ctx.clone();
        let shown = crate::filedlg::save_as_format(crate::l10n::t("Export Animation"), &name, FORMATS[f.format.min(2)], format.extension());
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                if let Some(path) = chosen.into_iter().next() {
                    app.anim_write(&ctx, path, format, opt);
                }
            }),
        );
    }

    /// The Open dialog of the system; the files picked join the end of the list in the order of
    /// their names.
    fn anim_add_files(&mut self, id: u64) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let shown = crate::filedlg::run(crate::state::BrowserMode::Open, crate::l10n::t("Add Files..."), "", "");
        self.file_dialog(
            shown,
            Box::new(move |app, mut chosen| {
                chosen.sort_by(|a, b| natural_cmp(a, b));
                if let Some(WindowKind::AnimExport(f)) = app.state.window_mut(id).map(|w| &mut w.kind) {
                    f.files.extend(chosen);
                }
            }),
        );
    }

    pub(crate) fn anim_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::AnimExport(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        qt::style(ui);
        let ctx = ui.ctx().clone();
        // The open images follow the workspace: a closed one leaves, a new one joins at the end.
        f.docs.retain(|(d, _)| self.session.doc(*d).is_some());
        for d in &self.session.docs {
            if !f.docs.iter().any(|(i, _)| *i == d.id) {
                f.docs.push((d.id, true));
            }
        }
        let titles: Vec<String> = f
            .docs
            .iter()
            .map(|(d, _)| self.session.doc(*d).map(|d| d.title.trim_end_matches('*').to_string()).unwrap_or_default())
            .collect();
        let rows = if f.source == 0 { f.docs.len() } else { f.files.len() };
        if f.row.is_some_and(|r| r >= rows) {
            f.row = None;
        }
        let key = self.anim_key(&f);
        let ready = self.anim.prepared.as_ref().is_some_and(|p| p.key == key) && self.anim.job.is_none();
        let h = ui.available_height();
        let mut canvas = Rect::NOTHING;
        let (mut export, mut add_files) = (false, false);
        let mut rects: Vec<(&str, Rect)> = Vec::new();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(270.0 + qt::column_extra(ui));
                ui.set_min_height(h);
                let pick = |ui: &mut egui::Ui, label: &str, key: &str, names: &[&str], value: &mut usize| {
                    qt::row(ui, |ui| qt::label(ui, label));
                    let opts: Vec<(String, String)> = names.iter().enumerate().map(|(i, n)| (i.to_string(), n.to_string())).collect();
                    let mut s = value.to_string();
                    if qt::combo(ui, ("anim", id, key), &mut s, &opts, 260.0) {
                        *value = s.parse().unwrap_or(0);
                    }
                };
                pick(ui, "Frames:", "source", &SOURCES, &mut f.source);
                // The frames in the order of the animation.
                let list_h = (h - 500.0).clamp(96.0, 280.0);
                egui::Frame::NONE.fill(Color32::from_rgb(30, 30, 30)).stroke(egui::Stroke::new(1.0, Color32::from_gray(70))).show(
                    ui,
                    |ui| {
                        ui.set_width(258.0);
                        egui::ScrollArea::vertical().id_salt(("anim.list", id)).max_height(list_h).min_scrolled_height(list_h).aside(
                            ui,
                            |ui| {
                                ui.set_width(250.0);
                                if f.source == 0 {
                                    if f.docs.is_empty() {
                                        ui.label(crate::l10n::t("Open the images of the animation first."));
                                    }
                                    for (i, (_, on)) in f.docs.iter_mut().enumerate() {
                                        ui.horizontal(|ui| {
                                            qt::check(ui, on, "")
                                                .on_hover_text(crate::l10n::t("Without its tick the frame is left out of the animation"));
                                            if qt::name_row(ui, f.row == Some(i), &titles[i], None, 216.0).clicked() {
                                                f.row = Some(i);
                                            }
                                        });
                                    }
                                } else {
                                    if f.files.is_empty() {
                                        ui.label(crate::l10n::t("Add the image files of the animation."));
                                    }
                                    for (i, p) in f.files.iter().enumerate() {
                                        if qt::name_row(ui, f.row == Some(i), &file_name(p), None, 246.0).clicked() {
                                            f.row = Some(i);
                                        }
                                    }
                                }
                            },
                        );
                    },
                );
                let small = |ui: &mut egui::Ui, t: &str, on: bool| {
                    ui.add_enabled(
                        on,
                        egui::Button::new(egui::RichText::new(crate::l10n::t(t)).color(Color32::WHITE))
                            .min_size(egui::vec2(60.0, qt::ROW_H)),
                    )
                };
                let r = f.row;
                qt::row(ui, |ui| {
                    if small(ui, "Up", r.is_some_and(|r| r > 0)).clicked()
                        && let Some(r) = r
                    {
                        if f.source == 0 {
                            f.docs.swap(r, r - 1);
                        } else {
                            f.files.swap(r, r - 1);
                        }
                        f.row = Some(r - 1);
                    }
                    if small(ui, "Down", r.is_some_and(|r| r + 1 < rows)).clicked()
                        && let Some(r) = r
                    {
                        if f.source == 0 {
                            f.docs.swap(r, r + 1);
                        } else {
                            f.files.swap(r, r + 1);
                        }
                        f.row = Some(r + 1);
                    }
                    if f.source == 1
                        && small(ui, "Remove", r.is_some()).clicked()
                        && let Some(r) = r
                    {
                        f.files.remove(r);
                        f.row = None;
                    }
                });
                if f.source == 1 {
                    qt::row(ui, |ui| {
                        if small(ui, "Add Files...", self.native_dialogs).clicked() {
                            add_files = true;
                        }
                        if small(ui, "Clear", !f.files.is_empty()).clicked() {
                            f.files.clear();
                            f.row = None;
                        }
                    });
                }
                ui.add_space(qt::SPACING);
                pick(ui, "Stretch:", "stretch", &STRETCHES, &mut f.stretch);
                qt::row(ui, |ui| qt::label(ui, "Longest side (px, 0 = original):"));
                let mut side = f64::from(f.max_side);
                if qt::spin(ui, &mut side, 0.0, 8192.0, 0, 64.0, 260.0).changed() {
                    f.max_side = side.round().clamp(0.0, 8192.0) as u32;
                }
                qt::row(ui, |ui| qt::label(ui, "Frames per second:"));
                qt::spin(ui, &mut f.fps, 1.0, 50.0, 0, 1.0, 260.0);
                qt::check(ui, &mut f.repeat, "Loop");
                pick(ui, "Format:", "format", &FORMATS, &mut f.format);
                ui.add_space(qt::SPACING);
                qt::row(ui, |ui| {
                    let play = small(ui, if f.playing { "Pause" } else { "Play" }, true);
                    rects.push(("play", play.rect));
                    if play.clicked() {
                        f.playing = !f.playing;
                    }
                    let r = ui.add_enabled(
                        ready,
                        egui::Button::new(egui::RichText::new(crate::l10n::t("Export...")).color(Color32::WHITE))
                            .fill(qt::HIGHLIGHT)
                            .min_size(egui::vec2(120.0, qt::ROW_H)),
                    );
                    rects.push(("export", r.rect));
                    if r.clicked() {
                        export = true;
                    }
                });
                if let Some((text, args, error)) = &self.anim.status {
                    ui.label(egui::RichText::new(fill(text, args)).color(if *error { qt::HIGHLIGHT } else { Color32::WHITE }));
                }
                if self.anim.prepared.as_ref().is_some_and(|p| p.resized && p.key == key) {
                    ui.label(
                        egui::RichText::new(crate::l10n::t("Frames of another shape are stretched to the size of the first one."))
                            .color(qt::HIGHLIGHT),
                    );
                }
            });
            let size = ui.available_size().max(egui::vec2(220.0, 160.0));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            canvas = rect;
        });
        for (name, r) in rects {
            self.note_rect(&format!("window.{id}.{name}"), r);
        }
        // The frames follow the list and the stretch: what changed is prepared again.
        let key = self.anim_key(&f);
        let stale = self.anim.prepared.as_ref().is_none_or(|p| p.key != key);
        match &self.anim.job {
            Some(job) if job.key.as_ref().is_some_and(|k| *k != key) => job.cancel.store(true, Ordering::Relaxed),
            Some(_) => {}
            None if stale && self.anim.failed.as_ref() != Some(&key) => self.anim_prepare(&ctx, &f),
            None => {}
        }
        self.anim_canvas(ui, id, canvas, &f);
        if add_files {
            self.anim_add_files(id);
        }
        if export && ready {
            self.anim_export(&ctx, &f);
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::AnimExport(f);
        }
    }

    fn anim_canvas(&mut self, ui: &mut egui::Ui, id: u64, rect: Rect, f: &AnimForm) {
        self.note_rect(&format!("window.{id}.canvas"), rect);
        ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(26, 26, 26));
        let Some(p) = self.anim.prepared.clone() else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                crate::l10n::t("The frames show here."),
                egui::FontId::proportional(crate::theme::TEXT),
                Color32::WHITE,
            );
            return;
        };
        let n = p.frames.len();
        let idx = if f.playing && n > 1 {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(15));
            let shown = (ui.input(|i| i.time) * f.fps.clamp(1.0, 50.0)) as usize;
            if f.repeat { shown % n } else { shown.min(n - 1) }
        } else {
            f.row.filter(|r| *r < n).unwrap_or(0)
        };
        let slot = id ^ (6u64 << 59);
        let tex_key = format!("{}#{idx}", p.key);
        if self.aux_textures.get(&slot).is_none_or(|t| t.key != tex_key) {
            let color = crate::mdi::color_image([p.width, p.height], &p.frames[idx]);
            let tex = ui.ctx().load_texture(format!("anim-{id}"), color, egui::TextureOptions::LINEAR);
            self.aux_textures.insert(slot, ViewTex { key: tex_key, tex, image_size: [p.width, p.height], layers: None });
        }
        let Some(t) = self.aux_textures.get(&slot) else { return };
        let size = Vec2::new(p.width as f32, p.height as f32);
        let z = (rect.width() / size.x).min(rect.height() / size.y).min(1.0);
        let shown = Rect::from_center_size(rect.center(), size * z);
        let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        let painter = ui.painter().with_clip_rect(rect);
        painter.image(t.tex.id(), shown, uv, Color32::WHITE);
        let text = format!("{} / {}: {}", idx + 1, n, p.names.get(idx).map_or("", String::as_str));
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(crate::theme::TEXT), Color32::WHITE);
        let bg = egui::Align2::LEFT_TOP.anchor_size(rect.left_top() + Vec2::splat(8.0), galley.size()).expand(4.0);
        painter.rect_filled(bg, 3.0, Color32::from_black_alpha(170));
        painter.galley(bg.min + Vec2::splat(4.0), galley, Color32::WHITE);
    }
}

/// Names in the order a person reads them: the numbers inside compare by value (frame_9 before
/// frame_10).
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    let digits = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        let mut s = String::new();
        while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
            s.push(c);
            it.next();
        }
        s
    };
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Equal,
            (None, Some(_)) => return Less,
            (Some(_), None) => return Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let (m, n) = (digits(&mut x), digits(&mut y));
                let (mt, nt) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let o = mt.len().cmp(&nt.len()).then_with(|| mt.cmp(nt)).then_with(|| m.len().cmp(&n.len()));
                if o != Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use super::*;

    #[test]
    fn names_sort_by_the_value_of_their_numbers() {
        let mut v = vec!["f_10.fits", "f_9.fits", "F_1.fits", "f_100.fits", "f_09.fits"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["F_1.fits", "f_9.fits", "f_09.fits", "f_10.fits", "f_100.fits"]);
    }

    #[test]
    fn frames_share_the_stretch_of_the_first_and_its_size() {
        // a dark and a bright frame: with one stretch the second stays brighter
        let dark = astrot_core::Image::from_planar(40, 20, 1, (0..800).map(|i| 0.10 + 0.001 * (i % 13) as f32).collect()).unwrap();
        let bright = astrot_core::Image::from_planar(20, 10, 1, (0..200).map(|i| 0.30 + 0.001 * (i % 13) as f32).collect()).unwrap();
        let src = vec![Source::Image("a".into(), Arc::new(dark)), Source::Image("b".into(), Arc::new(bright))];
        let p = prepare(src, "k".into(), 1, 20, &AtomicBool::new(false)).unwrap();
        assert_eq!((p.width, p.height), (20, 10));
        assert_eq!(p.frames.len(), 2);
        assert!(p.frames.iter().all(|f| f.len() == 20 * 10 * 4));
        let mean = |f: &Vec<u8>| f.as_chunks::<4>().0.iter().map(|px| u32::from(px[0])).sum::<u32>() / 200;
        assert!(mean(&p.frames[1]) > mean(&p.frames[0]) + 50, "{} {}", mean(&p.frames[0]), mean(&p.frames[1]));
        // the same shape: no note about the size
        assert!(!p.resized);
        assert!(prepare(Vec::new(), "k".into(), 1, 0, &AtomicBool::new(false)).is_err());
    }

    #[test]
    fn the_window_prepares_and_writes_an_animation() {
        let mut app = AstroTApp::new();
        for k in 0..3 {
            let data = (0..32 * 16 * 3).map(|i| 0.1 + 0.01 * ((i + k * 5) % 17) as f32).collect();
            app.session.add_image(format!("frame{k}"), astrot_core::Image::from_planar(32, 16, 3, data).unwrap(), None);
        }
        app.open_anim_export();
        let id = app.state.windows.iter().find(|w| matches!(w.kind, WindowKind::AnimExport(_))).unwrap().id;
        let ctx = egui::Context::default();
        let Some(WindowKind::AnimExport(mut f)) = app.state.window(id).map(|w| w.kind.clone()) else { panic!("no window") };
        // the second image is left out
        f.docs[1].1 = false;
        app.anim_prepare(&ctx, &f);
        let p = app.anim.prepared.clone().unwrap();
        assert_eq!((p.frames.len(), p.width, p.height), (2, 32, 16));
        assert_eq!(p.names, vec!["frame0".to_string(), "frame2".to_string()]);
        let dir = std::env::temp_dir().join(format!("astrot_anim_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("a").to_string_lossy().into_owned();
        app.anim_write(&ctx, out.clone(), AnimFormat::Gif, AnimOptions { delay_ms: 100, repeat: true });
        let bytes = std::fs::read(format!("{out}.gif")).unwrap();
        assert!(bytes.starts_with(b"GIF89a"));
        assert!(matches!(&app.anim.status, Some((t, _, false)) if t == "Saved %1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
