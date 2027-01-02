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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::path::{Path, PathBuf};

use astrot_core::{Error, Image, Result, Samples};
use astrot_engine::{Engine, Outcome};
use serde::Serialize;
use serde_json::Value;

use crate::states::State;

/// Undo depth per document: full-image snapshots, bounded per document.
pub const UNDO_DEPTH: usize = 10;

/// Console severity, with the reference's colours (`MainWindow::log`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LogLevel {
    Info,
    Success,
    Warning,
    Error,
    Action,
}

/// A copy of every line of the log for the console window that opens with the application.
type LogEcho = Box<dyn Fn(LogLevel, &str, &str) + Send + Sync>;
static LOG_ECHO: std::sync::OnceLock<LogEcho> = std::sync::OnceLock::new();

/// Sends every line of the log (level, `HH:MM:SS`, text) to `echo` as well, once for the run.
pub fn set_log_echo(echo: impl Fn(LogLevel, &str, &str) + Send + Sync + 'static) {
    let _ = LOG_ECHO.set(Box::new(echo));
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogLine {
    pub level: LogLevel,
    pub text: String,
    /// Local time of the line, `HH:mm:ss` (the grey prefix of the reference's console).
    pub stamp: String,
}

/// A command applied to a document, between [`Session::prepare_apply`] and
/// [`Session::finish_apply`]; [`ApplyJob::run`] is the part that may run on another thread.
#[derive(Debug, Clone)]
pub struct ApplyJob {
    pub doc: u64,
    pub canon: String,
    pub params: Value,
    /// The title of the new view the result opens in, the document left as it was (the reference
    /// `StarNetDialog`); `None` changes the document.
    pub new_view: Option<String>,
    /// Whether the mask of the image limits the result: for the windows and the menus. A command
    /// line, typed or of a script, says so itself with `-mask`.
    pub masked: bool,
    before_mask: Option<Samples>,
}

/// A command line ready for the worker thread (the engine is loaded when it works on an image).
#[derive(Debug, Clone)]
pub struct LineWork {
    doc: Option<u64>,
    canon: String,
    params: Value,
    apply: Option<ApplyJob>,
    note: Option<String>,
}

impl LineWork {
    /// The result replaces the image it was made from, as every line of a script does, instead of
    /// opening a view of its own: the next line works on it.
    pub fn in_place(&mut self) {
        if let Some(job) = self.apply.as_mut() {
            job.new_view = None;
        }
    }

    /// Runs the command on `engine`.
    pub fn run(&self, engine: &mut Engine) -> Result<Outcome> {
        engine.exec_json(&self.canon, &self.params)
    }
}

/// How a command line starts: done already (it needed the documents of the session), or work for
/// the worker thread.
#[derive(Debug)]
pub enum LineStart {
    Done(Option<u64>, Outcome),
    Work(LineWork),
}

impl ApplyJob {
    /// The job of a step of the history: on the image itself, under the mask only as it was.
    pub(crate) fn into_step(mut self, kind: StepKind) -> Self {
        self.new_view = None;
        self.masked = kind == StepKind::Tool;
        self
    }

    /// Runs the command on `engine` (loaded by `prepare_apply`).
    pub fn run(engine: &mut Engine, job: &ApplyJob) -> Result<Outcome> {
        engine.exec_json(&job.canon, &job.params)
    }
}

/// What the interface reads from the engine while a worker thread holds it: the working folder,
/// the save settings, the preferences and the overlays of the views.
fn engine_view(e: &Engine) -> Engine {
    let mut v = Engine::new();
    v.cwd = e.cwd.clone();
    v.fits_ext = e.fits_ext.clone();
    v.save_format = e.save_format;
    v.threads = e.threads;
    v.prefs = e.prefs.clone();
    v.online = e.online;
    v.disto = e.disto;
    v.mask_visible = e.mask_visible;
    v.annotations = e.annotations.clone();
    v.stars = e.stars.clone();
    v.sequence = e.sequence.clone();
    v
}

/// `MainWindow::log`: the progress and status lines of a running tool replace the line
/// before them instead of piling up, unless they report a result.
pub fn is_transient(level: LogLevel, text: &str) -> bool {
    if matches!(level, LogLevel::Success | LogLevel::Action) {
        return false;
    }
    let low = text.to_lowercase();
    for keep in ["result:", "complete", "successful", "saved tiff", "apertura", "avvio", "loading result"] {
        if low.contains(keep) {
            return false;
        }
    }
    const MARKS: [&str; 18] = [
        "progress:",
        "chunk ",
        "%",
        "debug:",
        "info:",
        "shape=",
        "patch size",
        "mode=",
        "input:",
        "prepared:",
        "before sharpen:",
        "after sharpen:",
        "tiles...",
        "inference finished",
        " - ",
        "providers :",
        "used providers :",
        "model enforces",
    ];
    MARKS.iter().any(|m| low.contains(m)) || has_fraction(&low)
}

/// `\d+\s*/\s*\d+`: a counter such as `3/12` or `3 / 12`.
fn has_fraction(text: &str) -> bool {
    let b = text.as_bytes();
    b.iter().enumerate().filter(|(_, c)| **c == b'/').any(|(i, _)| {
        let before = b[..i].iter().rev().find(|c| **c != b' ');
        let after = b[i + 1..].iter().find(|c| **c != b' ');
        matches!((before, after), (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit())
    })
}

/// The memory the undo steps of one image may hold: a quarter of the memory of the machine, at
/// least 1 GiB (4 GiB when the machine does not tell its memory).
pub(crate) fn undo_budget() -> u64 {
    static BUDGET: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BUDGET.get_or_init(|| astrot_core::host::total_memory_bytes().map_or(4 << 30, |total| (total / 4).max(1 << 30)))
}

/// The free memory left to the system and to the other programs: an eighth of the memory of the
/// machine, from 1 to 4 GiB.
pub(crate) fn memory_reserve(total: u64) -> u64 {
    (total / 8).clamp(1 << 30, 4 << 30)
}

/// The memory the history of `d` may hold: [`undo_budget`], less when the histories of all the
/// images together would pass half of the memory of the machine.
pub(crate) fn history_room(d: &Document) -> u64 {
    let all = undo_budget().saturating_mul(2);
    undo_budget().min(all.saturating_sub(d.elsewhere))
}

/// The samples the image of `d` shows now: a state that shares them takes no memory for them.
fn shown_parts(d: &Document) -> std::collections::HashSet<usize> {
    std::iter::once(d.image.samples().id()).chain(d.mask.as_ref().map(Samples::id)).collect()
}

/// The memory the states of `d` hold beside the image: the ones Undo and Redo reach and the ones
/// set aside. Pixels shared by several states count once.
pub(crate) fn history_bytes(d: &Document) -> u64 {
    let mut seen = shown_parts(d);
    let aside = d.replaced.iter().flat_map(|r| &r.steps).chain(d.hold.iter().flat_map(|h| &h.lost));
    let parts = d.undo.iter().chain(&d.redo).chain(aside).flat_map(|s| s.state.parts()).flatten();
    parts.filter(|(id, _)| seen.insert(*id)).map(|(_, bytes)| bytes).sum()
}

/// Whether the next step takes the oldest one away: neither the memory nor the disk has room.
pub(crate) fn history_full(d: &Document) -> bool {
    d.no_disk && !d.undo.is_empty() && d.undo.len() < UNDO_DEPTH && history_bytes(d) + image_bytes(d) > history_room(d)
}

pub(crate) fn image_bytes(d: &Document) -> u64 {
    (d.image.data().len() * 4) as u64
}

/// After a change of the history: at most [`UNDO_DEPTH`] steps, and the oldest states leave the
/// memory while they hold more than [`history_room`] or the machine is short of memory. They go
/// to temporary files on the disk; when the disk has no room the oldest steps are lost. The
/// states beside the current one always stay in memory.
pub(crate) fn trim_undo(d: &mut Document) {
    // small histories free nothing that matters
    const SMALL: u64 = 256 << 20;
    let (held, room) = (history_bytes(d), history_room(d));
    let short = if held > SMALL {
        // with a disk to go to, the steps leave twice as much free and the room the next one works in
        let reserve = astrot_core::host::total_memory_bytes().map_or(0, memory_reserve);
        let reserve = if crate::states::disk_takes(image_bytes(d)) { 2 * (reserve + image_bytes(d)) } else { reserve };
        reserve.saturating_sub(crate::states::free_memory())
    } else {
        0
    };
    trim_to(d, room, short, &crate::states::disk_takes);
    if held > SMALL {
        crate::states::settle(astrot_core::host::total_memory_bytes().map_or(0, memory_reserve) + 4 * image_bytes(d));
    }
    let next = image_bytes(d);
    d.no_disk = history_bytes(d) + next > room && !crate::states::disk_takes(next);
}

/// [`trim_undo`] with the memory the states may hold, the one to give back and whether the disk
/// takes some bytes more.
fn trim_to(d: &mut Document, room: u64, mut short: u64, disk: &dyn Fn(u64) -> bool) {
    // the state an edit of the history started from stays
    let free = |d: &Document| d.hold.as_ref().is_none_or(|h| d.dropped < h.from);
    while free(d) && d.undo.len() > UNDO_DEPTH {
        d.undo.remove(0);
        d.dropped += 1;
    }
    let shown = shown_parts(d);
    let mut all = history_bytes(d);
    while short > 0 || all > room {
        let frees = |s: &Snapshot| s.state.parts().iter().flatten().any(|(id, _)| !shown.contains(id));
        let held = |s: &&Snapshot| frees(s);
        let aside = d.replaced.iter().flat_map(|r| &r.steps).chain(d.hold.iter().flat_map(|h| &h.lost)).find(held);
        let older = d.undo.iter().take(d.undo.len().saturating_sub(1)).position(frees);
        let far = d.redo.iter().take(d.redo.len().saturating_sub(1)).find(held);
        let Some(step) = aside.or(older.map(|i| &d.undo[i])).or(far) else { break };
        let bytes = step.state.bytes();
        if disk(bytes) {
            step.state.park();
            d.moved += 1;
        } else if d.replaced.take().is_some() {
            // the steps before the last change of the history go first
        } else if let Some(i) = older.filter(|_| free(d)) {
            let gone = d.hold.as_ref().map_or(i + 1, |h| (i + 1).min(h.from - d.dropped));
            d.undo.drain(..gone);
            d.dropped += gone;
            d.forgotten += gone;
        } else {
            break;
        }
        // pixels that another state still holds leave the memory with the last of them
        let left = history_bytes(d);
        short = short.saturating_sub(all.saturating_sub(left));
        all = left;
    }
}

/// A new step leaves nothing to redo; the steps hidden by an open edit of the history are set aside.
fn drop_redo(d: &mut Document) {
    let undone = std::mem::take(&mut d.redo);
    if let Some(h) = d.hold.as_mut().filter(|_| !undone.is_empty()) {
        h.lost = undone;
    }
}

/// What an edit of the history needs of its image.
#[derive(Debug, Clone, Default)]
pub struct Hold {
    /// The number of the state it started from: Undo must be able to reach it.
    pub from: usize,
    /// The later steps, when something else has changed the image meanwhile.
    pub lost: Vec<Snapshot>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub label: String,
    /// The image and its mask.
    pub state: State,
    /// The line of the history of an undone step, with its settings: Redo writes it back.
    pub entry: Option<String>,
    pub kind: StepKind,
}

impl Snapshot {
    pub fn new(label: &str, image: Image, mask: Option<Samples>, kind: StepKind) -> Self {
        Self { label: label.to_string(), state: State::new(image, mask), entry: None, kind }
    }
}

/// How a step was made, for the history to make it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StepKind {
    /// A tool: the mask of the image limits it.
    #[default]
    Tool,
    /// A line of the console: it works on the whole image.
    Line,
    /// Only the mask has changed.
    Mask,
}

/// The steps an edit of the history has replaced, kept to go back to them.
#[derive(Debug, Clone)]
pub struct Replaced {
    /// The states of before, in the order of the redo list.
    pub steps: Vec<Snapshot>,
    /// The steps that took their place.
    pub made: usize,
    /// The revision the edit left: any later change makes the old steps useless.
    pub revision: u64,
}

/// One open image.
#[derive(Debug, Clone)]
pub struct Document {
    pub id: u64,
    pub title: String,
    pub path: Option<PathBuf>,
    pub image: Image,
    /// The reference's mask belongs to its image buffer, not to whichever document was processed last.
    pub mask: Option<Samples>,
    pub undo: Vec<Snapshot>,
    pub redo: Vec<Snapshot>,
    /// Commands applied since the document was opened (canonical form), oldest first.
    pub history: Vec<String>,
    /// The steps that left the undo list, so that a state keeps its number.
    pub dropped: usize,
    pub replaced: Option<Replaced>,
    pub hold: Option<Hold>,
    /// The steps that went away for lack of memory and have not been told yet.
    pub forgotten: usize,
    /// The states that went to the disk and have not been told yet, and whether some have been.
    pub moved: usize,
    pub told_moved: bool,
    /// Whether the disk has no room for the next state that leaves the memory.
    pub no_disk: bool,
    /// The file of the project that holds the image, and its revision there.
    pub saved: Option<(u64, crate::states::Saved)>,
    /// Whether the console has told that the memory for the history is full.
    pub told_full: bool,
    /// The memory the histories of the other images hold.
    pub elsewhere: u64,
    /// Bumped on every pixel change (texture cache key).
    pub revision: u64,
    /// The revision the file on disk holds (`ImageViewer::isModified` is false there): set
    /// when the image is opened or saved, and carried along by the changes that only touch the
    /// display (a preview table).
    pub clean_revision: u64,
    /// JS `view.setPreviewLUT`: per-window 256-entry display LUT applied after the
    /// display stretch (`ImageViewer::setPreviewLUT`). Display-only: never
    /// undoable, never written to files, cleared by `clearPreviewLUT` or an image reload.
    pub preview_lut: Option<[[u8; 256]; 3]>,
    /// `view.setPreviewLUT([r, g, b])`: one table per channel over the 16-bit levels of the
    /// data, in place of the display stretch. Display-only like `preview_lut`.
    pub preview_tables: Option<std::sync::Arc<Vec<Vec<u8>>>>,
}

impl Document {
    /// The number of the state on the screen: 0 is the image as it was opened.
    pub fn current_step(&self) -> usize {
        self.dropped + self.undo.len()
    }

    /// The state `step`, among those that Undo and Redo reach; `None` is the one on the screen.
    pub fn state_at(&self, step: Option<usize>) -> Option<Shown<'_>> {
        let now = self.current_step();
        match step {
            None => Some(Shown::Now(&self.image)),
            Some(s) if s == now => Some(Shown::Now(&self.image)),
            Some(s) if s < now => self.undo.get(s.checked_sub(self.dropped)?).map(|x| Shown::Then(&x.state)),
            Some(s) => self.redo.len().checked_sub(s - now).and_then(|i| self.redo.get(i)).map(|x| Shown::Then(&x.state)),
        }
    }
}

