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

//! Command lines on a worker thread: scripts, the command line and the sequence windows run one
//! line at a time with the engine lent out, so the interface keeps answering and shows the live
//! log (log lines in the console and in the window that asked, progress in a bar) while they work.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use astrot_core::live::{self, Kind};
use astrot_core::{Error, Result as CoreResult, catch_panic, stop};
use astrot_engine::{Engine, Outcome};

use crate::app::AstroTApp;
use crate::session::{LineStart, LineWork, LogLevel};
use crate::state::WindowKind;

/// The line that closes an operation the user has stopped.
pub(crate) const STOPPED: &str = "Stopped by the user.";
/// The same as the end of a job reports it to its window.
pub(crate) const STOPPED_LINE: &str = "error: operation canceled";

static QUEUE: Mutex<Vec<(Kind, String)>> = Mutex::new(Vec::new());

/// The desktop window receives the live log: what the workers print waits here for the next frame.
pub fn install_live_log(ctx: egui::Context) {
    live::install(move |kind, line| {
        if let Ok(mut q) = QUEUE.lock() {
            q.push((kind, line.to_string()));
        }
        ctx.request_repaint();
    });
}

fn drain_queue() -> Vec<(Kind, String)> {
    QUEUE.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
}

/// `text, 12.34%` or `12.34%`: the text, when there is one, and the fraction.
fn parse_progress(line: &str) -> Option<(Option<String>, f32)> {
    let (text, value) = match line.rsplit_once(", ") {
        Some((t, v)) => (Some(t.trim().to_string()), v),
        None => (None, line),
    };
    let percent = value.trim().strip_suffix('%')?.parse::<f32>().ok()?;
    Some((text, (percent / 100.0).clamp(0.0, 1.0)))
}

/// What to run when a job ends: the messages still in the outcomes of its lines, `error: ...` for
/// a failed line (the last one).
type JobDone = Box<dyn FnOnce(&mut AstroTApp, Vec<String>)>;

struct RunningLine {
    rx: Receiver<(Engine, CoreResult<Outcome>)>,
    work: LineWork,
    line: String,
    number: usize,
}

/// The lines of a job and the line on the worker thread.
pub(crate) struct LineJob {
    lines: VecDeque<(usize, String)>,
    running: Option<RunningLine>,
    /// The window that shows the log of the job.
    pub(crate) window: Option<u64>,
    /// Commands on the active image (the console) or without one (the sequence windows).
    active_doc: bool,
    /// The image the lines run on, when it is a given one.
    on: Option<u64>,
    /// The image a script works on: the one its last line opened or changed, whichever window is in
    /// front; the active one until a line names it.
    doc: Option<u64>,
    /// A whole script: its end is reported as the reference reports it.
    script: bool,
    started: std::time::Instant,
    out: Vec<String>,
    failed: bool,
    /// A stop was asked.
    stopped: bool,
    /// The working folder at the start: a script that stops halfway goes back to it.
    home: std::path::PathBuf,
    done: Option<JobDone>,
}

impl LineJob {
    /// The job answers a call of the script console, which reads all that it printed.
    fn of_script_console(&self) -> bool {
        self.window.is_none() && self.done.is_some()
    }
}

impl std::fmt::Debug for LineJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LineJob").field("left", &self.lines.len()).field("window", &self.window).finish()
    }
}

/// The lines of a parsed script, as the command line would read them, with its comments in place.
pub(crate) fn script_lines(text: &str) -> astrot_core::Result<Vec<(usize, String)>> {
    let raw: Vec<&str> = text.lines().collect();
    let mut next_raw = 0usize;
    let mut out = Vec::new();
    let comments = |out: &mut Vec<(usize, String)>, from: &mut usize, to: usize| {
        for (k, l) in raw.iter().enumerate().take(to).skip(*from) {
            if l.trim_start().starts_with('#') {
                out.push((k + 1, l.trim().to_string()));
            }
        }
        *from = to;
    };
    for l in astrot_engine::parse_script(text)? {
        comments(&mut out, &mut next_raw, l.number);
        out.push((l.number, astrot_engine::words::join(&l.words)));
    }
    comments(&mut out, &mut next_raw, raw.len());
    Ok(out)
}

