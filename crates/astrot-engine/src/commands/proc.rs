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

//! The external programs the tools start (the Python bridges, the AI executables): they run
//! without a window of their own, and every line they print reaches the console while they run.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use astrot_core::{Error, Result};

/// The process starts without a console window (Windows opens one for a console program that a
/// windowed application starts); elsewhere nothing changes.
pub(crate) fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Run `cmd` without a window, its standard output and error merged in one stream: each line is
/// printed on the console as soon as the program writes it (a line ended by a carriage return,
/// the form of the progress counters, too) and all of them are returned. The process is killed
/// once it has written nothing for the time `silence`, with `timed_out` as the error: a long run
/// that goes on telling its progress is never cut short.
pub(crate) fn run_live(
    cmd: Command,
    program: &str,
    label: &str,
    silence: Option<Duration>,
    timed_out: impl FnOnce() -> Error,
) -> Result<(ExitStatus, Vec<String>)> {
    run_live_watch(cmd, program, label, silence, timed_out, |_| {})
}

/// [`run_live`] with `on_line` called on every line as it arrives, for a caller that turns the
/// output into progress.
pub(crate) fn run_live_watch(
    mut cmd: Command,
    program: &str,
    label: &str,
    silence: Option<Duration>,
    timed_out: impl FnOnce() -> Error,
    mut on_line: impl FnMut(&str) + Send + 'static,
) -> Result<(ExitStatus, Vec<String>)> {
    let (reader, writer) = std::io::pipe().map_err(|e| Error::io(Path::new(program), e))?;
    let err_writer = writer.try_clone().map_err(|e| Error::io(Path::new(program), e))?;
    no_window(&mut cmd)
        .env("PYTHONUNBUFFERED", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(err_writer);
    let mut child = astrot_core::children::spawn(&mut cmd).map_err(|e| Error::param(label, format!("could not start '{program}': {e}")))?;
    let pid = child.id();
    // the copies of the write end held by `cmd` close here, so the reader ends with the process
    drop(cmd);
    let begun = Instant::now();
    // when the program last wrote something, in milliseconds from its start
    let heard = Arc::new(AtomicU64::new(0));
    let hearing = heard.clone();
    let pump = std::thread::spawn(move || {
        let mut lines = Vec::new();
        let mut buf = Vec::new();
        let mut r = BufReader::new(reader);
        // A carriage return that a new line does not follow rewrites the line in place, as in a
        // terminal: such lines go to the console as rewritten ones, the last of them included.
        let mut rewriting = false;
        let mut push = |raw: &[u8], lines: &mut Vec<String>, rewrite: bool| {
            let text = String::from_utf8_lossy(raw);
            let text = text.trim_end();
            if text.trim().is_empty() {
                return;
            }
            if rewrite {
                astrot_core::live::emit(astrot_core::live::Kind::Rewrite, text);
                rewriting = true;
            } else if std::mem::take(&mut rewriting) {
                astrot_core::live::emit(astrot_core::live::Kind::RewriteEnd, text);
            } else {
                astrot_core::live::log(text);
            }
            on_line(text);
            lines.push(text.to_string());
        };
        let mut cr = false;
        loop {
            let chunk = match r.fill_buf() {
                Ok([]) | Err(_) => break,
                Ok(c) => c.to_vec(),
            };
            r.consume(chunk.len());
            hearing.store(begun.elapsed().as_millis() as u64, Ordering::Relaxed);
            for &b in &chunk {
                if std::mem::take(&mut cr) && b != b'\n' {
                    push(&buf, &mut lines, true);
                    buf.clear();
                }
                match b {
                    b'\r' => cr = true,
                    b'\n' => {
                        push(&buf, &mut lines, false);
                        buf.clear();
                    }
                    _ => buf.push(b),
                }
            }
        }
        push(&buf, &mut lines, cr);
        lines
    });
    let stop = astrot_core::stop::token();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                let last = Duration::from_millis(heard.load(Ordering::Relaxed));
                if silence.is_some_and(|limit| begun.elapsed().saturating_sub(last) > limit) {
                    astrot_core::children::stop(pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = pump.join();
                    return Err(timed_out());
                }
                if stop.requested() {
                    astrot_core::children::stop(pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = pump.join();
                    return Err(Error::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => {
                astrot_core::children::stop(pid);
                return Err(Error::io(Path::new(program), e));
            }
        }
    };
    astrot_core::children::release(pid);
    let lines = pump.join().unwrap_or_default();
    Ok((status, lines))
}
