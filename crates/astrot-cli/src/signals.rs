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

//! Ctrl+C on the headless front end: with a session of `start_ls -watch_files` running, the first
//! one stops its loop (the session is closed cleanly, the running stack left on disk); without a
//! session it ends the process, with the programs it started. A second one ends it at once.
//!
//! A signal handler may only call async-signal-safe functions, and the Rust
//! library has no API for that; on Unix the handler is installed with `sigaction`
//! through libc and only stores into a `static AtomicBool`, which a thread of its own reads; that
//! thread does the work. Windows installs the console control handler, which the runtime runs on
//! its own thread.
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

    /// The handler: it records the interrupt, and ends the process when the one before is still
    /// being answered. Both are async-signal-safe.
    extern "C" fn on_signal(signal: i32) {
        if INTERRUPTED.swap(true, Ordering::SeqCst) {
            // SAFETY: `_exit` may be called from a handler.
            unsafe { libc::_exit(128 + signal) }
        }
    }

    /// Answers the interrupts: a session is asked to stop, anything else ends here with the
    /// programs it started (they lead process groups of their own, which the terminal does not
    /// interrupt).
    fn answer() {
        let mut asked = false;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if !INTERRUPTED.load(Ordering::SeqCst) {
                asked = false;
            } else if !asked {
                asked = true;
                if !stop_session_now() {
                    astrot_core::children::end_all();
                    astrot_core::scratch::end();
                    std::process::exit(130);
                }
            }
        }
    }

    /// Install the handler; idempotent.
    pub fn install() -> Result<String, String> {
        if INSTALLED.swap(true, Ordering::SeqCst) {
            return Ok("signal handler already installed".into());
        }
        // without the thread nothing would answer: the signals keep their usual effect
        std::thread::Builder::new().name("astrot-interrupt".into()).spawn(answer).map_err(|e| e.to_string())?;
        for signal in [libc::SIGINT, libc::SIGTERM] {
            // SAFETY: `sigaction` is called with a valid handler and an empty mask; the
            // handler only swaps an atomic flag or ends the process. `SA_RESTART` lets the
            // interrupted system calls go on, so the poll of a session keeps its cadence.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_signal as *const () as usize;
                action.sa_flags = libc::SA_RESTART;
                libc::sigemptyset(&mut action.sa_mask);
                if libc::sigaction(signal, std::ptr::addr_of!(action), std::ptr::null_mut()) != 0 {
                    return Err(format!("sigaction({signal}) failed: {}", std::io::Error::last_os_error()));
                }
            }
        }
        Ok("signal handler installed".into())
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