impl AstroTApp {
    /// The engine remembers its preferences; the Settings window shows what a command changed.
    pub fn remember_preferences(&mut self) {
        self.session.engine.enable_preferences();
        self.sync_settings_from_engine();
    }

    /// `set16bits`, `set32bits` and `setext` change the same values as the Settings window.
    pub(crate) fn sync_settings_from_engine(&mut self) {
        use crate::settings::SaveBits;
        let bits = if self.session.engine.save_format == astrot_core::SampleFormat::U16 { SaveBits::Bits16 } else { SaveBits::Bits32F };
        if self.settings.save_format != bits || self.settings.fits_ext != self.session.engine.fits_ext {
            self.settings.save_format = bits;
            self.settings.fits_ext = self.session.engine.fits_ext.clone();
            if let Err(err) = self.settings.save() {
                self.session.log(LogLevel::Warning, format!("the settings could not be saved: {err}"));
            }
        }
    }

    /// A tool or a job of lines holds the engine.
    pub(crate) fn engine_busy(&self) -> bool {
        self.job.is_some() || self.line_job.is_some() || self.continuum_job.is_some() || self.project_job.is_some()
    }

    /// Asks what runs on the worker thread to stop, and leaves out the lines still to run.
    pub(crate) fn stop_work(&mut self) {
        if !self.engine_busy() {
            return;
        }
        if let Some(job) = self.project_job.as_mut() {
            job.stop = true;
            return;
        }
        if let Some(job) = self.line_job.as_mut() {
            job.lines.clear();
            job.stopped = true;
        }
        if stop::requested() {
            return;
        }
        stop::request();
        self.session.log(LogLevel::Warning, "Stopping...");
    }

    /// The Stop button of the running operation; it waits, disabled, for the work to end.
    pub(crate) fn stop_button(&mut self, ui: &mut egui::Ui, name: &str) {
        let asked = stop::requested() || self.project_job.as_ref().is_some_and(|j| j.stop);
        let label = crate::l10n::t(if asked { "Stopping..." } else { "Stop" });
        let r = ui
            .add_enabled(!asked, egui::Button::new(label))
            .on_hover_text(crate::l10n::t("Stops the operation: the frames in hand are finished, the files already written stay."));
        self.note_rect(name, r.rect);
        if r.clicked() {
            self.stop_work();
        }
    }

    /// Whether the job on the worker thread belongs to `window`.
    pub(crate) fn runs_for(&self, window: u64) -> bool {
        self.line_job.as_ref().is_some_and(|j| j.window == Some(window))
    }

    /// Run a script on the worker thread, its log going to `window` too.
    pub(crate) fn start_script(&mut self, window: Option<u64>, lines: Vec<(usize, String)>) {
        self.start_lines(window, lines, None, true, true, None);
    }

    /// One line of the command line on the worker thread.
    pub(crate) fn start_console_line(&mut self, line: String) {
        self.start_lines(None, vec![(1, line)], None, true, false, None);
    }

    /// The lines of a sequence window: on the worker thread on the desktop, here otherwise, and
    /// then `done` with the messages left and `error: ...` for the line that failed.
    pub(crate) fn run_lines_then(&mut self, window: u64, lines: Vec<String>, done: impl FnOnce(&mut AstroTApp, Vec<String>) + 'static) {
        if self.background_jobs {
            let numbered = lines.into_iter().enumerate().map(|(i, l)| (i + 1, l)).collect();
            self.start_lines(Some(window), numbered, None, false, false, Some(Box::new(done)));
        } else {
            let out = crate::seqtools::run_lines(self, &lines);
            done(self, out);
        }
    }

