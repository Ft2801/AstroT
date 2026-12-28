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

//! The copies of the images not saved yet, for the session after a crash. An image left alone
//! for a while after a change is written, off the interface thread, into the recovery folder of
//! the session; its copy goes when the image is saved or closed, and the folder when AstroT
//! closes. A folder nobody holds any more comes from a session that crashed: the next start
//! offers its images.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use crate::app::AstroTApp;
use crate::msgbox::{Answer, MessageBox, Topic};
use crate::session::LogLevel;

/// Seconds an image stays unchanged before its copy is made.
const QUIET: f64 = 20.0;
/// The most the copies of a session take, and what they always leave free on the disk.
const BUDGET: u64 = 8_000_000_000;
const KEEP_FREE: u64 = 10_000_000_000;
const LOCK: &str = "session.lock";

/// What is written beside a copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Card {
    title: String,
    path: Option<PathBuf>,
    /// How the image is shown and saved, which a FITS file does not tell.
    top_down: bool,
    format: astrot_core::SampleFormat,
}

/// The copy being written: the image, its revision, its bytes and the answer of the thread.
type Writing = (u64, u64, u64, Receiver<Result<(), String>>);

/// The copies of this session.
#[derive(Debug, Default)]
pub(crate) struct Recovery {
    root: Option<PathBuf>,
    dir: Option<PathBuf>,
    /// Held as long as the session lives: a crash lets it go.
    lock: Option<File>,
    /// The revision each copy holds, and its bytes.
    saved: HashMap<u64, (u64, u64)>,
    /// The revision last seen and since when.
    seen: HashMap<u64, (u64, f64)>,
    writing: Option<Writing>,
    /// The folders of the sessions that crashed, until the user answers.
    left: Vec<PathBuf>,
    failed: bool,
}

