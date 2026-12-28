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

//! The stop of a long operation. The work runs inside [`run`]; [`request`] asks it to stop, and
//! it does at the next [`point`] of its thread: the stack unwinds, temporary files are removed by
//! their owners and [`run`] gives back `None`. Only the thread inside [`run`] stops, so the loops
//! the interface runs meanwhile are never touched; a closure that works on other threads carries
//! a [`Token`].

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, Ordering};

static REQUESTED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// What unwinds the stack of a stopped operation.
#[derive(Debug, Clone, Copy)]
pub struct Stopped;

/// Whether the thread that made it can be stopped.
#[derive(Debug, Clone, Copy)]
pub struct Token(bool);

impl Token {
    /// A stop was asked for this work.
    pub fn requested(self) -> bool {
        self.0 && REQUESTED.load(Ordering::Relaxed)
    }

    /// Leaves the work here when a stop was asked.
    pub fn point(self) {
        if self.requested() {
            resume_unwind(Box::new(Stopped));
        }
    }
}

impl Token {
    /// Runs `f` on this thread as a part of the work the token comes from.
    pub fn carry<T>(self, f: impl FnOnce() -> T) -> T {
        let _back = Hold(ACTIVE.with(|a| a.replace(self.0)));
        f()
    }
}

/// The token of this thread, for a closure that runs on other ones.
pub fn token() -> Token {
    Token(ACTIVE.with(Cell::get))
}

/// Whether the work of this thread can be stopped.
pub fn active() -> bool {
    ACTIVE.with(Cell::get)
}

/// Leaves the work of this thread here when a stop was asked.
pub fn point() {
    token().point();
}

/// Asks the running operation to stop.
pub fn request() {
    REQUESTED.store(true, Ordering::Relaxed);
}

/// Forgets a request made after the end of the last operation: called before the next one starts.
pub fn clear() {
    REQUESTED.store(false, Ordering::Relaxed);
}

/// A stop was asked and the operation has not ended yet.
pub fn requested() -> bool {
    REQUESTED.load(Ordering::Relaxed)
}

/// While it lives a stop waits: files that change name must not be left half way.
#[derive(Debug)]
pub struct Hold(bool);

impl Drop for Hold {
    fn drop(&mut self) {
        ACTIVE.with(|a| a.set(self.0));
    }
}

/// Makes a stop of this thread wait for the end of the guard.
pub fn hold() -> Hold {
    Hold(ACTIVE.with(|a| a.replace(false)))
}

/// Runs `f`, which a [`request`] can stop: `None` when it was stopped.
pub fn run<T>(f: impl FnOnce() -> T) -> Option<T> {
    let out = catch_unwind(AssertUnwindSafe(|| {
        let _back = Hold(ACTIVE.with(|a| a.replace(true)));
        f()
    }));
    REQUESTED.store(false, Ordering::Relaxed);
    match out {
        Ok(v) => Some(v),
        Err(p) if p.is::<Stopped>() => None,
        Err(p) => resume_unwind(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_stops_the_work_at_the_next_point() {
        let mut done = 0;
        let out = run(|| {
            for i in 0..100 {
                if i == 10 {
                    request();
                }
                let held = hold();
                point();
                done += 1;
                drop(held);
                point();
            }
        });
        assert!(out.is_none());
        assert_eq!(done, 11, "the held part runs to its end");
        assert!(!requested());
        point();
        assert_eq!(run(|| 5), Some(5), "the next operation starts unstopped");
        // the same from the threads of a parallel loop, which carry the token of the work
        let mut rows = vec![0u8; crate::MIN_LEN * 4];
        let out = run(|| {
            request();
            let t = token();
            rayon::join(|| t.point(), || ());
        });
        assert!(out.is_none());
        let out = run(|| {
            request();
            crate::each_mut(&mut rows, |v| *v += 1);
        });
        assert!(out.is_none() && rows.iter().all(|v| *v == 0));
    }
}