    /// One line of the window `window` on the image `doc`, as [`Self::run_lines_then`].
    pub(crate) fn run_line_on(&mut self, window: u64, doc: u64, line: String, done: impl FnOnce(&mut AstroTApp, Vec<String>) + 'static) {
        if self.background_jobs {
            self.start_lines(Some(window), vec![(1, line)], Some(doc), false, false, Some(Box::new(done)));
        } else {
            let out = match self.session.exec_line(Some(doc), &line) {
                Ok((_, o)) => o.messages,
                Err(e) => vec![format!("error: {e}")],
            };
            done(self, out);
        }
    }

    /// A line of the script console on the image `doc`: `done` gets every line it printed.
    pub(crate) fn run_line_for_script(&mut self, doc: Option<u64>, line: String, done: impl FnOnce(&mut AstroTApp, Vec<String>) + 'static) {
        self.start_lines(None, vec![(1, line)], doc, false, false, Some(Box::new(done)));
    }

    /// Whether the work on the worker thread belongs to the script console.
    pub(crate) fn runs_for_script(&self) -> bool {
        self.line_job.as_ref().is_some_and(LineJob::of_script_console)
            || self.continuum_job.as_ref().is_some_and(|j| j.window == crate::continuumjob::SCRIPT)
    }

    fn start_lines(
        &mut self,
        window: Option<u64>,
        lines: Vec<(usize, String)>,
        on: Option<u64>,
        active_doc: bool,
        script: bool,
        done: Option<JobDone>,
    ) {
        if self.engine_busy() {
            self.session.log(LogLevel::Warning, "Another command is running: wait for it to finish.");
            return;
        }
        stop::clear();
        self.line_job = Some(LineJob {
            lines: lines.into(),
            running: None,
            window,
            active_doc,
            on,
            doc: None,
            script,
            started: std::time::Instant::now(),
            out: Vec::new(),
            failed: false,
            stopped: false,
            home: self.session.engine.cwd.clone(),
            done,
        });
        self.next_line();
    }

    /// A line of the log of a job that runs in a window: in the window, and like every line of
    /// AstroT in the main console and in the log file too.
    fn job_log(&mut self, window: Option<u64>, kind: &str, line: &str) {
        let Some(id) = window else { return };
        let level = match kind {
            "error" => LogLevel::Error,
            "warn" => LogLevel::Warning,
            "ok" => LogLevel::Success,
            _ => LogLevel::Info,
        };
        self.session.log(level, line.to_string());
        let Some(w) = self.state.window_mut(id) else { return };
        match &mut w.kind {
            WindowKind::ScriptRunner(f) => f.log.push((kind.to_string(), line.to_string())),
            WindowKind::Stacking(f) => f.log.push(line.to_string()),
            WindowKind::Preprocessing(f) => f.log.push(line.to_string()),
            WindowKind::PlanetStacking(f) => f.log.push(line.to_string()),
            WindowKind::Registration(f) => f.log.push(line.to_string()),
            WindowKind::Batch(f) => f.log.push(line.to_string()),
            WindowKind::Nights(f) => f.log.push(line.to_string()),
            WindowKind::SortFrames(f) => f.log.push(line.to_string()),
            WindowKind::LightCurve(f) => f.log.push(line.to_string()),
            WindowKind::Solar(f) => f.log.push(line.to_string()),
            WindowKind::Moving(f) => f.log.push(line.to_string()),
            WindowKind::Period(f) => f.log.push(line.to_string()),
            _ => {}
        }
    }