fn copies(dir: &Path) -> Vec<(PathBuf, Card)> {
    let mut out: Vec<(PathBuf, Card)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter_map(|p| {
            let card = serde_json::from_str(&std::fs::read_to_string(&p).ok()?).ok()?;
            let image = p.with_extension("fit");
            image.is_file().then_some((image, card))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The folders under `root` whose session is gone without closing; the empty ones are removed.
fn abandoned(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        let held = File::options().write(true).open(dir.join(LOCK)).is_ok_and(|f| f.try_lock().is_err());
        if held {
            continue;
        }
        if copies(&dir).is_empty() {
            let _ = std::fs::remove_dir_all(&dir);
        } else {
            out.push(dir);
        }
    }
    out.sort();
    out
}

fn write_copy(dir: &Path, doc: u64, image: &astrot_core::Image, card: &Card) -> Result<(), String> {
    let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
    astrot_core::catch_panic("recovery", || astrot_io::save(dir.join(format!("{doc:06}.fit")), image, &opts)).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(card).map_err(|e| e.to_string())?;
    astrot_core::atomic::save(dir.join(format!("{doc:06}.json")), text).map_err(|e| e.to_string())
}

impl Recovery {
    /// Starts the copies of this session in a folder of `root`, and finds what a crash left.
    pub(crate) fn start(&mut self, root: PathBuf) {
        self.left = abandoned(&root);
        self.root = Some(root);
    }

    /// The folder of the session, made with its first copy.
    fn folder(&mut self) -> Option<PathBuf> {
        if let Some(d) = &self.dir {
            return Some(d.clone());
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        let dir = self.root.as_ref()?.join(format!("{stamp}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok()?;
        let lock = File::create(dir.join(LOCK)).ok()?;
        lock.try_lock().ok()?;
        self.lock = Some(lock);
        self.dir = Some(dir.clone());
        Some(dir)
    }

    fn forget(&mut self, doc: u64) {
        self.seen.remove(&doc);
        if self.saved.remove(&doc).is_some()
            && let Some(dir) = &self.dir
        {
            for ext in ["json", "fit"] {
                let _ = std::fs::remove_file(dir.join(format!("{doc:06}.{ext}")));
            }
        }
    }

    /// The session closes as it should: nothing to recover.
    pub(crate) fn close(&mut self) {
        // a copy being written ends first, or its file would stay behind
        if let Some((.., rx)) = self.writing.take() {
            let _ = rx.recv();
        }
        self.lock = None;
        self.saved.clear();
        if let Some(dir) = self.dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
        self.root = None;
    }
}

impl AstroTApp {
    /// The recovery copies of this session, in the folder of the settings.
    pub fn enable_recovery(&mut self) {
        // what a crash or a power cut left on the disk
        let _ = std::thread::Builder::new().name("astrot-sweep".into()).spawn(|| {
            crate::states::sweep();
            astrot_core::scratch::sweep();
        });
        self.recovery.start(crate::settings::AppSettings::config_path().with_file_name("recovery"));
    }

    /// One step of the copies, at every frame: at most one image is written at a time.
    pub(crate) fn tick_recovery(&mut self, ctx: &egui::Context) {
        if self.recovery.root.is_none() {
            return;
        }
        if !self.recovery.left.is_empty() && self.message_box.is_none() && self.splash.is_none() {
            self.offer_recovery();
        }
        if let Some((doc, revision, bytes, rx)) = &self.recovery.writing {
            let (doc, revision, bytes) = (*doc, *revision, *bytes);
            match rx.try_recv() {
                Ok(done) => {
                    self.recovery.writing = None;
                    self.recovery.saved.insert(doc, (revision, bytes));
                    if let Err(e) = done {
                        self.recovery.forget(doc);
                        self.recovery.failed = true;
                        self.session.log(LogLevel::Warning, format!("The recovery copies of the unsaved images could not be written: {e}"));
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.recovery.writing = None,
            }
        }
        let gone: Vec<u64> =
            self.recovery.saved.keys().chain(self.recovery.seen.keys()).copied().filter(|d| !self.session.is_modified(*d)).collect();
        for doc in gone {
            self.recovery.forget(doc);
        }
        if self.recovery.failed || self.engine_busy() {
            return;
        }
        let now = self.time;
        let mut due = None;
        for d in self.session.docs.iter().filter(|d| d.revision != d.clean_revision) {
            if self.recovery.saved.get(&d.id).is_some_and(|s| s.0 == d.revision) {
                continue;
            }
            let seen = self.recovery.seen.entry(d.id).or_insert((d.revision, now));
            if seen.0 != d.revision {
                *seen = (d.revision, now);
            }
            let left = seen.1 + QUIET - now;
            if left > 0.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left + 0.1));
            } else if due.is_none() {
                due = Some(d.id);
            }
        }
        // Not under the hands of the user: copying a large image takes a moment.
        if let Some(doc) = due {
            if ctx.input(|i| i.pointer.any_down() || i.pointer.time_since_last_movement() < 1.0) {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            } else {
                self.write_recovery(doc);
            }
        }
    }

    fn write_recovery(&mut self, doc: u64) {
        let Some(d) = self.session.doc(doc) else { return };
        let revision = d.revision;
        let bytes = (d.image.width() * d.image.height() * d.image.channels() * 4) as u64;
        let others: u64 = self.recovery.saved.iter().filter(|(k, _)| **k != doc).map(|(_, s)| s.1).sum();
        let free = self.recovery.root.as_deref().and_then(astrot_core::host::free_disk_bytes).unwrap_or(u64::MAX);
        let memory = astrot_core::host::available_memory_bytes().unwrap_or(u64::MAX);
        if others + bytes > BUDGET || free < KEEP_FREE + bytes || memory < 3 * bytes {
            // Not now: the image is looked at again after the next change, or in a while.
            self.recovery.seen.insert(doc, (revision, self.time + 60.0));
            return;
        }
        let (image, card) = (
            d.image.clone(),
            Card {
                title: d.title.clone(),
                path: d.path.clone(),
                top_down: d.image.meta.display_top_down,
                format: d.image.meta.source_format.unwrap_or_default(),
            },
        );
        let Some(dir) = self.recovery.folder() else {
            self.recovery.failed = true;
            return;
        };
        let (tx, rx) = channel();
        let repaint = self.repaint.clone();
        let spawned = std::thread::Builder::new().name("astrot-recovery".into()).spawn(move || {
            let _ = tx.send(write_copy(&dir, doc, &image, &card));
            if let Some(ctx) = repaint {
                ctx.request_repaint();
            }
        });
        if spawned.is_ok() {
            self.recovery.writing = Some((doc, revision, bytes, rx));
        }
    }

    fn offer_recovery(&mut self) {
        let names: Vec<String> = self.recovery.left.iter().flat_map(|d| copies(d)).map(|(_, c)| c.title).collect();
        let shown = names.iter().take(8).map(|n| format!("- {n}")).collect::<Vec<_>>().join("\n");
        let more = if names.len() > 8 { "\n..." } else { "" };
        self.message_box = Some(MessageBox {
            title: self.tr("Recover Images").to_string(),
            text: format!(
                "{}\n{shown}{more}\n\n{}",
                self.tr("The previous session ended unexpectedly. These images were not saved:"),
                self.tr("Recover opens them again; Discard deletes their copies for good; Later asks again at the next start.")
            ),
            buttons: vec![Answer::Recover, Answer::Discard, Answer::Later],
            topic: Topic::Recovery,
        });
    }

    pub(crate) fn recovery_answered(&mut self, answer: Answer) {
        let left = std::mem::take(&mut self.recovery.left);
        match answer {
            Answer::Recover => {
                for dir in left {
                    self.recover_folder(&dir);
                }
            }
            Answer::Discard => {
                for dir in left {
                    if let Err(e) = std::fs::remove_dir_all(&dir) {
                        self.session.log(LogLevel::Warning, format!("{}: {e}", dir.display()));
                    }
                }
            }
            _ => {}
        }
    }

    /// Opens the copies of `dir` as unsaved images and takes them over: the copies move to this
    /// session, so a second crash loses nothing.
    fn recover_folder(&mut self, dir: &Path) {
        let mut all = true;
        for (file, card) in copies(dir) {
            let loaded = astrot_core::catch_panic("load", || astrot_io::load_snapshot(&file));
            let image = match loaded {
                Ok(mut image) => {
                    image.meta.display_top_down = card.top_down;
                    image.meta.source_format = Some(card.format);
                    image
                }
                Err(e) => {
                    all = false;
                    self.session.log(LogLevel::Error, format!("{}: {e}", card.title));
                    continue;
                }
            };
            let bytes = (image.width() * image.height() * image.channels() * 4) as u64;
            let doc = self.session.add_image(card.title.clone(), image, None);
            if let Some(d) = self.session.docs.iter_mut().find(|d| d.id == doc) {
                d.path = card.path.clone();
            }
            self.show_doc(doc);
            self.session.log(LogLevel::Success, crate::l10n::t("Recovered image '%1'.").replace("%1", &card.title));
            if let Some(own) = self.recovery.folder() {
                let to = own.join(format!("{doc:06}.fit"));
                if std::fs::rename(&file, &to).is_ok() && std::fs::rename(file.with_extension("json"), to.with_extension("json")).is_ok() {
                    self.recovery.saved.insert(doc, (1, bytes));
                } else {
                    all = false;
                }
            }
        }
        if all {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_leaves_the_unsaved_images_to_the_next_session() {
        let root = std::env::temp_dir().join(format!("astrot-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut app = AstroTApp::new().without_splash();
        app.recovery.start(root.clone());
        let image = astrot_core::Image::from_planar(3, 2, 1, vec![0.0, 0.1, 0.2, 0.3, 1.5, -0.25]).unwrap();
        let mut image = image;
        image.meta.display_top_down = true;
        let doc = app.session.add_image("work.fit", image.clone(), None);
        app.write_recovery(doc);
        let (.., rx) = app.recovery.writing.take().unwrap();
        rx.recv().unwrap().unwrap();
        app.recovery.saved.insert(doc, (1, 24));
        assert!(abandoned(&root).is_empty(), "the folder of a living session is not offered");
        // the crash: the lock is let go, nothing is cleaned
        app.recovery.lock = None;

        let mut next = AstroTApp::new().without_splash();
        next.recovery.start(root.clone());
        assert_eq!(next.recovery.left.len(), 1);
        next.offer_recovery();
        assert!(next.message_box.as_ref().unwrap().text.contains("- work.fit"));
        next.recovery_answered(Answer::Recover);
        let d = next.session.docs.last().unwrap();
        assert_eq!((d.title.as_str(), d.image.data()), ("work.fit", image.data()));
        assert!(d.image.meta.display_top_down);
        assert!(next.session.is_modified(d.id), "it still waits to be saved");
        assert_eq!(copies(next.recovery.dir.as_ref().unwrap()).len(), 1, "the copy belongs to this session now");
        next.recovery.close();
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0, "a proper close leaves nothing");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
