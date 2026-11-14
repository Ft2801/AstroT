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
// Prominent Notice of Modification and Original Copyright
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The session log of the application, after TStar's `core/Logger`: one timestamped file per
//! session in the data folder (`AstroT/logs`), the oldest removed past a limit, a header with
//! the version and the platform, every line with its time, level and category, flushed at once.
//!
//! What it adds to TStar's logger:
//! - every panic is written with its thread, place and backtrace before anything else runs,
//!   including those a command catches (TStar's crash handler only sees fatal signals);
//! - a session that ended without its closing line is recognised at the next start
//!   ([`previous_session_crashed`]), so the user learns of it and where its log is;
//! - writing never takes a lock that a panic in the middle of a write could leave held (the
//!   mutex is poison-tolerant), and a log that cannot be opened never stops the application;
//! - a lazy mode for the command line: the file appears only when something worth keeping
//!   (a warning or worse) is written, so thousands of scripted runs leave no empty logs.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Severity of one line, in increasing order (TStar's `Logger::Level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warning,
    Error,
    Critical,
}

impl Level {
    /// The fixed-width tag of the level in the file.
    pub fn tag(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warning => "WARNING",
            Level::Error => "ERROR",
            Level::Critical => "CRITICAL",
        }
    }
}

/// The text that closes a session; its absence marks a session that did not end normally.
const FOOTER: &str = "Log ended";

struct State {
    /// Folder of the logs.
    dir: PathBuf,
    /// Prefix of the file names (`AstroT`, `AstroT-cli`).
    prefix: String,
    /// Version written in the header.
    version: String,
    /// Files kept, the current one included.
    max_files: usize,
    /// The file of this session, once open.
    file: Option<File>,
    path: Option<PathBuf>,
    /// Lazy mode: open the file at the first line at this level or above.
    lazy_from: Option<Level>,
    /// Lines below this level are not written.
    min_level: Level,
    /// The previous session of the same prefix ended without its footer.
    previous_crash: Option<PathBuf>,
}

fn cell() -> &'static Mutex<Option<State>> {
    static CELL: OnceLock<Mutex<Option<State>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

/// The state, also after a panic in the middle of a write (the log must keep working then).
fn lock() -> MutexGuard<'static, Option<State>> {
    cell().lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How the session log is set up.
#[derive(Debug, Clone)]
pub struct Config {
    /// Folder of the logs; `None` uses `<data folder>/AstroT/logs`.
    pub dir: Option<PathBuf>,
    /// Prefix of the file names.
    pub prefix: String,
    /// Version written in the header.
    pub version: String,
    /// Files kept, the current one included (TStar keeps 5).
    pub max_files: usize,
    /// Open the file only when a line at this level or above arrives.
    pub lazy_from: Option<Level>,
    /// Lines below this level are dropped.
    pub min_level: Level,
}

impl Config {
    /// The application: a file from the start, everything from `Info` up.
    pub fn app(version: &str) -> Self {
        Config { dir: None, prefix: "AstroT".into(), version: version.into(), max_files: 10, lazy_from: None, min_level: Level::Info }
    }

    /// The command line: a file only when a warning or worse is written.
    pub fn cli(version: &str) -> Self {
        Config {
            dir: None,
            prefix: "AstroT-cli".into(),
            version: version.into(),
            max_files: 10,
            lazy_from: Some(Level::Warning),
            min_level: Level::Info,
        }
    }
}

/// The default folder of the logs.
pub fn default_dir() -> Option<PathBuf> {
    crate::dirs::data_home().map(|d| d.join("AstroT").join("logs"))
}

/// Start the session log. Returns the path of the file when it was opened now (not in lazy
/// mode). A second call keeps the first session.
pub fn init(config: Config) -> Option<PathBuf> {
    let mut g = lock();
    if g.is_some() {
        return g.as_ref().and_then(|s| s.path.clone());
    }
    let dir = config.dir.or_else(default_dir)?;
    let _ = std::fs::create_dir_all(&dir);
    let previous_crash = last_unfinished(&dir, &config.prefix);
    let mut state = State {
        dir,
        prefix: config.prefix,
        version: config.version,
        max_files: config.max_files.max(1),
        file: None,
        path: None,
        lazy_from: config.lazy_from,
        min_level: config.min_level,
        previous_crash,
    };
    if state.lazy_from.is_none() {
        open_file(&mut state);
    }
    let path = state.path.clone();
    *g = Some(state);
    drop(g);
    if let Some(p) = &path {
        log(Level::Info, "Logger", &format!("Log file: {}", p.display()));
    }
    path
}

/// Open the file of the session: rotation first, then the header.
fn open_file(s: &mut State) {
    rotate(&s.dir, &s.prefix, s.max_files.saturating_sub(1));
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    // Two processes started in the same second (scripted runs) get their own files.
    let mut path = s.dir.join(format!("{}_{stamp}.log", s.prefix));
    if path.exists() {
        path = s.dir.join(format!("{}_{stamp}_{}.log", s.prefix, std::process::id()));
    }
    let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) else { return };
    let rule = "=".repeat(80);
    let _ = write!(
        f,
        "{rule}\n{} log, started {}\nVersion: {}\nPlatform: {} {}\nProcess: {} (pid {})\nThreads: {}\n{rule}\n\n",
        s.prefix,
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z"),
        s.version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default(),
        std::process::id(),
        std::thread::available_parallelism().map(std::num::NonZeroUsize::get).unwrap_or(1),
    );
    let _ = f.flush();
    s.file = Some(f);
    s.path = Some(path);
}