    /// The lines the workers printed since the last frame.
    pub(crate) fn pump_live_log(&mut self) {
        let window = self.line_job.as_ref().and_then(|j| j.window);
        // What a tool still prints between the close of its window and its end is not shown.
        let closed = self.job.as_ref().is_some_and(|j| j.closed)
            || window.is_some_and(|w| self.state.window(w).is_none())
            || self
                .continuum_job
                .as_ref()
                .is_some_and(|j| j.window != crate::continuumjob::SCRIPT && self.state.window(j.window).is_none());
        for (kind, line) in drain_queue() {
            if closed {
                continue;
            }
            match kind {
                Kind::Progress => {
                    if let Some((text, fraction)) = parse_progress(&line) {
                        let text = text.or_else(|| self.live_progress.as_ref().map(|p| p.0.clone())).unwrap_or_default();
                        self.live_progress = Some((text, fraction));
                    }
                }
                Kind::Rewrite | Kind::RewriteEnd if window.is_none() => self.session.log_rewrite(line, kind == Kind::RewriteEnd),
                Kind::Rewrite => {}
                Kind::Log | Kind::Raw | Kind::RewriteEnd => {
                    if let Some(job) = self.job.as_ref().filter(|j| crate::tstar_dialogs::keeps_log(&j.command))
                        && let Some(entry) = self.tool_results.get_mut(&job.window)
                    {
                        entry.log.push(line.clone());
                    }
                    if let Some(job) = self.line_job.as_mut().filter(|j| j.of_script_console()) {
                        job.out.push(line.clone());
                    }
                    // A tool with its own console keeps its log there.
                    if window.is_some() {
                        self.job_log(window, "info", &line);
                    } else {
                        self.session.log(LogLevel::Info, line);
                    }
                }
            }
        }
    }

