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

//! The files of a workspace project, written and read on worker threads while the window goes on.
//! A save writes new files beside the ones of the last save, then the project file, and only then
//! removes what the project no longer uses: a save that fails or is stopped leaves the project as
//! it was. A state of the history the project already holds is not written again.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use serde_json::Value;

use crate::app::AstroTApp;
use crate::l10n::t;
use crate::session::LogLevel;
use crate::states::{Frame, State};
use crate::workspace::{ProjectStep, mask_file, write_snapshot};

/// The name, in the data folder, of the file that tells which project it belongs to.
const OWNER: &str = "project.txt";

pub(crate) enum Task {
    /// The image on the screen of a document, at a revision.
    Now {
        doc: u64,
        revision: u64,
        name: String,
        title: String,
    },
    Then {
        state: State,
        name: String,
        title: String,
    },
    Copy {
        from: PathBuf,
        name: String,
    },
    Read {
        name: String,
    },
}

enum Reply {
    Wrote(Option<String>),
    Read(String, Option<Frame>),
}

/// What a save needs once its files are written.
pub(crate) struct Saving {
    pub file: PathBuf,
    pub after: Option<ProjectStep>,
    pub stem: String,
    pub root: Value,
    /// Every file the project uses, and the ones this save writes.
    pub keep: HashSet<String>,
    pub written: Vec<String>,
    /// The documents, with the revision and the file of their image.
    pub docs: Vec<(u64, u64, String)>,
    pub states: Vec<(State, String)>,
    /// The windows and the images at the start: what changes meanwhile is not saved.
    pub layout: u64,
}

pub(crate) struct Loading {
    pub file: PathBuf,
    pub root: Value,
    pub sources: Vec<Option<PathBuf>>,
    pub frames: HashMap<String, Frame>,
}

pub(crate) enum Work {
    Save(Box<Saving>),
    Load(Box<Loading>),
}

pub(crate) struct ProjectJob {
    pub work: Work,
    pub dir: PathBuf,
    /// The tasks still to start, with the memory each takes.
    queue: VecDeque<(Task, u64)>,
    total: usize,
    done: usize,
    running: usize,
    flying: u64,
    tx: Sender<(u64, Reply)>,
    rx: Receiver<(u64, Reply)>,
    pub errors: Vec<String>,
    pub stop: bool,
}

impl std::fmt::Debug for ProjectJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectJob").field("dir", &self.dir).field("done", &self.done).field("total", &self.total).finish()
    }
}

impl ProjectJob {
    pub fn new(work: Work, dir: PathBuf, tasks: Vec<(Task, u64)>) -> Self {
        let (tx, rx) = channel();
        let total = tasks.len();
        Self { work, dir, queue: tasks.into(), total, done: 0, running: 0, flying: 0, tx, rx, errors: Vec::new(), stop: false }
    }

    fn finished(&self) -> bool {
        self.running == 0 && self.queue.is_empty()
    }

    fn take(&mut self, (bytes, reply): (u64, Reply)) {
        self.running -= 1;
        self.done += 1;
        self.flying = self.flying.saturating_sub(bytes);
        match reply {
            Reply::Wrote(error) => self.errors.extend(error),
            Reply::Read(name, frame) => {
                if let (Work::Load(l), Some(frame)) = (&mut self.work, frame) {
                    l.frames.insert(name, frame);
                }
            }
        }
    }
}

fn failed(title: &str, why: &str) -> String {
    t("Failed to save project snapshot for '%1': %2").replace("%1", title).replace("%2", why)
}

fn write_frame(dir: &Path, name: &str, frame: &Frame) -> astrot_core::Result<()> {
    write_snapshot(&dir.join(name), &frame.image)?;
    let Some(mask) = &frame.mask else { return Ok(()) };
    let mut layer = astrot_core::Image::from_samples(frame.image.width(), frame.image.height(), 1, mask.clone())?;
    layer.meta.display_top_down = frame.image.meta.display_top_down;
    write_snapshot(&dir.join(mask_file(name)), &layer)
}

fn run(dir: &Path, task: Task, now: Option<Frame>) -> Reply {
    let guarded = |f: &dyn Fn() -> astrot_core::Result<()>| astrot_core::catch_panic("project", f).map_err(|e| e.to_string());
    match task {
        Task::Now { name, title, .. } => {
            let why = now.map_or_else(
                || Err(t("The image changed while the project was being saved: save it again.").to_string()),
                |frame| guarded(&|| write_frame(dir, &name, &frame)),
            );
            Reply::Wrote(why.err().map(|e| failed(&title, &e)))
        }
        Task::Then { state, name, title } => {
            let why = match state.frame() {
                Some(frame) => guarded(&|| write_frame(dir, &name, &frame)),
                None => Err(t("This step cannot be read back from the disk.").to_string()),
            };
            Reply::Wrote(why.err().map(|e| failed(&title, &e)))
        }
        Task::Copy { from, name } => {
            let to = dir.join(&name);
            let made = to.parent().map_or(Ok(()), std::fs::create_dir_all);
            Reply::Wrote(made.and_then(|()| std::fs::copy(&from, &to)).err().map(|e| failed(&name, &e.to_string())))
        }
        Task::Read { name } => {
            let read = |file: String| astrot_core::catch_panic("project", || astrot_io::load_snapshot(dir.join(file))).ok();
            let frame = read(name.clone()).map(|image| {
                let mask = Some(mask_file(&name)).filter(|m| dir.join(m).is_file()).and_then(read);
                Frame { image, mask: mask.map(astrot_core::Image::into_samples) }
            });
            Reply::Read(name, frame)
        }
    }
}

