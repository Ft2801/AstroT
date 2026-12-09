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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------

//! The text console of the application: every line of the log is printed in it, and a line typed
//! in it runs on the active image as a line of the command line of the Console panel does (`exit`
//! closes AstroT).
//!
//! - Started from a terminal (any system), AstroT prints in that terminal. On macOS and Linux it
//!   also reads the commands typed there; on Windows the shell keeps the input of its terminal,
//!   so the terminal only shows the log.
//! - Started from the desktop on Windows, the console is a window of its own, opened and closed
//!   by the setting "Open the console window with AstroT" (off by default). Its close button and
//!   Ctrl+C cannot end AstroT: the window goes with the setting or with the application.

use std::io::Write;
use std::sync::mpsc;

use eframe::egui;

/// The console of the run: where it prints, and the lines typed in it.
pub struct Console {
    /// The terminal AstroT was started from (its log only on Windows).
    terminal: bool,
    /// The console window opened by the setting (Windows).
    window: bool,
    lines: Option<mpsc::Receiver<String>>,
    ctx: egui::Context,
    /// The lines for the console, written by [`echo_writer`].
    echo: mpsc::Sender<String>,
}

impl std::fmt::Debug for Console {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Console").field("terminal", &self.terminal).field("window", &self.window).finish_non_exhaustive()
    }
}

impl Console {
    /// The console at start-up: the terminal of the launch, else the window when the setting
    /// asks for it.
    pub fn start(ctx: egui::Context, window: bool) -> Self {
        let echo = echo_writer();
        let out = echo.clone();
        astrot_ui::session::set_log_echo(move |level, stamp, text| {
            use astrot_ui::session::LogLevel;
            let tag = match level {
                LogLevel::Warning => "WARNING: ",
                LogLevel::Error => "ERROR: ",
                _ => "",
            };
            // A console that is gone takes the line without a panic.
            let _ = out.send(format!("[{stamp}] {tag}{text}"));
        });
        let terminal = platform::attach_terminal();
        let mut console = Self { terminal, window: false, lines: None, ctx, echo };
        if terminal {
            if platform::TERMINAL_INPUT {
                console.read_input();
            }
        } else {
            console.sync(window);
        }
        console
    }

    /// Opens or closes the console window as the setting says (nothing when AstroT runs in a
    /// terminal, or on a system without console windows).
    pub fn sync(&mut self, window: bool) {
        if self.terminal || window == self.window {
            return;
        }
        if window {
            if platform::open_window() {
                self.window = true;
                self.read_input();
            }
        } else {
            platform::close_window();
            self.window = false;
            self.lines = None;
        }
    }

    /// The lines typed since the last frame.
    pub fn typed(&self) -> Vec<String> {
        self.lines.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default()
    }

    fn read_input(&mut self) {
        let _ = self.echo.send(format!(
            "AstroT {} console: type a command and press Enter to run it on the active image.\n`help` lists the commands, `help <command>` shows one of them, `exit` closes AstroT.",
            env!("CARGO_PKG_VERSION")
        ));
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            // The reading ends when the console closes (an error or the end of the input).
            for line in std::io::stdin().lines() {
                let Ok(line) = line else { break };
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                if tx.send(line).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        self.lines = Some(rx);
    }
}

/// The lines of the log go to the console from a thread of their own: a write to a Windows
/// console waits while the user selects text in it (QuickEdit), and the interface, which logs from
/// its own thread, froze until the selection ended (the Settings window among others stopped
/// answering). Here only this thread waits; the interface goes on.
fn echo_writer() -> mpsc::Sender<String> {
    let (tx, rx) = mpsc::channel::<String>();
    let _ = std::thread::Builder::new().name("astrot-console-echo".into()).spawn(move || {
        for line in rx {
            let mut out = std::io::stdout();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
        }
    });
    tx
}

#[cfg(not(windows))]
mod platform {
    use std::io::IsTerminal;

    /// The commands typed in the terminal of the launch are read (the shell waits for AstroT).
    pub const TERMINAL_INPUT: bool = true;

    pub fn attach_terminal() -> bool {
        std::io::stdout().is_terminal() && std::io::stdin().is_terminal()
    }