    /// The line on the worker thread, once it is done, and the next one.
    pub(crate) fn pump_line_job(&mut self, ctx: &egui::Context) {
        let Some(job) = self.line_job.as_mut() else { return };
        let Some(run) = job.running.as_ref() else { return };
        match run.rx.try_recv() {
            Ok((engine, result)) => {
                let Some(run) = job.running.take() else { return };
                self.pump_live_log();
                self.session.restore_engine(engine);
                let result = self.session.finish_line(run.work, result);
                self.sync_settings_from_engine();
                self.line_done(&run.line, run.number, result);
                self.next_line();
                ctx.request_repaint();
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Err(TryRecvError::Disconnected) => {
                self.session.log(LogLevel::Error, "The command stopped without a result.");
                if let Some(j) = self.line_job.as_mut() {
                    j.running = None;
                    j.failed = true;
                    j.lines.clear();
                }
                self.next_line();
            }
        }
    }

    fn line_done(&mut self, line: &str, number: usize, result: CoreResult<(Option<u64>, Outcome)>) {
        let window = self.line_job.as_ref().and_then(|j| j.window);
        let mut left = Vec::new();
        let stopped = matches!(result, Err(Error::Cancelled));
        if let (Ok((doc, _)), Some(job)) = (&result, self.line_job.as_mut()) {
            job.doc = doc.or(job.doc);
        }
        let finished = match result {
            Err(Error::Cancelled) => Err(Error::Cancelled.to_string()),
            result => self.line_outcome(line, result, Some(&mut left)),
        };
        for m in &left {
            self.job_log(window, "info", m);
        }
        let script = self.line_job.as_ref().is_some_and(|j| j.script);
        if stopped {
            if window.is_some() {
                self.job_log(window, "warn", STOPPED);
            } else {
                self.session.log(LogLevel::Warning, STOPPED);
            }
        } else if let Err(e) = &finished {
            self.job_log(window, "error", &format!("Script failed: {e} (line {number})"));
            if script && window.is_none() {
                self.session.log(LogLevel::Error, format!("Script stopped at line {number}: {e}"));
            }
        }
        if let Some(j) = self.line_job.as_mut() {
            if j.of_script_console() {
                j.out.append(&mut left);
            }
            // The window has shown them already: the end of the job only needs the failure.
            if let Err(e) = finished {
                j.out.push(format!("error: {e}"));
                j.failed = true;
                j.lines.clear();
            }
        }
    }

    /// Start the next line, or end the job. Lines that do not need the worker finish here.
    fn next_line(&mut self) {
        loop {
            let Some(job) = self.line_job.as_mut() else { return };
            let Some((number, line)) = job.lines.pop_front() else { break };
            let window = job.window;
            let active_doc = job.active_doc;
            let script = job.script;
            let own = job.on.or(job.doc.filter(|_| script));
            // The console of the reference shows the comments of a script as it reaches them.
            if script && line.starts_with('#') {
                if window.is_some() {
                    self.job_log(window, "info", &line);
                } else {
                    self.session.log(LogLevel::Info, line);
                }
                continue;
            }
            if script {
                let name = line.split_whitespace().next().unwrap_or_default().to_string();
                if window.is_some() {
                    self.job_log(window, "info", &format!("Running command: {name}"));
                } else {
                    self.session.log(LogLevel::Info, format!("Running command: {name}"));
                }
            } else if !job.of_script_console() {
                self.session.log(LogLevel::Action, format!("> {line}"));
            }
            let doc = own.filter(|d| self.session.doc(*d).is_some()).or_else(|| if active_doc { self.state.active_doc() } else { None });
            match self.session.begin_line(doc, &line) {
                Ok(LineStart::Done(doc, out)) => self.line_done(&line, number, Ok((doc, out))),
                Err(e) => self.line_done(&line, number, Err(e)),
                Ok(LineStart::Work(mut work)) => {
                    if script {
                        work.in_place();
                    }
                    let (tx, rx) = channel();
                    let mut engine = self.session.lend_engine();
                    let worker = work.clone();
                    let ctx = self.repaint.clone();
                    let spawned = std::thread::Builder::new().name("astrot-line".into()).spawn(move || {
                        let result = stop::run(|| catch_panic("command", || worker.run(&mut engine))).unwrap_or(Err(Error::Cancelled));
                        let _ = tx.send((engine, result));
                        if let Some(ctx) = ctx {
                            ctx.request_repaint();
                        }
                    });
                    if let Err(e) = spawned {
                        self.session.log(LogLevel::Error, format!("The worker thread could not start: {e}"));
                        self.line_job = None;
                        return;
                    }
                    if let Some(j) = self.line_job.as_mut() {
                        j.running = Some(RunningLine { rx, work, line, number });
                    }
                    return;
                }
            }
        }
        // No line left.
        self.pump_live_log();
        let Some(mut job) = self.line_job.take() else { return };
        if job.stopped && !job.failed {
            // the stop came while the last line ended: what follows it does not run either
            job.failed = true;
            job.out.push(format!("error: {}", Error::Cancelled));
        }
        self.live_progress = None;
        if job.failed {
            self.session.engine.cwd = job.home.clone();
        }
        if job.script && !job.failed {
            let total = live::format_time_diff(job.started.elapsed().as_secs_f64());
            if job.window.is_some() {
                self.job_log(job.window, "ok", "Script execution finished successfully.");
                self.job_log(job.window, "ok", &format!("Total execution time: {total}"));
            } else {
                self.session.log(LogLevel::Success, "Script execution finished successfully.");
                self.session.log(LogLevel::Info, format!("Total execution time: {total}"));
            }
        }
        if let Some(done) = job.done.take() {
            done(self, job.out);
        }
    }
}

/// Held by the tests that run work on the worker thread: the program has one operation at a time
/// and one signal to stop it, the tests run side by side.
#[cfg(test)]
pub(crate) fn one_operation() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_are_read_as_the_console_writes_them() {
        assert_eq!(parse_progress("12.34%"), Some((None, 0.1234)));
        assert_eq!(parse_progress("Converting files, 50.00%"), Some((Some("Converting files".into()), 0.5)));
        assert_eq!(parse_progress(", 100.00%"), Some((Some(String::new()), 1.0)));
        assert_eq!(
            parse_progress("Global star registration. Processing image 3 (a, b.fit), 25.00%"),
            Some((Some("Global star registration. Processing image 3 (a, b.fit)".into()), 0.25))
        );
        assert_eq!(parse_progress("no number"), None);
    }
}