// ---------------------------------------------------------------------- the data folder

fn same_file(a: &Path, b: &Path) -> bool {
    let full = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    a == b || full(a) == full(b)
}

pub(crate) fn owner_of(dir: &Path) -> Option<PathBuf> {
    std::fs::read_to_string(dir.join(OWNER)).ok().map(|s| PathBuf::from(s.trim())).filter(|p| !p.as_os_str().is_empty())
}

pub(crate) fn own(dir: &Path, file: &Path) -> std::io::Result<()> {
    astrot_core::atomic::save(dir.join(OWNER), format!("{}\n", file.display()))
}

/// The folder for the images of the project `file`: the one it already has, or a new one that no
/// other project uses. Two projects of the same name in two folders have a folder each.
pub(crate) fn data_dir_for(root: &Path, file: &Path, stem: &str) -> PathBuf {
    let named = std::fs::read_to_string(file).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let named = named.and_then(|v| v.get("snapshotDir").and_then(Value::as_str).map(PathBuf::from)).filter(|d| d.is_dir());
    if let Some(dir) = named {
        let mine = owner_of(&dir).is_none_or(|o| same_file(&o, file) || !o.is_file());
        if mine {
            return dir;
        }
    }
    let empty = |d: &Path| std::fs::read_dir(d).map_or(true, |mut it| it.next().is_none());
    (1..)
        .map(|n| root.join(if n == 1 { format!("{stem}_data") } else { format!("{stem}_{n}_data") }))
        .find(|d| empty(d) || owner_of(d).is_some_and(|o| same_file(&o, file)))
        .unwrap_or_else(|| root.join(format!("{stem}_data")))
}

// ---------------------------------------------------------------------- the running job

impl AstroTApp {
    /// Starts a job, or runs it here when nothing runs in the background.
    pub(crate) fn start_project_job(&mut self, job: ProjectJob) {
        self.project_job = Some(job);
        if !self.background_jobs {
            self.end_project_job();
        }
    }

    /// Every frame: the replies of the threads, the next tasks and the progress.
    pub(crate) fn pump_project(&mut self, ctx: &egui::Context) {
        if self.project_job.is_none() {
            return;
        }
        if self.project_step() {
            self.project_job_done();
        } else {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// Waits for the end of the job, before the program closes for example.
    pub(crate) fn end_project_job(&mut self) {
        while self.project_job.is_some() {
            if self.project_step() {
                self.project_job_done();
                return;
            }
            let Some(job) = self.project_job.as_mut() else { return };
            match job.rx.recv_timeout(Duration::from_secs(1)) {
                Ok(reply) => job.take(reply),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
            }
        }
    }

    /// Takes what has ended and starts what comes next; true at the end.
    fn project_step(&mut self) -> bool {
        let Some(mut job) = self.project_job.take() else { return true };
        while let Ok(reply) = job.rx.try_recv() {
            job.take(reply);
        }
        if job.stop || (!job.errors.is_empty() && matches!(job.work, Work::Save(_))) {
            job.done += job.queue.len();
            job.queue.clear();
        }
        let most = astrot_core::host::cores().min(8);
        // Large images go one at a time when the memory is short.
        let room = if job.queue.is_empty() { 0 } else { crate::states::free_memory() / 3 };
        while job.running < most {
            let fits = |bytes: u64| job.running == 0 || job.flying + bytes <= room;
            let Some((task, bytes)) = job.queue.pop_front_if(|(_, bytes)| fits(*bytes)) else { break };
            let now = match &task {
                Task::Now { doc, revision, .. } => self
                    .session
                    .doc(*doc)
                    .filter(|d| d.revision == *revision)
                    .map(|d| Frame { image: d.image.clone(), mask: d.mask.clone() }),
                _ => None,
            };
            let (dir, tx) = (job.dir.clone(), job.tx.clone());
            job.running += 1;
            job.flying += bytes;
            let work = Arc::new(std::sync::Mutex::new(Some((task, now))));
            let on_thread = work.clone();
            let thread = move || {
                let taken = on_thread.lock().ok().and_then(|mut w| w.take());
                if let Some((task, now)) = taken {
                    let _ = tx.send((bytes, run(&dir, task, now)));
                }
            };
            if std::thread::Builder::new().name("astrot-project".into()).spawn(thread).is_err()
                && let Some((task, now)) = work.lock().ok().and_then(|mut w| w.take())
            {
                let _ = job.tx.send((bytes, run(&job.dir, task, now)));
            }
        }
        let text = if matches!(job.work, Work::Save(_)) { "Saving the project..." } else { "Opening the project..." };
        self.live_progress = Some((text.to_string(), job.done as f32 / job.total.max(1) as f32));
        let finished = job.finished();
        self.project_job = Some(job);
        finished
    }

    fn project_job_done(&mut self) {
        self.live_progress = None;
        let Some(job) = self.project_job.take() else { return };
        let ProjectJob { work, dir, errors, stop, .. } = job;
        match work {
            Work::Save(s) => self.project_saved(*s, &dir, errors, stop),
            Work::Load(_) if stop => self.session.log(LogLevel::Warning, t("The project was not opened: the operation was stopped.")),
            Work::Load(l) => self.project_restore(*l, &dir),
        }
    }
}
