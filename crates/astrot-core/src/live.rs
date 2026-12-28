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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

//! The live log of the reference's console (`log_message`, `set_progress_bar_data`):
//! when a front end installs a sink, the lines of a command are printed while it runs, those of
//! each frame as its worker reaches them, the progress of a sequence as it advances. Without a
//! sink every line stays in the command's log, as before.

use std::sync::OnceLock;

/// What a line of the live log is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A log message (`log: ...` in the console of the reference).
    Log,
    /// A progress report (`progress: ..., 12.34%`).
    Progress,
    /// A line printed as it is, such as the JSON result of a command.
    Raw,
    /// A line a program rewrites in place, as a terminal does after a carriage return (the bar of
    /// an installer): it replaces the line before it when that one was rewritten too.
    Rewrite,
    /// The last state of a rewritten line, ended by a new line: it replaces the rewritten line and
    /// stays, the next line going below it.
    RewriteEnd,
}

type Sink = Box<dyn Fn(Kind, &str) + Send + Sync>;

static SINK: OnceLock<Sink> = OnceLock::new();

/// Install the sink of the live log, once per process; later calls are ignored.
pub fn install(sink: impl Fn(Kind, &str) + Send + Sync + 'static) {
    let _ = SINK.set(Box::new(sink));
}

/// Whether a live sink is installed.
pub fn active() -> bool {
    SINK.get().is_some()
}

/// Print one line now when the live log is active; returns whether it was printed.
pub fn emit(kind: Kind, line: &str) -> bool {
    match SINK.get() {
        Some(sink) => {
            sink(kind, &crate::paths::in_line(line));
            true
        }
        None => false,
    }
}

/// Print the lines gathered in `log` so far and remove them, when the live log is active.
pub fn flush(log: &mut Vec<String>) {
    if let Some(sink) = SINK.get() {
        for line in log.drain(..) {
            sink(Kind::Log, &crate::paths::in_line(&line));
        }
    }
}

/// `set_progress_bar_data(text, fraction)`: `text, 12.34%`.
pub fn progress(text: &str, fraction: f64) {
    if let Some(sink) = SINK.get() {
        sink(Kind::Progress, &format!("{}, {:.2}%", crate::paths::in_line(text), 100.0 * fraction));
    }
}

/// `set_progress_bar_data(NULL, fraction)`: `12.34%`.
pub fn progress_fraction(fraction: f64) {
    if let Some(sink) = SINK.get() {
        sink(Kind::Progress, &format!("{:.2}%", 100.0 * fraction));
    }
}

/// Print one log line now, when the live log is active.
pub fn log(line: &str) {
    emit(Kind::Log, line);
}

/// `readfits`: the line of a frame just read.
pub fn reading_fits(file: &str, layers: usize, width: usize, height: usize, bits: u32) {
    if active() {
        log(&format!("Reading FITS: file {file}, {layers} layer(s), {width}x{height} pixels, {bits} bits"));
    }
}

/// `savefits`: the line of a frame just saved.
pub fn saving_fits(file: &str, layers: usize, width: usize, height: usize, bits: u32) {
    if active() {
        log(&format!("Saving FITS: file {file}, {layers} layer(s), {width}x{height} pixels, {bits} bits"));
    }
}

/// `format_time_diff`: `850.12 ms`, `12.34 s`, `3 min 07 s`, `1 h 02 min 03 s`.
pub fn format_time_diff(secs: f64) -> String {
    if secs < 0.0 {
        String::new()
    } else if secs >= 3600.0 {
        let total = secs as i64;
        let (hour, rest) = (total / 3600, total % 3600);
        format!("{hour} h {:02} min {:02} s", rest / 60, rest % 60)
    } else if secs >= 60.0 {
        let total = secs as i64;
        format!("{} min {:02} s", total / 60, total % 60)
    } else if secs < 1.0 {
        format!("{:.2} ms", secs * 1.0e3)
    } else {
        format!("{secs:.2} s")
    }
}

/// `show_time_msg(t_start, t_end, label)`: `label: <time since start>` on the live log.
pub fn time_msg(label: &str, start: std::time::Instant) {
    emit(Kind::Log, &format!("{label}: {}", format_time_diff(start.elapsed().as_secs_f64())));
}

/// The end of `generic_sequence_worker` on the live log: `Sequence processing succeeded.` (or
/// the partial or failed form) and the execution time since `start`.
pub fn sequence_done(start: std::time::Instant, failed: usize, total: usize) {
    if !active() {
        return;
    }
    if total > 0 && failed == total {
        emit(Kind::Progress, "Sequence processing failed. Check the log., 0.00%");
        emit(Kind::Log, "Sequence processing failed.");
        return;
    }
    if failed > 0 {
        emit(Kind::Progress, "Sequence processing partially succeeded. Check the log., 0.00%");
        emit(Kind::Log, &format!("Sequence processing partially succeeded, with {failed} images that failed."));
    } else {
        emit(Kind::Progress, "Sequence processing succeeded., 0.00%");
        emit(Kind::Log, "Sequence processing succeeded.");
    }
    time_msg("Execution time", start);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_as_the_reference_writes_them() {
        assert_eq!(format_time_diff(0.5), "500.00 ms");
        assert_eq!(format_time_diff(12.345), "12.35 s");
        assert_eq!(format_time_diff(187.9), "3 min 07 s");
        assert_eq!(format_time_diff(3723.0), "1 h 02 min 03 s");
    }
}