/// The image on the screen, or a state of its history.
#[derive(Debug, Clone, Copy)]
pub enum Shown<'a> {
    Now(&'a Image),
    Then(&'a State),
}

impl Shown<'_> {
    pub fn size(&self) -> (usize, usize) {
        match self {
            Self::Now(i) => (i.width(), i.height()),
            Self::Then(s) => (s.look().size.0, s.look().size.1),
        }
    }

    pub fn top_down(&self) -> bool {
        match self {
            Self::Now(i) => i.meta.display_top_down,
            Self::Then(s) => s.look().top_down,
        }
    }

    /// The pixels, for `f`; `None` when they cannot be read back.
    pub fn with<T>(&self, f: impl FnOnce(&Image) -> T) -> Option<T> {
        match self {
            Self::Now(i) => Some(f(i)),
            Self::Then(s) => s.frame().map(|x| f(&x.image)),
        }
    }
}

/// All documents plus the engine that executes commands on them.
#[derive(Debug)]
pub struct Session {
    pub docs: Vec<Document>,
    pub engine: Engine,
    pub log: Vec<LogLine>,
    /// Monotonic counter bumped by every `log` call (the reference Console auto-open hook).
    pub log_bump: u64,
    /// The last console line is a progress line that the next progress line replaces.
    last_transient: bool,
    /// The last line of the console is a rewritten line still in progress.
    last_rewrite: bool,
    next_id: u64,
    /// The views the last Apply opened (its new view and the extra images of the command).
    pub created_docs: Vec<u64>,
    /// The WebP choices of the Save Options window: quality 0 to 100, and lossless.
    pub webp: (f32, bool),
    /// The workspace color profile, as the engine names it: what an image without one takes.
    pub default_profile: String,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn title_of(path: &Path) -> String {
    path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string())
}

/// `processed * alpha + original * (1 - alpha)` with the mask weight as alpha, in single
/// precision, on images of the same geometry; a sample the command left alone keeps its value. A
/// mono original that became a colour image counts as the same plane in each of its channels.
pub(crate) fn blend_result(processed: &mut astrot_core::Image, original: &astrot_core::Image, mask: &[f32]) {
    if processed.width() != original.width()
        || processed.height() != original.height()
        || processed.channels() != original.channels() && original.channels() != 1
        || processed.meta.display_top_down != original.meta.display_top_down
        || mask.len() != original.pixel_count()
    {
        return;
    }
    let gray = (original.channels() == 1).then(|| original.data());
    for (c, plane) in processed.planes_mut().enumerate() {
        let Some(orig) = gray.or_else(|| original.plane(c)) else { continue };
        crate::parx::each_mut_enum(plane, |i, v| {
            let (alpha, o) = (mask[i], orig[i]);
            if alpha <= 0.0 {
                *v = o;
            } else if alpha < 1.0 && v.to_bits() != o.to_bits() {
                *v = *v * alpha + o * (1.0 - alpha);
            }
        });
    }
}

