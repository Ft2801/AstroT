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

//! Keeps the computer awake while AstroT works: the sleep of the system would stop a long
//! stacking half way. The screen may still turn off.

/// Whether the system has been asked to stay awake.
#[derive(Debug, Default)]
pub struct Awake {
    on: bool,
    #[cfg(not(windows))]
    helper: Option<std::process::Child>,
}

impl Awake {
    /// Asks for it when `working` starts, and lets it go when it ends.
    pub fn set(&mut self, working: bool) {
        if working != self.on {
            self.on = working;
            self.ask(working);
        }
    }

    /// `SetThreadExecutionState` holds for the thread that calls it, the one of the window, until
    /// it is called again or the program ends.
    #[cfg(windows)]
    #[allow(unsafe_code)]
    fn ask(&mut self, on: bool) {
        const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetThreadExecutionState(flags: u32) -> u32;
        }
        // SAFETY: the call takes a set of flags and only changes the power request of this thread.
        unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
    }

    /// The tool of the system that holds the sleep back as long as it runs. Where there is none
    /// the computer keeps its own rules.
    #[cfg(not(windows))]
    fn ask(&mut self, on: bool) {
        use std::process::{Command, Stdio};
        if let Some(mut child) = self.helper.take() {
            astrot_core::children::stop(child.id());
            let _ = child.wait();
        }
        if !on {
            return;
        }
        let mut cmd = if cfg!(target_os = "macos") {
            let mut c = Command::new("caffeinate");
            c.args(["-i", "-w", &std::process::id().to_string()]);
            c
        } else {
            let mut c = Command::new("systemd-inhibit");
            c.args(["--what=sleep:idle", "--who=AstroT", "--why=Processing images", "--mode=block"]);
            // it ends with AstroT also when AstroT is killed
            c.args(["sh", "-c", &format!("while kill -0 {} 2>/dev/null; do sleep 5; done", std::process::id())]);
            c
        };
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        self.helper = astrot_core::children::spawn(&mut cmd).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_asked_once_and_let_go() {
        let mut a = Awake::default();
        a.set(true);
        a.set(true);
        assert!(a.on);
        a.set(false);
        assert!(!a.on);
        #[cfg(not(windows))]
        assert!(a.helper.is_none());
    }
}
