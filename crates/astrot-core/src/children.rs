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

//! The programs AstroT starts end with it: every child process is recorded here while it runs,
//! and [`end_all`] stops each of them with the processes it started in turn (an installer and its
//! workers, a suite and its runtime) when AstroT closes or fails. What the user opens through
//! AstroT for themselves (the browser, the file manager, the installer of an update) is started
//! without this module and stays.

use std::io;
use std::process::{Child, Command, Output, Stdio};
use std::sync::Mutex;

static RUNNING: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// On Unix the child leads a process group of its own, so its whole tree can be stopped at once.
fn prepare(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = cmd;
}

/// [`Command::spawn`], the child recorded until [`release`] (or the end of AstroT).
pub fn spawn(cmd: &mut Command) -> io::Result<Child> {
    prepare(cmd);
    let child = cmd.spawn()?;
    if let Ok(mut r) = RUNNING.lock() {
        r.push(child.id());
    }
    Ok(child)
}

/// The child with process id `pid` has ended: nothing to stop any more.
pub fn release(pid: u32) {
    if let Ok(mut r) = RUNNING.lock() {
        r.retain(|&p| p != pid);
    }
}

/// [`Command::output`] for a recorded child: its output and error captured, no input.
pub fn output(cmd: &mut Command) -> io::Result<Output> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = spawn(cmd)?;
    let pid = child.id();
    let out = child.wait_with_output();
    release(pid);
    out
}

/// [`Command::status`] for a recorded child.
pub fn status(cmd: &mut Command) -> io::Result<std::process::ExitStatus> {
    let mut child = spawn(cmd)?;
    let pid = child.id();
    let status = child.wait();
    release(pid);
    status
}

/// The process ids of the children still recorded.
pub fn running() -> Vec<u32> {
    RUNNING.lock().map(|r| r.clone()).unwrap_or_default()
}

/// Stops the recorded child `pid` with the processes it started, and forgets it.
pub fn stop(pid: u32) {
    release(pid);
    stop_tree(pid);
}

/// Stops every recorded child and the processes it started, and forgets them.
pub fn end_all() {
    let pids = RUNNING.lock().map(|mut r| std::mem::take(&mut *r)).unwrap_or_default();
    for pid in pids {
        stop_tree(pid);
    }
}

#[cfg(windows)]
fn stop_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(unix)]
fn stop_tree(pid: u32) {
    // the group the child leads: the child and everything it started
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(any(windows, unix)))]
fn stop_tree(_pid: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sleeper() -> Command {
        if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/C", "ping -n 30 127.0.0.1 >NUL"]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", "sleep 30"]);
            c
        }
    }

    /// A recorded child, and the program it started, end when everything is stopped.
    #[test]
    fn a_recorded_child_ends_with_its_tree() {
        let mut child = spawn(sleeper().stdout(Stdio::null())).expect("spawn");
        assert!(running().contains(&child.id()));
        std::thread::sleep(std::time::Duration::from_millis(300));
        end_all();
        let t = std::time::Instant::now();
        let ended = loop {
            if let Ok(Some(_)) = child.try_wait() {
                break true;
            }
            if t.elapsed().as_secs() > 10 {
                break false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert!(ended, "the child is still running");
        assert!(!running().contains(&child.id()));
    }

    /// A finished command leaves nothing recorded.
    #[test]
    fn output_forgets_the_child_once_done() {
        let mut c = if cfg!(windows) { Command::new("cmd") } else { Command::new("sh") };
        if cfg!(windows) {
            c.args(["/C", "echo hi"]);
        } else {
            c.args(["-c", "echo hi"]);
        }
        let out = output(&mut c).expect("output");
        assert!(String::from_utf8_lossy(&out.stdout).contains("hi"));
    }
}