    /// No console windows here: the console is the terminal AstroT was started from.
    pub fn open_window() -> bool {
        false
    }

    pub fn close_window() {}
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    //! The console functions of kernel32 and user32. Every call takes plain values or a pointer
    //! to a NUL-terminated UTF-16 string that lives across the call.

    use std::ffi::c_void;

    /// The shell keeps the input of the terminal AstroT was started from.
    pub const TERMINAL_INPUT: bool = false;

    type Handle = *mut c_void;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const CP_UTF8: u32 = 65001;
    const SC_CLOSE: u32 = 0xF060;
    const MF_BYCOMMAND: u32 = 0;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process: u32) -> i32;
        fn AllocConsole() -> i32;
        fn FreeConsole() -> i32;
        fn GetStdHandle(which: u32) -> Handle;
        fn SetStdHandle(which: u32, handle: Handle) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const c_void,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn SetConsoleOutputCP(page: u32) -> i32;
        fn SetConsoleCP(page: u32) -> i32;
        fn SetConsoleTitleW(title: *const u16) -> i32;
        fn SetConsoleCtrlHandler(handler: Option<extern "system" fn(u32) -> i32>, add: i32) -> i32;
        fn GetConsoleWindow() -> Handle;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMenu(window: Handle, revert: i32) -> Handle;
        fn DeleteMenu(menu: Handle, position: u32, flags: u32) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The standard handle `which` on the device `name` (`CONOUT$`, `CONIN$`) of the console.
    fn point_at(which: u32, name: &str) {
        let name = wide(name);
        // SAFETY: `name` is NUL-terminated and outlives the call; the other arguments are values.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle as isize != -1 {
            // SAFETY: a handle just opened on the console.
            unsafe { SetStdHandle(which, handle) };
        }
    }

    /// Ctrl+C and Ctrl+Break in the console do not end AstroT.
    extern "system" fn ignore_break(_kind: u32) -> i32 {
        1
    }

    /// The terminal AstroT was started from: its output and error show the log, unless they are
    /// already redirected to a file or a pipe.
    pub fn attach_terminal() -> bool {
        // SAFETY: plain value arguments.
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
            return false;
        }
        for (which, name) in [(STD_OUTPUT_HANDLE, "CONOUT$"), (STD_ERROR_HANDLE, "CONOUT$")] {
            // SAFETY: plain value argument.
            if unsafe { GetStdHandle(which) }.is_null() {
                point_at(which, name);
            }
        }
        // SAFETY: plain value argument.
        unsafe { SetConsoleOutputCP(CP_UTF8) };
        // The prompt of the shell came before the first line of the log.
        let _ = std::io::Write::write_all(&mut std::io::stdout(), b"\n");
        true
    }

    /// A console window of its own, titled after AstroT, without a close button.
    pub fn open_window() -> bool {
        // SAFETY: no arguments.
        if unsafe { AllocConsole() } == 0 {
            return false;
        }
        point_at(STD_INPUT_HANDLE, "CONIN$");
        point_at(STD_OUTPUT_HANDLE, "CONOUT$");
        point_at(STD_ERROR_HANDLE, "CONOUT$");
        let title = wide(&format!("AstroT {} console", env!("CARGO_PKG_VERSION")));
        // SAFETY: value arguments, a NUL-terminated title that outlives the call, and a handler
        // with the signature of `PHANDLER_ROUTINE` that returns at once.
        unsafe {
            SetConsoleOutputCP(CP_UTF8);
            SetConsoleCP(CP_UTF8);
            SetConsoleTitleW(title.as_ptr());
            SetConsoleCtrlHandler(Some(ignore_break), 1);
            let window = GetConsoleWindow();
            if !window.is_null() {
                let menu = GetSystemMenu(window, 0);
                if !menu.is_null() {
                    DeleteMenu(menu, SC_CLOSE, MF_BYCOMMAND);
                }
            }
        }
        true
    }

    /// Closes the console window; the standard handles go back to none, so a later line of the
    /// log is dropped instead of written to a handle that no longer exists.
    pub fn close_window() {
        // SAFETY: value arguments; null is the "no handle" of the standard handles.
        unsafe {
            FreeConsole();
            for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
                SetStdHandle(which, std::ptr::null_mut());
            }
        }
    }
}