/// The stars a star removal under a mask has taken away: the ones outside it are still in the image.
fn keep_under_mask(image: &mut astrot_core::Image, mask: &[f32]) {
    if image.pixel_count() != mask.len() {
        return;
    }
    for plane in image.planes_mut() {
        crate::parx::each_mut_enum(plane, |i, v| *v *= mask[i].clamp(0.0, 1.0));
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            docs: Vec::new(),
            engine: Engine::new(),
            log: Vec::new(),
            log_bump: 0,
            last_transient: false,
            last_rewrite: false,
            next_id: 1,
            created_docs: Vec::new(),
            webp: (90.0, false),
            default_profile: "sRGB".to_string(),
        }
    }

    pub fn log(&mut self, level: LogLevel, text: impl Into<String>) {
        self.log_bump += 1;
        let text = astrot_core::paths::in_line(&text.into()).into_owned();
        let transient = is_transient(level, &text);
        // The file keeps every line of the console but the progress lines that replace each
        // other.
        if !transient {
            let lv = match level {
                LogLevel::Error => astrot_core::logger::Level::Error,
                LogLevel::Warning => astrot_core::logger::Level::Warning,
                _ => astrot_core::logger::Level::Info,
            };
            astrot_core::logger::log(lv, "Console", &text);
        }
        let line = LogLine { level, text, stamp: chrono::Local::now().format("%H:%M:%S").to_string() };
        if !transient && let Some(echo) = LOG_ECHO.get() {
            echo(level, &line.stamp, &line.text);
        }
        match self.log.last_mut() {
            Some(last) if transient && self.last_transient => *last = line,
            _ => self.log.push(line),
        }
        self.last_transient = transient;
        self.last_rewrite = false;
        if self.log.len() > 2000 {
            self.log.drain(..500);
        }
    }

    /// A line a program rewrites in place (a carriage return in a terminal): it replaces the line
    /// before it when that one was rewritten too; `end` is its last state, which stays.
    pub fn log_rewrite(&mut self, text: impl Into<String>, end: bool) {
        self.log_bump += 1;
        let text = text.into();
        if end {
            astrot_core::logger::log(astrot_core::logger::Level::Info, "Console", &text);
        }
        let line = LogLine { level: LogLevel::Info, text, stamp: chrono::Local::now().format("%H:%M:%S").to_string() };
        match self.log.last_mut() {
            Some(last) if self.last_rewrite => *last = line,
            _ => self.log.push(line),
        }
        self.last_rewrite = !end;
        self.last_transient = false;
    }

    pub fn doc(&self, id: u64) -> Option<&Document> {
        self.docs.iter().find(|d| d.id == id)
    }

    pub(crate) fn doc_mut(&mut self, id: u64) -> Result<&mut Document> {
        self.docs.iter_mut().find(|d| d.id == id).ok_or_else(|| Error::param("document", format!("no document {id}")))
    }

    /// Add an in-memory image as a new document. An image with no file behind it (the result of
    /// a tool, a channel, a paste) has unsaved changes from the start: closing it, or AstroT,
    /// asks whether to keep it.
    pub fn add_image(&mut self, title: impl Into<String>, mut image: Image, path: Option<PathBuf>) -> u64 {
        if !image.meta.icc_profile.as_deref().is_some_and(|p| astrot_color::icc::describes(p, image.channels())) {
            image.meta.icc_profile = astrot_color::icc::default_bytes(&self.default_profile, image.channels());
        }
        let id = self.next_id;
        self.next_id += 1;
        let clean_revision = if path.is_some() { 1 } else { 0 };
        self.docs.push(Document {
            id,
            title: title.into(),
            path,
            image,
            mask: None,
            undo: Vec::new(),
            redo: Vec::new(),
            history: Vec::new(),
            replaced: None,
            hold: None,
            forgotten: 0,
            moved: 0,
            told_moved: false,
            no_disk: false,
            saved: None,
            told_full: false,
            elsewhere: 0,
            dropped: 0,
            revision: 1,
            clean_revision,
            preview_lut: None,
            preview_tables: None,
        });
        id
    }

    /// Open every image of a file as a document of its own (`loadImageFile`): the image
    /// HDUs of a multi-extension FITS and the images of an XISF, titled `file [name]`.
    pub fn open_all(&mut self, path: &Path) -> Result<Vec<u64>> {
        let full = self.engine.resolve(&path.to_string_lossy());
        let images = astrot_core::catch_panic("load", || astrot_io::load_all_plan(&full))?;
        Ok(self.add_opened(&full, images))
    }

    /// The documents a file's images become, whichever door opened it (`Session::open_all` for
    /// the console, the browser and the tools, `App::pump_loader` for a drag and drop or the
    /// Open dialog): one view per image, `file [name]` when the file held more than one, the file
    /// name alone otherwise, and the reference's summary line - `Opened FITS: %1 (%2 extensions)`
    /// or `Opened XISF: %1 (%2 images)` for a multi-image file
    /// and a single `Opened <file>` line otherwise. `full` is the resolved path.
    pub fn add_opened(&mut self, full: &Path, images: Vec<(Option<String>, Image)>) -> Vec<u64> {
        if images.len() <= 1 {
            let Some((_, img)) = images.into_iter().next() else { return Vec::new() };
            let id = self.add_image(title_of(full), img, Some(full.to_path_buf()));
            self.log(LogLevel::Success, format!("Opened {}", full.display()));
            return vec![id];
        }
        let n = images.len();
        let ids: Vec<u64> = images
            .into_iter()
            .map(|(name, img)| {
                let title = match name {
                    Some(name) => format!("{} [{name}]", crate::filedlg::without_extension(&title_of(full))),
                    None => title_of(full),
                };
                self.add_image(title, img, Some(full.to_path_buf()))
            })
            .collect();
        let is_xisf = full.extension().is_some_and(|e| e.eq_ignore_ascii_case("xisf"));
        let line = if is_xisf {
            format!("Opened {} ({n} images)", full.display())
        } else {
            format!("Opened FITS: {} ({n} extensions)", full.display())
        };
        self.log(LogLevel::Success, line);
        ids
    }

    /// Open an image file (any format of `astrot-io`) as a new document.
    pub fn open(&mut self, path: &Path) -> Result<u64> {
        let full = self.engine.resolve(&path.to_string_lossy());
        let img = astrot_core::catch_panic("load", || astrot_io::load_plan(&full))?;
        let id = self.add_image(title_of(&full), img, Some(full.clone()));
        self.log(LogLevel::Success, format!("Opened {}", full.display()));
        Ok(id)
    }

    /// Run a command on a document; on success the previous pixels become one undo step.
    pub fn apply(&mut self, doc: u64, command: &str, params: &Value) -> Result<Outcome> {
        let job = self.prepare_apply(doc, command, params)?;
        let result = ApplyJob::run(&mut self.engine, &job);
        self.finish_apply(job, result)
    }

    /// The first half of [`Session::apply`]: the command is resolved and the engine loaded with
    /// the image, path and mask of `doc`.
    pub fn prepare_apply(&mut self, doc: u64, command: &str, params: &Value) -> Result<ApplyJob> {
        let spec = self.engine.find(command).ok_or_else(|| Error::UnknownCommand(command.to_string()))?;
        let canon = spec.name.to_string();
        let params = &self.engine.with_alias_params(command, params)?;
        let (image, path, before_mask) = self.doc_mut(doc).map(|d| (d.image.clone(), d.path.clone(), d.mask.clone()))?;
        self.engine.image = Some(image);
        self.engine.image_path = path;
        self.engine.mask = before_mask.clone();
        self.engine.extra_views.clear();
        Ok(ApplyJob { doc, canon, params: params.clone(), new_view: None, masked: true, before_mask })
    }

    /// The engine of the session handed to a worker thread for `job`; the session keeps a view of
    /// it for the interface (folder, preferences, overlays) until [`Session::restore_engine`].
    pub fn lend_engine(&mut self) -> Engine {
        let view = engine_view(&self.engine);
        std::mem::replace(&mut self.engine, view)
    }

    /// The engine back from a worker thread.
    pub fn restore_engine(&mut self, engine: Engine) {
        self.engine = engine;
    }

    /// The second half of [`Session::apply`]: the new image replaces the one of the document, with
    /// an undo step and a history line, or the failure leaves the document as it was.
    pub fn finish_apply(&mut self, job: ApplyJob, result: Result<Outcome>) -> Result<Outcome> {
        let ApplyJob { doc, canon, params, new_view, masked, before_mask } = job;
        let mut new_image = self.engine.image.take();
        let next_mask = self.engine.mask.clone();
        let mut extra = std::mem::take(&mut self.engine.extra_views);
        self.created_docs.clear();
        let mut out = match result {
            Ok(out) => out,
            Err(e) => {
                // A failed command cannot leak a partially changed mask into another document.
                self.engine.mask = before_mask;
                return Err(e);
            }
        };
        // A measure leaves the image as it was: no step to undo, and nothing to save.
        let same_mask = |a: Option<&Samples>, b: Option<&Samples>| a.map(Samples::id) == b.map(Samples::id);
        if new_view.is_none()
            && let (Some(image), Some(d)) = (new_image.as_ref(), self.doc(doc))
            && image.samples().id() == d.image.samples().id()
            && image.meta == d.image.meta
            && same_mask(next_mask.as_ref(), d.mask.as_ref())
        {
            new_image = None;
        }
        let parent = self.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
        if masked
            && astrot_engine::limited_by_mask(&canon, &params)
            && let (Some(mask), Some(image), Some(d)) = (before_mask.as_deref(), new_image.as_mut(), self.doc(doc))
        {
            blend_result(image, &d.image, mask);
            if matches!(canon.as_str(), "starnet" | "rcastro") {
                extra.iter_mut().for_each(|(_, stars)| keep_under_mask(stars, mask));
            }
        }
        // A result for a new view leaves the document (and the mask of the engine) as they were.
        let new_image = match (new_view, new_image) {
            (Some(title), Some(image)) => {
                out.messages.push(format!("New image: {title}"));
                // The mask goes with the new image when it still covers its pixels, as on the
                // views a tool creates without the worker thread (`apply_new_view`).
                let mask = next_mask.clone().filter(|m| m.len() == image.pixel_count());
                let id = self.add_image(title, image, None);
                if let Ok(d) = self.doc_mut(id) {
                    d.mask = mask;
                    d.history.push(format!("{canon} {params}"));
                }
                self.created_docs.push(id);
                None
            }
            (_, image) => image,
        };
        if let Some(mut new_image) = new_image {
            // A colour image made mono, or the reverse, takes the profile of its new channels.
            let channels = new_image.channels();
            let left_out = new_image.meta.icc_profile.is_none()
                && canon != "icc_remove"
                && self.doc(doc).is_some_and(|d| d.image.meta.icc_profile.is_some());
            if left_out || new_image.meta.icc_profile.as_deref().is_some_and(|p| !astrot_color::icc::describes(p, channels)) {
                new_image.meta.icc_profile = astrot_color::icc::default_bytes(&self.default_profile, channels);
            }
            let next_mask = match next_mask {
                Some(mask) if mask.len() == new_image.pixel_count() => Some(mask),
                Some(_) => {
                    out.messages
                        .push("Mask dropped: the operation changes the image geometry, so the mask of the previous frame no longer covers these pixels.".into());
                    None
                }
                None => None,
            };
            let d = self.doc_mut(doc)?;
            let before = std::mem::replace(&mut d.image, new_image);
            let mask_before = std::mem::replace(&mut d.mask, next_mask);
            let kind = if masked { StepKind::Tool } else { StepKind::Line };
            d.undo.push(Snapshot::new(&canon, before, mask_before, kind));
            drop_redo(d);
            trim_undo(d);
            d.history.push(format!("{canon} {params}"));
            d.revision += 1;
            self.engine.mask = d.mask.clone();
        } else {
            self.engine.mask = before_mask;
        }
        for (suffix, image) in extra {
            let title = crate::mdi::child_title(&parent, &suffix);
            out.messages.push(format!("New image: {title}"));
            let id = self.add_image(title, image, None);
            self.created_docs.push(id);
        }
        Ok(out)
    }

    /// `setMask` on the document's buffer: the image is untouched and the mask replaced.
    /// The change is undoable and bumps the revision like a regular command, so the overlay
    /// state of every preview reflects the new mask immediately.
    pub fn attach_mask(&mut self, doc: u64, mask: impl Into<Samples>, label: &str) -> Result<()> {
        let d = self.doc_mut(doc)?;
        let before = d.image.clone();
        let mask_before = d.mask.replace(mask.into());
        d.undo.push(Snapshot::new(label, before, mask_before, StepKind::Mask));
        drop_redo(d);
        trim_undo(d);
        d.history.push(label.to_string());
        d.revision += 1;
        self.engine.mask = d.mask.clone();
        Ok(())
    }

    /// JS `view.pushUndo(name)`: record a restore point of the current state,
    /// mirroring the reference's `ImageViewer::pushUndo` (a labelled snapshot the script
    /// can return to with `App.undo()`).
    pub fn push_undo(&mut self, doc: u64, label: &str) -> Result<()> {
        let d = self.doc_mut(doc)?;
        let snapshot = Snapshot::new(label, d.image.clone(), d.mask.clone(), StepKind::Tool);
        d.undo.push(snapshot);
        drop_redo(d);
        trim_undo(d);
        Ok(())
    }

    /// JS `image.setPixel`: direct buffer write (like the reference's `JSImage`), bumping
    /// the texture revision. No undo step: scripts snapshot explicitly with
    /// `pushUndo`, exactly as in the reference.
    pub fn set_pixel(&mut self, doc: u64, x: usize, y: usize, c: usize, v: f32) -> Result<bool> {
        let d = self.doc_mut(doc)?;
        let changed = d.image.set(x, y, c, v);
        if changed {
            d.revision = d.revision.wrapping_add(1);
        }
        Ok(changed)
    }

    /// JS `image.setBuffer`: replace the whole planar buffer (undoable, like any
    /// whole-image command).
    pub fn set_buffer(&mut self, doc: u64, width: usize, height: usize, channels: usize, data: Vec<f32>) -> Result<()> {
        let d = self.doc_mut(doc)?;
        let mask_before = d.mask.clone();
        let next = d.image.with_data(width, height, channels, data)?;
        let before = std::mem::replace(&mut d.image, next);
        // Like `apply`: a whole-buffer replacement drops a geometry-incompatible mask.
        if d.mask.as_ref().is_some_and(|m| m.len() != d.image.pixel_count()) {
            d.mask = None;
        }
        d.undo.push(Snapshot::new("setBuffer", before, mask_before, StepKind::Tool));
        drop_redo(d);
        trim_undo(d);
        d.history.push("setBuffer".into());
        d.revision = d.revision.wrapping_add(1);
        Ok(())
    }

    /// JS `image.load(path)` on a view-bound image: the buffer is replaced by the
    /// file contents (undoable). The window title and file path are untouched,
    /// as on the reference's buffer-level `JSImage::load`.
    pub fn load_into(&mut self, doc: u64, path: &Path) -> Result<()> {
        let full = self.engine.resolve(&path.to_string_lossy());
        let img = astrot_core::catch_panic("load", || astrot_io::load_plan(&full))?;
        let d = self.doc_mut(doc)?;
        // The snapshot of the undo step holds the mask of the state being left behind, as in
        // `finish_apply`: taken before the load may drop it, so undo brings it back with the pixels.
        let mask_before = d.mask.clone();
        if d.mask.as_ref().is_some_and(|m| m.len() != img.pixel_count()) {
            d.mask = None;
        }
        let before = std::mem::replace(&mut d.image, img);
        d.undo.push(Snapshot::new("load", before, mask_before, StepKind::Tool));
        drop_redo(d);
        trim_undo(d);
        d.history.push(format!("load {}", full.display()));
        d.revision = d.revision.wrapping_add(1);
        self.log(LogLevel::Success, format!("Loaded {} into the buffer", full.display()));
        Ok(())
    }

    /// `view.setPreviewLUT([r, g, b])`: tables of any length with values in [0, 1], read
    /// at the 16-bit level of each sample; a single table serves every channel. `None` clears.
    pub fn set_preview_tables(&mut self, doc: u64, luts: Option<Vec<Vec<f32>>>) -> Result<()> {
        let tables = match luts {
            Some(luts) if !luts.is_empty() && luts.iter().all(|l| !l.is_empty()) => {
                let one = |l: &Vec<f32>| -> Vec<u8> {
                    let n = l.len();
                    (0..65536usize)
                        .map(|i| {
                            let src = if n > 1 { ((i as f64) * (n - 1) as f64 / 65535.0).round() as usize } else { 0 };
                            let v = l[src.min(n - 1)];
                            (if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 } * 255.0 + 0.5) as u8
                        })
                        .collect()
                };
                let mut t: Vec<Vec<u8>> = luts.iter().map(one).collect();
                while t.len() < 3 {
                    let last = t[t.len() - 1].clone();
                    t.push(last);
                }
                Some(std::sync::Arc::new(t))
            }
            _ => None,
        };
        let d = self.doc_mut(doc)?;
        d.preview_tables = tables;
        let clean = d.revision == d.clean_revision;
        d.revision = d.revision.wrapping_add(1);
        if clean {
            d.clean_revision = d.revision;
        }
        Ok(())
    }

    /// JS `view.setPreviewLUT(luts)` / `view.clearPreviewLUT()`; `None` clears.
    pub fn set_preview_lut(&mut self, doc: u64, lut: Option<[[u8; 256]; 3]>) -> Result<()> {
        let d = self.doc_mut(doc)?;
        d.preview_lut = lut;
        let clean = d.revision == d.clean_revision;
        d.revision = d.revision.wrapping_add(1);
        if clean {
            d.clean_revision = d.revision;
        }
        Ok(())
    }

    /// Run a command whose result becomes a new document (the current image of `doc`, if any,
    /// is the engine's input). Returns the new document id.
    /// Run `command` on an image that belongs to no document (the working copy of a dialog) and
    /// return the result; the engine keeps the image it had.
    pub fn run_on(&mut self, image: Image, command: &str, params: &Value) -> Result<Image> {
        self.run_on_with(image, command, params).map(|(image, _)| image)
    }

    /// [`Self::run_on`] with what the command reported (its `data` carries what it learned).
    pub fn run_on_with(&mut self, image: Image, command: &str, params: &Value) -> Result<(Image, Outcome)> {
        let spec = self.engine.find(command).ok_or_else(|| Error::UnknownCommand(command.to_string()))?;
        let canon = spec.name.to_string();
        let saved = (self.engine.image.take(), self.engine.image_path.take(), self.engine.mask.take());
        self.engine.image = Some(image);
        let result = self.engine.exec_json(&canon, params);
        let out = self.engine.image.take();
        (self.engine.image, self.engine.image_path, self.engine.mask) = saved;
        let outcome = result?;
        out.map(|img| (img, outcome)).ok_or(Error::NoImage)
    }

    /// Replace the image of a document as one undo step (a dialog that worked on its own copy).
    pub fn replace_image(&mut self, doc: u64, image: Image, label: &str) -> Result<()> {
        self.push_undo(doc, label)?;
        let d = self.doc_mut(doc)?;
        if d.mask.as_ref().is_some_and(|m| m.len() != image.pixel_count()) {
            d.mask = None;
        }
        d.image = image;
        d.history.push(label.to_string());
        d.revision = d.revision.wrapping_add(1);
        Ok(())
    }

    pub fn apply_new_view(&mut self, doc: Option<u64>, command: &str, params: &Value, title: &str) -> Result<(u64, Outcome)> {
        let spec = self.engine.find(command).ok_or_else(|| Error::UnknownCommand(command.to_string()))?;
        let canon = spec.name.to_string();
        let input = doc.and_then(|d| self.doc(d)).map(|d| (d.image.clone(), d.path.clone(), d.mask.clone()));
        let (image, path, mask) = input.map_or((None, None, None), |(i, p, m)| (Some(i), p, m));
        self.engine.image = image;
        self.engine.image_path = path;
        self.engine.mask = mask.clone();
        let result = self.engine.exec_json(&canon, params);
        let new_image = self.engine.image.take();
        let new_mask = self.engine.mask.clone();
        let mut out = match result {
            Ok(out) => out,
            Err(e) => {
                self.engine.mask = mask;
                return Err(e);
            }
        };
        let Some(mut img) = new_image else {
            self.engine.mask = mask;
            return Err(Error::NoImage);
        };
        if astrot_engine::limited_by_mask(&canon, params)
            && let (Some(mask), Some(d)) = (mask.as_deref(), doc.and_then(|d| self.doc(d)))
        {
            blend_result(&mut img, &d.image, mask);
        }
        let output_mask = match new_mask {
            Some(mask) if mask.len() == img.pixel_count() => Some(mask),
            Some(_) => {
                out.messages.push("Mask cleared because the processed image dimensions no longer match it.".into());
                None
            }
            None => None,
        };
        let id = self.add_image(title.to_string(), img, None);
        if let Ok(d) = self.doc_mut(id) {
            d.mask = output_mask;
            d.history.push(format!("{canon} {params}"));
        }
        self.engine.mask = self.doc(id).and_then(|d| d.mask.clone());
        Ok((id, out))
    }

    /// Execute a console line. Image commands run on `doc`; `load` opens a new document and
    /// `save` writes `doc`; session commands (`cd`, `setext`, ...) run on the engine.
    pub fn exec_line(&mut self, doc: Option<u64>, line: &str) -> Result<(Option<u64>, Outcome)> {
        let words = astrot_engine::words::split(line)?;
        let (d, mut out) = self.exec_split(doc, &words)?;
        if let Some(note) = astrot_engine::words::quote_warning(&words) {
            out.messages.insert(0, note);
        }
        Ok((d, out))
    }

    /// Whether a command line runs on the image `doc`: the commands that need one, and Pixel Math
    /// when an image is active (it also runs on files alone, as in the engine, when none is).
    /// The new image an AI tool run from the console opens its result in, as its window does: the
    /// image it ran on stays as it was.
    fn console_new_view(&self, doc: u64, canon: &str, params: &Value) -> Option<String> {
        ai_result_suffix(canon, params).and_then(|s| self.doc(doc).map(|d| crate::mdi::child_title(&d.title, s)))
    }

    fn works_on_image(&self, canon: &str, params: &Value, doc: Option<u64>) -> bool {
        self.engine.works_on_image(canon, params) || (doc.is_some() && canon == "pm")
    }

    /// The first half of [`Session::exec_line`] for a worker thread: `load` and the saves work on
    /// the documents here, every other command is prepared for [`LineWork::run`].
    pub fn begin_line(&mut self, doc: Option<u64>, line: &str) -> Result<LineStart> {
        let words = astrot_engine::words::split(line)?;
        let note = astrot_engine::words::quote_warning(&words);
        let Some((name, args)) = words.split_first() else { return Ok(LineStart::Done(doc, Outcome::default())) };
        let (canon, params) = self.engine.parse_words(name, args)?;
        if matches!(canon.as_str(), "load" | "save" | "savetif" | "savetif8" | "savetif32" | "savepng" | "savexisf") {
            let (d, mut out) = self.exec_split(doc, &words)?;
            if let Some(note) = note {
                out.messages.insert(0, note);
            }
            return Ok(LineStart::Done(d, out));
        }
        let apply = if self.works_on_image(&canon, &params, doc) {
            let d = doc.ok_or(Error::NoImage)?;
            let mut job = self.prepare_apply(d, &canon, &params)?;
            job.masked = false;
            job.new_view = self.console_new_view(d, &canon, &params);
            Some(job)
        } else {
            None
        };
        Ok(LineStart::Work(LineWork { doc, canon, params, apply, note }))
    }

    /// The second half of [`Session::begin_line`], with the engine back.
    pub fn finish_line(&mut self, work: LineWork, result: Result<Outcome>) -> Result<(Option<u64>, Outcome)> {
        let LineWork { mut doc, canon, params, apply, note } = work;
        let mut out = match apply {
            Some(job) => self.finish_apply(job, result)?,
            None => {
                let made = self.engine.image.take();
                let out = result?;
                doc = made.map(|image| self.add_made(image, &canon, &params)).or(doc);
                out
            }
        };
        if let Some(note) = note {
            out.messages.insert(0, note);
        }
        Ok((doc, out))
    }

    /// The image a command made from files, as `hdr` does, in a document of its own: the next line
    /// works on it.
    fn add_made(&mut self, image: Image, canon: &str, params: &Value) -> u64 {
        let id = self.add_image(canon, image, None);
        if let Ok(d) = self.doc_mut(id) {
            d.history.push(format!("{canon} {params}"));
        }
        id
    }

    fn exec_split(&mut self, doc: Option<u64>, words: &[String]) -> Result<(Option<u64>, Outcome)> {
        let Some((name, args)) = words.split_first() else { return Ok((doc, Outcome::default())) };
        let (canon, params) = self.engine.parse_words(name, args)?;
        match canon.as_str() {
            "load" => {
                let file = params.get("path").and_then(Value::as_str).ok_or_else(|| Error::param("load", "missing file"))?;
                let path = self.resolve_image_path(file);
                let id = self.open(&path)?;
                // opening it has told it already
                Ok((Some(id), Outcome::default()))
            }
            "save" | "savetif" | "savetif8" | "savetif32" | "savepng" | "savexisf" => {
                let d = doc.ok_or(Error::NoImage)?;
                let image = self.doc(d).map(|x| x.image.clone()).ok_or(Error::NoImage)?;
                self.engine.image = Some(image);
                let r = self.engine.exec_json(&canon, &params);
                self.engine.image = None;
                Ok((doc, r?))
            }
            _ => {
                if self.works_on_image(&canon, &params, doc) {
                    let d = doc.ok_or(Error::NoImage)?;
                    let mut job = self.prepare_apply(d, &canon, &params)?;
                    job.masked = false;
                    job.new_view = self.console_new_view(d, &canon, &params);
                    let result = ApplyJob::run(&mut self.engine, &job);
                    Ok((doc, self.finish_apply(job, result)?))
                } else {
                    let result = self.engine.exec_json(&canon, &params);
                    let made = self.engine.image.take();
                    let out = result?;
                    Ok((made.map(|image| self.add_made(image, &canon, &params)).or(doc), out))
                }
            }
        }
    }

    /// The engine-style lookup of a name given without its extension.
    fn resolve_image_path(&self, file: &str) -> PathBuf {
        self.engine.find_image(file).unwrap_or_else(|| self.engine.resolve(file))
    }

    pub fn undo(&mut self, doc: u64) -> Result<String> {
        self.go(doc, false)
    }

    pub fn redo(&mut self, doc: u64) -> Result<String> {
        self.go(doc, true)
    }

    /// One step back or forward: the state on the screen changes place with the next one of the list.
    fn go(&mut self, doc: u64, forward: bool) -> Result<String> {
        let d = self.doc_mut(doc)?;
        let from = if forward { &mut d.redo } else { &mut d.undo };
        let Some(next) = from.last() else {
            return Err(if forward { Error::param("redo", "nothing to redo") } else { Error::param("undo", "nothing to undo") });
        };
        // read before anything changes: a state that cannot be read leaves everything as it is
        let Some(read) = next.state.frame() else {
            return Err(Error::param(if forward { "redo" } else { "undo" }, "this step cannot be read back from the disk"));
        };
        let Some(Snapshot { label, state, entry, kind }) = from.pop() else { return Err(Error::NoImage) };
        drop(state);
        let read = std::sync::Arc::try_unwrap(read).unwrap_or_else(|f| (*f).clone());
        let image = std::mem::replace(&mut d.image, read.image);
        let mask = std::mem::replace(&mut d.mask, read.mask);
        let mut step = Snapshot::new(&label, image, mask, kind);
        // The reference HistoryPanel semantics: the applied list shortens on undo and grows on redo.
        if forward {
            d.undo.push(step);
            d.history.push(entry.unwrap_or_else(|| label.clone()));
        } else {
            // A document created by a command (e.g. `extract`) has its provenance entry that is
            // not on the undo stack: undoing must never pop it.
            step.entry = if d.history.len() > d.undo.len() { d.history.pop() } else { None };
            d.redo.push(step);
        }
        d.revision += 1;
        trim_undo(d);
        let restored_mask = d.mask.clone();
        self.engine.mask = restored_mask;
        Ok(label)
    }

    /// Save a document with the engine's `save` semantics (format from the extension).
    pub fn save(&mut self, doc: u64, path: &Path) -> Result<()> {
        self.save_with_options(doc, path, None, false)
    }

    /// Save with an optional sample format picked in the reference Save Options dialog.
    pub fn save_with_options(&mut self, doc: u64, path: &Path, sample: Option<astrot_core::SampleFormat>, burn: bool) -> Result<()> {
        self.save_with_items(doc, path, sample, burn, &[])
    }

    /// [`Self::save_with_options`] with the shapes the user drew, which are burnt with the
    /// annotations of the session.
    pub fn save_with_items(
        &mut self,
        doc: u64,
        path: &Path,
        sample: Option<astrot_core::SampleFormat>,
        burn: bool,
        drawn: &[astrot_ops::annot::Item],
    ) -> Result<()> {
        let image = self.doc(doc).map(|d| d.image.clone()).ok_or(Error::NoImage)?;
        // The annotations are burnt at the resolution of the frame that is written, from their
        // sky positions: the file shows what the annotator showed, whatever the view was.
        let image = if burn {
            let opts = astrot_engine::BurnAnnotations::default();
            let mut burnt = astrot_engine::burn_annotations(&image, &self.engine.annotations, &opts)?;
            if !drawn.is_empty() {
                astrot_ops::annot::render(&mut burnt, drawn)?;
            }
            burnt
        } else {
            image
        };
        let full = self.engine.resolve(&path.to_string_lossy());
        self.write_file(&full, &image, sample.unwrap_or(self.engine.save_format))?;
        if let Ok(d) = self.doc_mut(doc) {
            d.path = Some(full.clone());
            d.title = title_of(&full);
            d.clean_revision = d.revision;
        }
        self.log(LogLevel::Success, format!("Saved {}", full.display()));
        Ok(())
    }

    /// Write an image in the format of the extension of `full`. WebP is the 8-bit picture of the
    /// `save_webp` command, written by the same code, with the quality and the lossless choice of
    /// the Save Options window.
    pub fn write_file(&self, full: &Path, image: &Image, sample: astrot_core::SampleFormat) -> Result<()> {
        let ext = full.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if ext == "webp" {
            let bytes =
                astrot_io::export::webp_bytes(&astrot_engine::in_srgb(image), self.webp.0, self.webp.1, !image.meta.display_top_down)?;
            return astrot_io::export::write_bytes(full, &bytes);
        }
        // The rows are written so the file shows the image the way the window does: the raster
        // formats store the top row first, FITS the bottom one (the `save*` commands do the same).
        let format = astrot_io::FileFormat::from_extension(&ext);
        let fixed = format.and_then(|f| astrot_io::in_range(image, f));
        let image = fixed.as_ref().map_or(image, |(image, _)| image);
        let opts = astrot_io::SaveOptions { sample, ..Default::default() };
        astrot_core::catch_panic("save", || astrot_io::save_as_shown(full, image, &opts))
    }

    /// `ImageViewer::isModified`: the pixels differ from the file they came from (or the
    /// image of a tool was changed and never saved).
    pub fn is_modified(&self, doc: u64) -> bool {
        self.doc(doc).is_some_and(|d| d.revision != d.clean_revision)
    }

    pub fn close(&mut self, doc: u64) {
        self.docs.retain(|d| d.id != doc);
    }
}

