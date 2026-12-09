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

//! Ctrl+C on the headless front end: the first signal stops the polling loop of
//! `start_ls -watch_files` (the session is closed cleanly, the running stack left
//! on disk), a second one with no session running ends the process as usual.
//!
//! A signal handler may only call async-signal-safe functions, and the Rust
//! library has no API for that; on Unix the handler is installed with `sigaction`
//! through libc and only stores into a `static AtomicBool`. Windows installs the
//! console control handler, which the runtime runs on its own thread.
//!
//! This module is the single exception to `forbid(unsafe_code)` of the binary:
//! the whole body of the two platform modules is scanned here, and nothing else
//! in the crate may use `unsafe`.

use std::sync::atomic::{AtomicBool, Ordering};

/// Set by the signal handler; polled by the live stacking loop and by the waits.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);
/// Whether the handler is installed (only then does Ctrl+C stop a loop).
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// The control of the running `start_ls -watch_files` session, if any.
static LIVE: std::sync::Mutex<Option<std::sync::Arc<astrot_engine::LiveStackControl>>> = std::sync::Mutex::new(None);

/// Whether Ctrl+C was pressed since the last [`clear`]. A frontend that only
/// wants to notice the interrupt (rather than be stopped by a session) polls it.
#[must_use]
#[allow(dead_code)]
pub fn interrupted() -> bool {
    INSTALLED.load(Ordering::SeqCst) && INTERRUPTED.load(Ordering::SeqCst)
}

/// Forget the previous interrupt (the command that received it has handled it).
pub fn clear() {
    INTERRUPTED.store(false, Ordering::SeqCst);
}

/// Register the session whose loop Ctrl+C must stop (`None` when it ends).
pub fn watch_session(control: Option<std::sync::Arc<astrot_engine::LiveStackControl>>) {
    if let Ok(mut g) = LIVE.lock() {
        *g = control;
    }
}

/// Ask the loop of the running session to stop, without ever blocking: the
/// console handler of Windows runs on a thread of the system, and a signal
/// handler must not wait for a lock.
#[cfg_attr(not(windows), allow(dead_code))]
fn stop_session_now() -> bool {
    match LIVE.try_lock() {
        Ok(g) => match g.as_ref() {
            Some(c) => {
                c.request_stop();
                true
            }
            None => false,
        },
        Err(_) => true,
    }
}

/// The Unix registration: the only `unsafe` code of the binary (see the module docs).
#[cfg(unix)]
#[allow(unsafe_code)]
mod imp {
    use super::*;

    /// `SA_RESTART`: the interrupted system calls resume, so the poll keeps its cadence.
    const SA_RESTART: i32 = 0x2000;

    /// The handler of SIGINT: it records the interrupt and nothing else. The
    /// front end polls [`super::interrupted`] on its own thread and asks the
    /// session to stop, so the handler stays async-signal-safe (one atomic store).
    extern "C" fn on_sigint(_signal: i32) {
        INTERRUPTED.store(true, Ordering::SeqCst);
    }

    /// Install the handler; idempotent.
    pub fn install() -> Result<String, String> {
        if INSTALLED.load(Ordering::SeqCst) {
            return Ok("SIGINT handler already installed".into());
        }
        // SAFETY: `sigaction` is called with a valid handler and a zeroed mask; the
        // handler only stores an atomic flag.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_sigint as *const () as usize;
            action.sa_flags = SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            if libc::sigaction(libc::SIGINT, std::ptr::addr_of!(action), std::ptr::null_mut()) != 0 {
                return Err(format!("sigaction(SIGINT) failed: {}", std::io::Error::last_os_error()));
            }
        }
        INSTALLED.store(true, Ordering::SeqCst);
        Ok("SIGINT handler installed".into())
    }
}

/// The Windows registration: an FFI call and a callback that only stores flags.
#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use super::*;

    /// The console control handler: Ctrl+C and Ctrl+Break. The handler of a
    /// console runs on a thread of the system, not in asynchronous signal
    /// context, so it may set the flag and ask the session to stop without
    /// waiting (`try_lock`).
    extern "system" fn on_ctrl(kind: u32) -> i32 {
        if kind == 0 || kind == 1 {
            INTERRUPTED.store(true, Ordering::SeqCst);
            if stop_session_now() {
                // The loop closes the session and exits normally.
                return 1;
            }
        }
        0
    }

    /// Install the handler; idempotent.
    pub fn install() -> Result<String, String> {
        if INSTALLED.load(Ordering::SeqCst) {
            return Ok("console control handler already installed".into());
        }
        // SAFETY: the handler has the signature of `PHANDLER_ROUTINE` and returns.
        let ok = unsafe { SetConsoleCtrlHandler(Some(on_ctrl), 1) };
        if ok == 0 {
            return Err("SetConsoleCtrlHandler failed".into());
        }
        INSTALLED.store(true, Ordering::SeqCst);
        Ok("console control handler installed".into())
    }

    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<extern "system" fn(u32) -> i32>, add: i32) -> i32;
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    /// No console signals on this platform: Ctrl+C ends the process as usual.
    pub fn install() -> Result<String, String> {
        Ok("no console handler on this platform".into())
    }
}

/// Install the handler of the platform (idempotent; the message says what was done).
pub fn install() -> Result<String, String> {
    imp::install()
}
