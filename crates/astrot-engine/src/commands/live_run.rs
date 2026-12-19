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
// This file is original AstroT code: no code of another suite is incorporated
// in it.
// -----------------------------------------------------------------------------

//! The polling loop of `start_ls -watch_files`, shared by every frontend.
//!
//! `start_ls` with `-watch_files` registers a watcher and returns at once; a
//! frontend that wants the files stacked calls [`Engine::poll_live_stack`] until
//! the session stops. [`run_live_loop`] is that loop, built on `poll_live_stack`:
//! the CLI runs it inside the command line (`exec`, `script`), the live stacking
//! window of the UI runs it on its worker thread, and both stop it through
//! [`LiveStackControl`] (from the window, or from Ctrl+C on the CLI).
//!
//! The loop logs its own stop (`Live stacking stopped.`) and leaves the session
//! in the engine: `stop_ls` reports the counters once, when the caller asks.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use astrot_core::Error;

use crate::Engine;

/// How often the watcher directory is scanned while no frame is ready.
pub(crate) const POLL_EVERY: Duration = Duration::from_millis(250);

/// The code of [`LiveStackControl::error_code`] while a frame of the session was refused.
pub const LIVE_ERROR_FILE: usize = 1;

/// The code of [`LiveStackControl::error_code`] when the session ended on a directory error.
pub const LIVE_ERROR_SESSION: usize = 2;

/// Shared state between the loop and the frontend that watches it.
///
/// The atomics are updated on every poll and need no lock; the text of an error
/// is a `Mutex<Option<String>>` because it is written once per error, not per
/// frame. A frontend keeps a clone of the `Arc` the engine owns.
#[derive(Debug, Default)]
pub struct LiveStackControl {
    stop: AtomicBool,
    done: AtomicBool,
    count: AtomicUsize,
    rejected: AtomicUsize,
    seen: AtomicUsize,
    last_error: AtomicUsize,
    error_text: Mutex<Option<String>>,
    /// The frames of the session with their measures, as the loop last copied them.
    history: Mutex<Vec<crate::LiveFrame>>,
    /// The running stack (or the colour image of the filters) after the last stacked frame, until
    /// the frontend takes it.
    image: Mutex<Option<astrot_core::Image>>,
}