/// Deterministic synthetic sky (gradient, three nebulae, gaussian stars, mild noise) for tours,
/// demos and tests that must not depend on files. Values stay in [0, 1].
pub fn synthetic_sky(width: usize, height: usize, channels: usize, seed: u64) -> Result<Image> {
    let (w, h, c) = (width.clamp(8, 8192), height.clamp(8, 8192), if channels == 1 { 1 } else { 3 });
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut rnd = move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 11) as f64) / ((1u64 << 53) as f64)
    };
    let mut data = vec![0.0f32; w * h * c];
    let tints: [[f64; 3]; 3] = [[1.0, 0.45, 0.55], [0.45, 0.65, 1.0], [0.9, 0.8, 0.35]];
    let blobs: Vec<(f64, f64, f64, f64)> =
        (0..3).map(|_| (rnd() * w as f64, rnd() * h as f64, (0.08 + rnd() * 0.12) * w as f64, 0.03 + rnd() * 0.06)).collect();
    for ch in 0..c {
        crate::parx::chunks_exact_mut_enum(&mut data[ch * w * h..(ch + 1) * w * h], w, |y, row| {
            for (x, slot) in row.iter_mut().enumerate() {
                let mut v = 0.02 + 0.012 * x as f64 / w as f64 + [0.0, 0.002, 0.004][ch];
                for (i, (bx, by, s, a)) in blobs.iter().enumerate() {
                    let d2 = (x as f64 - bx).powi(2) + (y as f64 - by).powi(2);
                    v += a * (-d2 / (2.0 * s * s)).exp() * if c == 1 { 1.0 } else { tints[i][ch] };
                }
                *slot = v as f32;
            }
        });
    }
    let stars = (w * h / 1400).max(10);
    for _ in 0..stars {
        let (sx, sy) = (rnd() * w as f64, rnd() * h as f64);
        let amp = 0.05 + 0.9 * rnd().powi(3);
        let sigma = 0.8 + 1.4 * rnd();
        let tint = [0.85 + 0.3 * rnd(), 0.9 + 0.2 * rnd(), 0.85 + 0.3 * rnd()];
        let r = (sigma * 4.0).ceil() as i64;
        for dy in -r..=r {
            for dx in -r..=r {
                let (px, py) = (sx as i64 + dx, sy as i64 + dy);
                if px < 0 || py < 0 || px >= w as i64 || py >= h as i64 {
                    continue;
                }
                let d2 = (px as f64 + 0.5 - sx).powi(2) + (py as f64 + 0.5 - sy).powi(2);
                let g = amp * (-d2 / (2.0 * sigma * sigma)).exp();
                for (ch, t) in tint.iter().enumerate().take(c) {
                    let i = ch * w * h + py as usize * w + px as usize;
                    data[i] += (g * t) as f32;
                }
            }
        }
    }
    for v in &mut data {
        *v = (*v + ((rnd() - 0.5) * 0.004) as f32).clamp(0.0, 1.0);
    }
    Image::from_planar(w, h, c, data)
}