/// The log files of a prefix, newest first.
fn session_files(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let head = format!("{prefix}_");
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    // `AstroT_...` must not take `AstroT-cli_...` files.
                    name.starts_with(&head) && name.ends_with(".log")
                })
                .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
                .collect()
        })
        .unwrap_or_default();
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    files.into_iter().map(|(_, p)| p).collect()
}

/// Keep the `keep` newest files of the prefix (TStar `rotateLogFiles`).
fn rotate(dir: &Path, prefix: &str, keep: usize) {
    for old in session_files(dir, prefix).into_iter().skip(keep) {
        let _ = std::fs::remove_file(old);
    }
}

/// The newest log of the prefix when it has no closing line.
fn last_unfinished(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let last = session_files(dir, prefix).into_iter().next()?;
    let text = std::fs::read_to_string(&last).ok()?;
    (!text.contains(FOOTER)).then_some(last)
}

/// One line: `[yyyy-MM-dd HH:mm:ss.zzz] [LEVEL   ] [category] message` (TStar's format).
pub fn format_line(level: Level, category: &str, message: &str) -> String {
    let cat = if category.is_empty() { String::new() } else { format!("[{category}] ") };
    format!("[{}] [{:<8}] {cat}{message}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"), level.tag())
}

/// Write one line. Before `init` (and in the tests) it does nothing.
pub fn log(level: Level, category: &str, message: &str) {
    let mut g = lock();
    let Some(s) = g.as_mut() else { return };
    if level < s.min_level {
        return;
    }
    if s.file.is_none() {
        match s.lazy_from {
            Some(from) if level >= from => open_file(s),
            _ => return,
        }
    }
    if let Some(f) = s.file.as_mut() {
        // A multi-line message keeps the following lines indented under the first.
        let text = message.replace('\n', "\n    ");
        let _ = writeln!(f, "{}", format_line(level, category, &text));
        let _ = f.flush();
    }
}

pub fn debug(category: &str, message: &str) {
    log(Level::Debug, category, message);
}
pub fn info(category: &str, message: &str) {
    log(Level::Info, category, message);
}
pub fn warning(category: &str, message: &str) {
    log(Level::Warning, category, message);
}
pub fn error(category: &str, message: &str) {
    log(Level::Error, category, message);
}
pub fn critical(category: &str, message: &str) {
    log(Level::Critical, category, message);
}

/// Close the session: the closing line marks a normal end.
pub fn shutdown() {
    let mut g = lock();
    if let Some(s) = g.as_mut()
        && let Some(f) = s.file.as_mut()
    {
        let rule = "=".repeat(80);
        let _ = write!(f, "\n{rule}\n{FOOTER} {}\n{rule}\n", chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z"));
        let _ = f.flush();
        s.file = None;
    }
}

/// The file of this session (none before the first line in lazy mode).
pub fn current_file() -> Option<PathBuf> {
    lock().as_ref().and_then(|s| s.path.clone())
}

/// The folder of the logs of this session.
pub fn log_dir() -> Option<PathBuf> {
    lock().as_ref().map(|s| s.dir.clone()).or_else(default_dir)
}

/// The log of the previous session when it ended without its closing line (a crash, a kill).
pub fn previous_session_crashed() -> Option<PathBuf> {
    lock().as_ref().and_then(|s| s.previous_crash.clone())
}

/// The last `lines` lines of this session's file (TStar `getRecentLogs`).
pub fn recent(lines: usize) -> String {
    let Some(path) = current_file() else { return String::new() };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Write every panic to the log (thread, place, message, backtrace), then let the previous hook
/// run. Panics a command catches are logged too: they are internal errors worth reporting even
/// when the application carries on.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed").to_string();
        let place = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let trace = std::backtrace::Backtrace::force_capture();
        critical("Panic", &format!("Internal error in thread '{name}' at {place}: {payload}\nBacktrace:\n{trace}"));
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("astrot_logger_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn lines_have_time_level_and_category() {
        let l = format_line(Level::Warning, "Engine", "two\n    lines");
        assert!(l.starts_with('[') && l.contains("] [WARNING ] [Engine] two"), "{l}");
        let l = format_line(Level::Info, "", "plain");
        assert!(l.ends_with("] [INFO    ] plain"), "{l}");
    }

    #[test]
    fn rotation_keeps_the_newest_files_of_the_prefix_only() {
        let d = temp("rotate");
        for i in 0..6 {
            std::fs::write(d.join(format!("AstroT_2026010{i}_000000.log")), "x").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        std::fs::write(d.join("AstroT-cli_20260101_000000.log"), "x").unwrap();
        rotate(&d, "AstroT", 3);
        let left: Vec<String> = session_files(&d, "AstroT").iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(left, vec!["AstroT_20260105_000000.log", "AstroT_20260104_000000.log", "AstroT_20260103_000000.log"]);
        assert!(d.join("AstroT-cli_20260101_000000.log").exists(), "another prefix is left alone");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_session_without_its_closing_line_is_recognised() {
        let d = temp("crash");
        std::fs::write(d.join("AstroT_20260101_000000.log"), format!("header\n{FOOTER} x\n")).unwrap();
        assert_eq!(last_unfinished(&d, "AstroT"), None);
        std::thread::sleep(std::time::Duration::from_millis(15));
        std::fs::write(d.join("AstroT_20260102_000000.log"), "header\n[...] [CRITICAL] [Panic] boom\n").unwrap();
        assert_eq!(last_unfinished(&d, "AstroT"), Some(d.join("AstroT_20260102_000000.log")));
        std::fs::remove_dir_all(&d).ok();
    }
}