impl LiveStackControl {
    /// Ask the loop to stop at its next poll (the Stop button, Ctrl+C).
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Whether a stop was requested.
    #[must_use]
    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Whether the loop exited.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.done.load(Ordering::SeqCst)
    }

    /// The frames of the running stack (`count` of the session).
    #[must_use]
    pub fn frames(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    /// The frames refused by the registration.
    #[must_use]
    pub fn rejected(&self) -> usize {
        self.rejected.load(Ordering::SeqCst)
    }

    /// The files the loop handled so far.
    #[must_use]
    pub fn seen(&self) -> usize {
        self.seen.load(Ordering::SeqCst)
    }

    /// The code of the last problem ([`LIVE_ERROR_FILE`], [`LIVE_ERROR_SESSION`], 0 = none).
    #[must_use]
    pub fn error_code(&self) -> usize {
        self.last_error.load(Ordering::SeqCst)
    }

    /// The text of the last problem.
    #[must_use]
    pub fn error(&self) -> Option<String> {
        self.error_text.lock().ok().and_then(|g| g.clone())
    }

    /// The frames of the session so far, with their measures and what happened to them.
    #[must_use]
    pub fn history(&self) -> Vec<crate::LiveFrame> {
        self.history.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// The stack published since the last call, taken once.
    #[must_use]
    pub fn take_image(&self) -> Option<astrot_core::Image> {
        self.image.lock().ok().and_then(|mut g| g.take())
    }

    fn publish_history(&self, frames: &[crate::LiveFrame]) {
        if let Ok(mut g) = self.history.lock()
            && g.len() != frames.len()
        {
            *g = frames.to_vec();
        }
    }

    fn publish_image(&self, image: &astrot_core::Image) {
        if let Ok(mut g) = self.image.lock() {
            *g = Some(image.clone());
        }
    }

    fn begin(&self) {
        self.stop.store(false, Ordering::SeqCst);
        self.done.store(false, Ordering::SeqCst);
        self.count.store(0, Ordering::SeqCst);
        self.rejected.store(0, Ordering::SeqCst);
        self.seen.store(0, Ordering::SeqCst);
        self.last_error.store(0, Ordering::SeqCst);
        if let Ok(mut g) = self.error_text.lock() {
            *g = None;
        }
        if let Ok(mut g) = self.history.lock() {
            g.clear();
        }
        if let Ok(mut g) = self.image.lock() {
            *g = None;
        }
    }

    fn publish(&self, frames: usize, rejected: usize) {
        self.count.store(frames, Ordering::SeqCst);
        self.rejected.store(rejected, Ordering::SeqCst);
    }

    fn fail(&self, code: usize, text: String) {
        self.last_error.store(code, Ordering::SeqCst);
        if let Ok(mut g) = self.error_text.lock() {
            *g = Some(text);
        }
    }

    fn clear_error(&self) {
        self.last_error.store(0, Ordering::SeqCst);
        if let Ok(mut g) = self.error_text.lock() {
            *g = None;
        }
    }

    fn end(&self) {
        self.done.store(true, Ordering::SeqCst);
    }
}

/// The words of a command line with every run of spaces, tabs and line breaks
/// collapsed to one space. The engine compares options with `-rotate` and
/// `-dark=x` literally, so a wrapped line must not reach the parser as two words
/// of an option (`-dark=\n x.fit`).
fn clean_words(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut space = false;
    for c in line.chars() {
        if c.is_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    out
}

/// The command that follows `start_ls -watch_files` on the same line, if any.
///
/// The line is first squeezed by [`clean_words`], so a line broken over several
/// lines reads like one. The words after `start_ls` that are known commands are
/// returned (`stop_ls` after the opening of a session, on the same line or on the
/// next one); the options of `start_ls` are skipped by their leading `-`.
#[must_use]
pub fn deferred_command(engine: &crate::Engine, line: &str) -> Option<String> {
    let rest = clean_words(line);
    let lower = rest.to_ascii_lowercase();
    let at = lower.find("start_ls")?;
    let after = rest.get(at + "start_ls".len()..)?;
    let mut found: Vec<String> = Vec::new();
    for word in after.split(' ') {
        if word.is_empty() || word.starts_with('-') {
            continue;
        }
        // A command or an alias of the engine (`stop_ls`...), or the words that end a session.
        let canonical = engine.find(word).map(|spec| spec.name);
        let known = canonical.is_some() || matches!(word.to_ascii_lowercase().as_str(), "exit" | "stop");
        if known {
            found.push(word.to_string());
        }
    }
    (!found.is_empty()).then(|| found.join(" "))
}

/// Stack the files of a `start_ls -watch_files` session until the session stops.
///
/// The engine is moved to the loop thread and returned to the caller. `stop`
/// (a clone of the control the engine owns) ends the loop between two polls, the
/// counters of the session are published as frames are stacked, and every
/// message is forwarded to `log` as it happens and kept in `messages` (the
/// caller prints the ones it did not log itself; pass an empty closure to keep
/// them all). A poll that fails on the directory ends the session with an error.
pub(crate) fn run_live_loop(
    engine: Engine,
    stop: &LiveStackControl,
    mut log: impl FnMut(&str),
    messages: &mut Vec<String>,
) -> (Engine, Option<Error>) {
    let test_limit =
        std::env::var("ASTROT_LIVE_TEST_MS").ok().and_then(|v| v.parse::<u64>().ok()).filter(|ms| *ms > 0).map(Duration::from_millis);
    let started = Instant::now();
    stop.begin();
    let mut engine = engine;
    let mut failure = None;
    loop {
        if stop.stop_requested() || engine.exit_requested {
            log("Live stacking stopped.");
            break;
        }
        if test_limit.is_some_and(|limit| started.elapsed() >= limit) {
            log("The test run stopped the live stacking.");
            break;
        }
        match engine.poll_live_stack() {
            Ok(None) => {}
            Ok(Some(out)) => {
                if let Some(state) = engine.live_stack_state.as_ref() {
                    // a frame that joined a stack changes the image: the frontend shows it
                    if state.count != stop.frames()
                        && let Some(image) = engine.image.as_ref()
                    {
                        stop.publish_image(image);
                    }
                    stop.publish(state.count, state.rejected);
                    stop.publish_history(&state.history);
                }
                stop.seen.fetch_add(1, Ordering::SeqCst);
                let refused = out.data.as_ref().and_then(|d| d.get("error")).and_then(|e| e.as_str()).map(str::to_string);
                match refused {
                    Some(text) => stop.fail(LIVE_ERROR_FILE, text),
                    None => stop.clear_error(),
                }
                for m in out.messages {
                    log(&m);
                    messages.push(m);
                }
            }
            Err(err) => {
                stop.fail(LIVE_ERROR_SESSION, err.to_string());
                let text = format!("Live stacking stopped: {err}");
                log(&text);
                stop.end();
                failure = Some(err);
                return (engine, failure);
            }
        }
        if engine.live_stack_state.is_none() {
            break;
        }
        std::thread::sleep(POLL_EVERY);
    }
    if let Some(state) = engine.live_stack_state.as_ref() {
        stop.publish(state.count, state.rejected);
        stop.publish_history(&state.history);
    }
    stop.end();
    (engine, failure)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_rest_of_a_wrapped_line_is_read_as_one_line() {
        assert_eq!(clean_words("  stop_ls\n   "), "stop_ls");
        assert_eq!(clean_words("start_ls -watch_files\n    -dark=a.fit stop_ls"), "start_ls -watch_files -dark=a.fit stop_ls");
        assert_eq!(clean_words("a\tb\r\nc"), "a b c");
    }

    #[test]
    fn the_command_after_the_opening_of_a_session_is_recovered() {
        let e = crate::Engine::new();
        // `stop_ls` typed after the options, on the same line or on the next one.
        assert_eq!(deferred_command(&e, "start_ls -watch_files stop_ls").as_deref(), Some("stop_ls"));
        assert_eq!(deferred_command(&e, "start_ls -watch_files\nstop_ls").as_deref(), Some("stop_ls"));
        assert_eq!(deferred_command(&e, "start_ls -watch_files -dark=d.fit exit").as_deref(), Some("exit"));
        // The frame paths of a normal session and its options are not commands.
        assert_eq!(deferred_command(&e, "start_ls -watch_files -dark=D:/data/d.fit -flat=f.fit"), None);
        assert_eq!(deferred_command(&e, "start_ls"), None);
        assert_eq!(deferred_command(&e, "livestack f1.fit"), None);
    }

    #[test]
    fn the_control_publishes_and_clears_its_errors() {
        let c = LiveStackControl::default();
        assert!(!c.is_done() && c.error().is_none());
        c.publish(3, 1);
        assert_eq!((c.frames(), c.rejected()), (3, 1));
        c.fail(LIVE_ERROR_FILE, "frame refused".into());
        assert_eq!(c.error_code(), LIVE_ERROR_FILE);
        assert_eq!(c.error().as_deref(), Some("frame refused"));
        c.clear_error();
        assert_eq!(c.error_code(), 0);
        assert!(c.error().is_none());
        c.request_stop();
        assert!(c.stop_requested());
        c.begin();
        assert!(!c.stop_requested(), "a new session starts unstopped");
        assert_eq!((c.frames(), c.rejected()), (0, 0));
        c.end();
        assert!(c.is_done());
    }
}