/// The suffix of the new image an AI tool opens its result in: StarNet `_starless`, GraXpert
/// `_graxpert`, Cosmic Clarity `_cc`, the aberration remover `_rar`, and RCAstro the name of its
/// product when it processes the image (its licence and model actions open nothing).
pub fn ai_result_suffix(command: &str, values: &Value) -> Option<&'static str> {
    match command {
        "starnet" => (values.get("method").and_then(Value::as_str) != Some("sequence")).then_some("_starless"),
        "graxpert" => Some("_graxpert"),
        "cosmic_clarity" => Some("_cc"),
        "rar" => Some("_rar"),
        "rcastro" => {
            let action = ["probe", "list_devices", "download_models", "upgrade", "status"]
                .iter()
                .any(|k| values.get(*k).is_some_and(|v| v.as_bool() == Some(true) || v.as_str().is_some_and(|s| !s.is_empty())));
            if action {
                return None;
            }
            match values.get("product").and_then(Value::as_str).unwrap_or("bxt") {
                "sxt" => Some("_sxt"),
                "nxt" => Some("_nxt"),
                _ => Some("_bxt"),
            }
        }
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn session_with_image() -> (Session, u64) {
        let mut s = Session::new();
        let img = Image::from_planar(4, 3, 3, (0..36).map(|i| i as f32 / 40.0).collect()).unwrap();
        let id = s.add_image("test", img, None);
        (s, id)
    }

    /// A picture saved from the window keeps the top of the image at the top, whether the image
    /// stores its rows from the top (PNG) or from the bottom (FITS).
    #[test]
    fn a_line_of_a_script_changes_the_image_it_works_on() {
        let mut s = Session::new();
        let id = s.add_image("frame", Image::filled(8, 6, 3, 0.25).unwrap(), None);
        let Ok(LineStart::Work(mut work)) = s.begin_line(Some(id), "starnet -nostarmask") else { panic!("work for the thread") };
        assert!(work.apply.as_ref().unwrap().new_view.is_some(), "the console opens a view");
        work.in_place();
        assert!(work.apply.as_ref().unwrap().new_view.is_none());
        // What the tool leaves is the image the next line saves.
        s.engine.image = Some(Image::filled(8, 6, 3, 0.5).unwrap());
        let (doc, _) = s.finish_line(work, Ok(Outcome::default())).unwrap();
        assert_eq!(doc, Some(id));
        assert!((s.doc(id).unwrap().image.data()[0] - 0.5).abs() < 1e-6);
    }

    /// A command that composes files gives the next line its result.
    #[test]
    fn an_image_made_from_files_is_the_one_the_next_line_saves() {
        let dir = std::env::temp_dir().join(format!("astrot_made_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new();
        s.engine.cwd = dir.clone();
        let Ok(LineStart::Work(work)) = s.begin_line(None, "hdr a.fit b.fit") else { panic!("work for the thread") };
        s.engine.image = Some(Image::filled(8, 6, 1, 0.5).unwrap());
        let (doc, _) = s.finish_line(work, Ok(Outcome::default())).unwrap();
        assert!(doc.is_some() && s.engine.image.is_none());
        s.exec_line(doc, "save made").unwrap();
        assert!(dir.join("made.fit").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_saved_picture_keeps_the_image_upright() {
        let dir = std::env::temp_dir().join(format!("astrot_upright_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = Session::new();
        for top_down in [false, true] {
            let (w, h) = (5usize, 4usize);
            let mut data = vec![0.0f32; w * h];
            // The mark on the top row as shown: the last row in memory for a bottom-up image.
            data[if top_down { 0 } else { (h - 1) * w }] = 1.0;
            let mut img = Image::from_planar(w, h, 1, data).unwrap();
            img.meta.display_top_down = top_down;
            for ext in ["png", "tif", "fit"] {
                let path = dir.join(format!("up_{top_down}.{ext}"));
                s.write_file(&path, &img, astrot_core::SampleFormat::U16).unwrap();
                let back = astrot_io::load(&path).unwrap();
                let plane = back.plane(0).unwrap();
                let at = plane.iter().position(|v| *v > 0.5).unwrap();
                let shown_row = if back.meta.display_top_down { at / w } else { h - 1 - at / w };
                assert_eq!((shown_row, at % w), (0, 0), "{ext}, top_down {top_down}");
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn apply_records_one_undo_step_and_undo_redo_roundtrip() {
        let (mut s, id) = session_with_image();
        let before = s.doc(id).unwrap().image.clone();
        s.apply(id, "neg", &json!({})).unwrap();
        assert_eq!(s.doc(id).unwrap().undo.len(), 1);
        assert_ne!(s.doc(id).unwrap().image, before);
        s.undo(id).unwrap();
        assert_eq!(s.doc(id).unwrap().image, before);
        s.redo(id).unwrap();
        assert_ne!(s.doc(id).unwrap().image, before);
    }

    /// `view.image.load(path)` on a document that carries a mask: the undo step holds the state
    /// it left, mask included, even when the new pixels no longer fit that mask.
    #[test]
    fn load_into_undo_brings_the_mask_back() {
        let dir = std::env::temp_dir().join(format!("astrot_load_mask_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("other.fit");
        astrot_io::save(&path, &Image::filled(6, 5, 1, 0.25).unwrap(), &astrot_io::SaveOptions::default()).unwrap();
        let (mut s, id) = session_with_image();
        let mask: astrot_core::Samples = (0..12).map(|i| i as f32 / 12.0).collect();
        s.doc_mut(id).unwrap().mask = Some(mask.clone());
        s.load_into(id, &path).unwrap();
        assert!(s.doc(id).unwrap().mask.is_none(), "the mask no longer covers the pixels the file brings");
        s.undo(id).unwrap();
        assert_eq!(s.doc(id).unwrap().mask.as_ref(), Some(&mask), "undo restores the mask with the pixels");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn masks_are_document_scoped_and_part_of_undo_redo_state() {
        let mut s = Session::new();
        let image = Image::filled(4, 4, 1, 0.25).unwrap();
        let first = s.add_image("first", image.clone(), None);
        let second = s.add_image("second", image, None);
        let before_mask = vec![0.0, 0.25, 0.5, 1.0].into_iter().cycle().take(16).collect::<Vec<_>>();
        s.doc_mut(first).unwrap().mask = Some(before_mask.clone().into());
        s.engine.mask = Some(vec![1.0; 16].into()); // must not override the target document's mask

        s.apply(first, "invert_mask", &json!({})).unwrap();
        let inverted = s.doc(first).unwrap().mask.clone().unwrap();
        assert_eq!(&inverted[..4], &[1.0, 0.75, 0.5, 0.0]);
        assert!(s.doc(second).unwrap().mask.is_none(), "the other document keeps its own empty mask state");
        s.undo(first).unwrap();
        assert_eq!(s.doc(first).unwrap().mask.as_ref().unwrap(), &before_mask);
        s.redo(first).unwrap();
        assert_eq!(s.doc(first).unwrap().mask.as_ref().unwrap(), &inverted);
        s.apply(first, "rot180", &json!({ "turn": "180" })).unwrap();
        assert_eq!(&s.doc(first).unwrap().mask.as_ref().unwrap()[..4], &[0.0, 0.5, 0.75, 1.0], "the mask turns with the pixels");
        s.undo(first).unwrap();
        assert_eq!(s.doc(first).unwrap().mask.as_ref().unwrap(), &inverted, "undo restores the source mask with the pixels");

        s.engine.mask = Some(vec![1.0; 16].into()); // a stale engine mask must not leak into the other image
        assert!(s.apply(second, "invert_mask", &json!({})).is_err());
        assert!(s.doc(second).unwrap().mask.is_none());
        assert!(s.engine.mask.is_none());
    }

    /// Whatever tool runs from a window, the image changes only where the mask lets it: untouched
    /// at 0, the plain result at 1, the mix between. A command line keeps to its own `-mask`.
    #[test]
    fn every_window_works_through_the_mask() {
        let (w, h) = (48usize, 32usize);
        let data: Vec<f32> = (0..w * h * 3).map(|i| 0.05 + ((i * 37) % 101) as f32 / 300.0).collect();
        let image = Image::from_planar(w, h, 3, data).unwrap();
        let mask: astrot_core::Samples = (0..w * h).map(|i| (i % 7) as f32 / 6.0).collect();
        for line in [
            "neg",
            "asinh 20",
            "gauss 2",
            "satu 0.8",
            "scnr",
            "autostretch",
            "astro_stretch",
            "curves -points=0:0,0.3:0.5,1:1",
            "unsharp 2 1",
            "fmedian 3 1",
            "abe",
            "morphology -op=erode -size=3",
            "wavelets -type=2 -layers=3 -w1=2",
            "pm \"$T*0.5\"",
            "classical_denoise",
        ] {
            let mut plain = Session::new();
            let a = plain.add_image("plain", image.clone(), None);
            let words = astrot_engine::words::split(line).unwrap();
            let (canon, params) = plain.engine.parse_words(&words[0], &words[1..]).unwrap_or_else(|e| panic!("{line}: {e}"));
            plain.apply(a, &canon, &params).unwrap_or_else(|e| panic!("{line}: {e}"));
            let processed = plain.doc(a).unwrap().image.clone();
            assert_ne!(processed, image, "{line} changes the image");
            let mut masked = Session::new();
            let b = masked.add_image("masked", image.clone(), None);
            masked.doc_mut(b).unwrap().mask = Some(mask.clone());
            masked.apply(b, &canon, &params).unwrap();
            let got = masked.doc(b).unwrap().image.clone();
            for ((g, p), o) in got.planes().zip(processed.planes()).zip(image.planes()) {
                for i in 0..w * h {
                    let want = p[i] * mask[i] + o[i] * (1.0 - mask[i]);
                    assert!((g[i] - want).abs() < 1e-6, "{line}: pixel {i} is {} for {want}", g[i]);
                    assert!(mask[i] > 0.0 || g[i].to_bits() == o[i].to_bits(), "{line}: pixel {i} is outside the mask");
                }
            }
            assert_eq!(masked.doc(b).unwrap().mask.as_ref(), Some(&mask), "{line}: the mask stays on the image");
            masked.undo(b).unwrap();
            masked.exec_line(Some(b), line).unwrap();
            assert_eq!(masked.doc(b).unwrap().image, processed, "{line}: a line without -mask works on the whole image");
        }
    }

    /// The commands that move the pixels keep the new frame whole, and a result that opens as a
    /// new view is limited by the mask like the others.
    #[test]
    fn the_mask_limits_new_views_and_leaves_turned_frames_whole() {
        let (w, h) = (6usize, 4usize);
        let image = Image::from_planar(w, h, 1, (0..w * h).map(|i| i as f32 / 40.0).collect()).unwrap();
        let mask: astrot_core::Samples = (0..w * h).map(|i| if i % w < 3 { 0.0 } else { 1.0 }).collect();
        let mut s = Session::new();
        let id = s.add_image("a", image.clone(), None);
        s.doc_mut(id).unwrap().mask = Some(mask);
        let mut job = s.prepare_apply(id, "neg", &json!({})).unwrap();
        job.new_view = Some("b".into());
        let result = ApplyJob::run(&mut s.engine, &job);
        s.finish_apply(job, result).unwrap();
        let view = s.doc(s.created_docs[0]).unwrap().image.data().to_vec();
        for (i, v) in view.iter().enumerate() {
            let o = image.data()[i];
            assert!((v - if i % w < 3 { o } else { 1.0 - o }).abs() < 1e-6, "pixel {i}");
        }
        s.apply(id, "mirrorx", &json!({})).unwrap();
        let turned = s.doc(id).unwrap().image.data().to_vec();
        assert!((0..w * h).all(|i| turned[i] == image.data()[(h - 1 - i / w) * w + i % w]), "the whole frame is mirrored");
    }

    #[test]
    fn failing_command_leaves_document_untouched() {
        let (mut s, id) = session_with_image();
        let before = s.doc(id).unwrap().image.clone();
        assert!(s.apply(id, "fmul", &json!({"factor": "bad"})).is_err());
        assert_eq!(s.doc(id).unwrap().image, before);
        assert!(s.doc(id).unwrap().undo.is_empty());
    }

    #[test]
    fn exec_line_routes_image_commands() {
        let (mut s, id) = session_with_image();
        let (d, _) = s.exec_line(Some(id), "rot90cw").unwrap();
        assert_eq!(d, Some(id));
        assert_eq!(s.doc(id).unwrap().image.width(), 3);
        assert!(s.exec_line(None, "neg").is_err());
    }

    #[test]
    fn a_measure_is_no_step_and_leaves_nothing_to_save() {
        let (mut s, id) = session_with_image();
        let d = s.doc_mut(id).unwrap();
        d.clean_revision = d.revision;
        s.exec_line(Some(id), "stat").unwrap();
        s.apply(id, "stat", &json!({})).unwrap();
        let sky = s.add_image("sky", synthetic_sky(300, 200, 1, 3).unwrap(), None);
        let (_, viewer) = s.engine.parse_words("psf_viewer", &["-auto=on".to_string()]).unwrap();
        s.apply(sky, "psf_viewer", &viewer).unwrap();
        assert!(s.doc(sky).unwrap().undo.is_empty());
        let d = s.doc(id).unwrap();
        assert!(d.undo.is_empty() && d.history.is_empty() && !s.is_modified(id));
        s.exec_line(Some(id), "neg").unwrap();
        assert!(s.is_modified(id) && s.doc(id).unwrap().undo.len() == 1);
    }

    /// From the console an AI tool opens its result as a new image, as its window does; a
    /// command that manages the tool opens nothing.
    #[test]
    fn console_ai_tools_open_a_new_image() {
        let (s, id) = session_with_image();
        let title = s.doc(id).unwrap().title.clone();
        let p = |line: &[&str]| s.engine.parse_words("rcastro", &line.iter().map(|x| x.to_string()).collect::<Vec<_>>()).unwrap().1;
        assert_eq!(s.console_new_view(id, "rcastro", &p(&["-product=sxt"])), Some(crate::mdi::child_title(&title, "_sxt")));
        assert_eq!(s.console_new_view(id, "rcastro", &p(&["-status"])), None);
        assert!(s.console_new_view(id, "graxpert", &json!({})).is_some());
        assert_eq!(s.console_new_view(id, "rot90cw", &json!({})), None);
    }

    #[test]
    fn synthetic_sky_is_deterministic_and_in_range() {
        let a = synthetic_sky(120, 80, 3, 7).unwrap();
        let b = synthetic_sky(120, 80, 3, 7).unwrap();
        assert_eq!(a, b);
        assert!(a.data().iter().all(|v| (0.0..=1.0).contains(v)));
        assert_eq!(synthetic_sky(10, 10, 1, 1).unwrap().channels(), 1);
    }

    #[test]
    fn undo_depth_is_bounded() {
        let (mut s, id) = session_with_image();
        for _ in 0..(UNDO_DEPTH + 5) {
            s.apply(id, "neg", &json!({})).unwrap();
        }
        assert_eq!(s.doc(id).unwrap().undo.len(), UNDO_DEPTH);
    }

    #[test]
    fn the_history_gives_memory_back_and_counts_what_it_loses() {
        let mut s = Session::new();
        let id = s.add_image("a", Image::from_planar(10, 10, 1, vec![0.2; 100]).unwrap(), None);
        for _ in 0..5 {
            s.apply(id, "neg", &json!({})).unwrap();
        }
        let d = s.doc_mut(id).unwrap();
        // five steps of 400 bytes: room for four, then 700 bytes to give back
        let (none, plenty) = (|_: u64| false, |_: u64| true);
        trim_to(d, 1600, 0, &none);
        assert_eq!((d.undo.len(), d.dropped, d.forgotten), (4, 1, 1));
        trim_to(d, 1600, 700, &none);
        assert_eq!((d.undo.len(), d.dropped, d.forgotten), (2, 3, 3));
        trim_to(d, 0, 0, &none);
        assert_eq!(d.undo.len(), 1, "the last step always stays");
        // the histories of the other images take the room, and the disk has none
        assert!(!history_full(d));
        (d.elsewhere, d.no_disk) = (undo_budget() * 2, true);
        assert!(history_room(d) == 0 && history_full(d));
        (d.elsewhere, d.no_disk) = (0, false);
        for _ in 0..5 {
            s.apply(id, "neg", &json!({})).unwrap();
        }
        // with the disk nothing is lost, and undo reaches the first state
        let d = s.doc_mut(id).unwrap();
        trim_to(d, 400, 0, &plenty);
        assert_eq!((d.undo.len(), d.dropped, d.moved, history_bytes(d)), (6, 4, 5, 400));
        assert!(d.undo[..5].iter().all(|x| x.state.on_disk()));
        let now = d.image.data()[0];
        for k in 0..6 {
            s.undo(id).unwrap();
            let v = s.doc(id).unwrap().image.data()[0];
            assert!((v - if k % 2 == 0 { 1.0 - now } else { now }).abs() < 1e-6);
        }
        assert_eq!(s.doc(id).unwrap().redo.len(), 6);
        const GB: u64 = 1 << 30;
        assert_eq!([memory_reserve(4 * GB), memory_reserve(16 * GB), memory_reserve(128 * GB)], [GB, 2 * GB, 4 * GB]);
    }

    #[test]
    fn pixels_shared_by_the_states_and_the_image_count_once() {
        let (mut s, id) = session_with_image();
        let bytes = s.doc(id).unwrap().image.data().len() as u64 * 4;
        // two restore points of the image as it is: nothing more in memory
        s.push_undo(id, "a").unwrap();
        s.push_undo(id, "b").unwrap();
        assert_eq!(history_bytes(s.doc(id).unwrap()), 0);
        // the image changes: the two states hold the old pixels together
        s.doc_mut(id).unwrap().image.map_inplace(|v| v * 0.5);
        assert_eq!(history_bytes(s.doc(id).unwrap()), bytes);
        let (a, b) = {
            let d = s.doc(id).unwrap();
            (d.undo[0].state.frame().unwrap(), d.undo[1].state.frame().unwrap())
        };
        assert_eq!(a.image.samples().id(), b.image.samples().id());
        assert_ne!(a.image.data(), s.doc(id).unwrap().image.data(), "the states keep the pixels of before");
    }
}
