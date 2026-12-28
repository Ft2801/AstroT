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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The load of the graphics card for the "GPU: N%" field of the status bar
//! (`ResourceMonitorWidget::queryGpuUsage`). The readings run on a thread of their own, so the
//! interface never waits on them:
//!
//! - an NVIDIA card first, from `nvidia-smi` (the figure NVML gives);
//! - on Windows the `\GPU Engine(*)\Utilization Percentage` counters of the system, the peak over
//!   every engine instance (3D, copy, video), which covers Intel and AMD graphics;
//! - on Linux the `gpu_busy_percent` of the DRM cards (AMD, recent Intel);
//! - on macOS the `Device Utilization %` the accelerator publishes in the I/O registry.
//!
//! A machine with none of them shows "GPU: N/A", as the reference does.

use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The last reading, shared with the thread that takes them.
#[derive(Debug, Default)]
pub struct GpuMeter {
    value: Arc<Mutex<Option<f32>>>,
    /// The reading process running now (`nvidia-smi`, `typeperf`), stopped with the meter.
    child: Arc<Mutex<Option<std::process::Child>>>,
    /// Set when the meter is dropped: the thread starts no process after it.
    stop: Arc<std::sync::atomic::AtomicBool>,
    started: bool,
}

impl Drop for GpuMeter {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut child) = self.child.lock()
            && let Some(mut c) = child.take()
        {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl GpuMeter {
    /// The load of the card in percent, `None` until a reading lands or when none is available.
    /// The first call starts the reading thread.
    pub fn sample(&mut self) -> Option<f32> {
        if !self.started {
            self.started = true;
            let (value, child, stop) = (self.value.clone(), self.child.clone(), self.stop.clone());
            let _ = std::thread::Builder::new().name("gpu-meter".into()).spawn(move || run(&value, &Running { child, stop }));
        }
        self.value.lock().ok().and_then(|v| *v)
    }
}

/// A command that never opens a console window of its own.
fn quiet(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn set(value: &Mutex<Option<f32>>, v: Option<f32>) {
    if let Ok(mut slot) = value.lock() {
        *slot = v;
    }
}

/// The NVIDIA figures: one `nvidia-smi` that writes the load of every card twice a second, for as
/// long as the meter lasts. `false` when no card answers.
fn nvidia(value: &Mutex<Option<f32>>, running: &Running) -> bool {
    let mut cmd = quiet("nvidia-smi");
    cmd.args(["--query-gpu=index,utilization.gpu", "--format=csv,noheader,nounits", "-lms", "500"]);
    let mut cards = std::collections::BTreeMap::new();
    let mut answered = false;
    running.lines(&mut cmd, |line| {
        if let Some((card, load)) = nvidia_line(line) {
            answered = true;
            cards.insert(card, load);
            set(value, peak(cards.values().copied()));
        }
    });
    answered
}

/// A line of the readings of `nvidia-smi`: the number of the card and its load.
pub fn nvidia_line(line: &str) -> Option<(u32, f32)> {
    let (card, load) = line.split_once(',')?;
    Some((card.trim().parse().ok()?, load.trim().parse().ok()?))
}

/// The largest of `values`, `None` when there is none.
fn peak(values: impl Iterator<Item = f32>) -> Option<f32> {
    values.filter(|v| v.is_finite()).fold(None, |m, v| Some(m.map_or(v, |m: f32| m.max(v)))).map(|v| v.clamp(0.0, 100.0))
}

/// One line of `typeperf` CSV: the time stamp then one quoted value per engine instance; the
/// peak of the values (`queryPdhGpuUsage`), `None` for the header and the empty samples.
pub fn typeperf_line(line: &str) -> Option<f32> {
    let line = line.trim();
    if line.is_empty() || line.starts_with("\"(PDH-CSV") {
        return None;
    }
    peak(line.split(',').skip(1).filter_map(|f| f.trim().trim_matches('"').trim().parse::<f32>().ok()))
}

/// The `"Device Utilization %"=N` of the accelerators in `ioreg` output, the busiest one.
pub fn ioreg_utilization(text: &str) -> Option<f32> {
    let key = "\"Device Utilization %\"=";
    peak(text.match_indices(key).filter_map(|(at, _)| {
        let rest = &text[at + key.len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<f32>().ok()
    }))
}

/// The `gpu_busy_percent` of every DRM card, the busiest one (Linux).
#[cfg(target_os = "linux")]
fn drm_busy() -> Option<f32> {
    let cards = std::fs::read_dir("/sys/class/drm").ok()?;
    peak(cards.flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            return None;
        }
        std::fs::read_to_string(e.path().join("device/gpu_busy_percent")).ok()?.trim().parse::<f32>().ok()
    }))
}

/// The process the thread runs and the stop flag of the meter.
struct Running {
    child: Arc<Mutex<Option<std::process::Child>>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Running {
    fn stopped(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Waits, but no longer than the meter lasts.
    fn pause(&self, time: Duration) {
        let end = std::time::Instant::now() + time;
        while !self.stopped() && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Runs a reading program and gives its lines to `take` as they come, until it ends. The meter
    /// keeps the process, so closing the application stops it. `false` when it does not start.
    fn lines(&self, cmd: &mut Command, mut take: impl FnMut(&str)) -> bool {
        use std::io::BufRead;
        let Ok(mut child) = cmd.stdout(Stdio::piped()).spawn() else { return false };
        let stdout = child.stdout.take();
        match self.child.lock() {
            // the meter was dropped while the program started
            Ok(mut slot) if !self.stopped() => *slot = Some(child),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
        if let Some(out) = stdout {
            std::io::BufReader::new(out).lines().map_while(Result::ok).for_each(|line| take(&line));
        }
        if let Some(mut c) = self.child.lock().ok().and_then(|mut slot| slot.take()) {
            let _ = c.kill();
            let _ = c.wait();
        }
        true
    }
}

/// The reading loop of the thread.
fn run(value: &Mutex<Option<f32>>, running: &Running) {
    // An NVIDIA card answers `nvidia-smi`; the reading starts again if the driver stops it.
    while !running.stopped() && nvidia(value, running) {
        set(value, None);
        running.pause(Duration::from_secs(5));
    }
    platform(value, running);
}

#[cfg(windows)]
fn platform(value: &Mutex<Option<f32>>, running: &Running) {
    // `typeperf` keeps the instances it found at start: it runs for a minute and starts again,
    // so the engines of the programs opened meanwhile join the reading.
    let mut failures = 0;
    while !running.stopped() {
        let mut cmd = quiet("typeperf");
        cmd.args([r"\GPU Engine(*)\Utilization Percentage", "-si", "1", "-sc", "60"]);
        let mut read_any = false;
        let started = running.lines(&mut cmd, |line| {
            if let Some(v) = typeperf_line(line) {
                read_any = true;
                set(value, Some(v));
            }
        });
        if !started {
            set(value, None);
            return;
        }
        if read_any {
            failures = 0;
        } else {
            // No counter on this system (a virtual machine, an old driver): try a few times, then
            // leave the field at N/A.
            failures += 1;
            if failures >= 3 {
                set(value, None);
                return;
            }
            running.pause(Duration::from_secs(5));
        }
    }
}

#[cfg(target_os = "linux")]
fn platform(value: &Mutex<Option<f32>>, running: &Running) {
    if drm_busy().is_none() {
        return;
    }
    while !running.stopped() {
        set(value, drm_busy());
        running.pause(Duration::from_millis(500));
    }
}

#[cfg(target_os = "macos")]
fn platform(value: &Mutex<Option<f32>>, running: &Running) {
    let read = || {
        let out = quiet("ioreg").args(["-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"]).output().ok()?;
        ioreg_utilization(&String::from_utf8_lossy(&out.stdout))
    };
    if read().is_none() {
        return;
    }
    while !running.stopped() {
        set(value, read());
        running.pause(Duration::from_secs(1));
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn platform(_value: &Mutex<Option<f32>>, _running: &Running) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typeperf_takes_the_busiest_engine() {
        assert_eq!(typeperf_line(r#""(PDH-CSV 4.0)","\\PC\GPU Engine(a)\Utilization Percentage""#), None);
        assert_eq!(typeperf_line(r#""11/09/2026 17:40:01.123","0.000000","37.512000","4.2""#), Some(37.512));
        assert_eq!(typeperf_line(r#""11/09/2026 17:40:01.123"," ",""#), None);
        assert_eq!(typeperf_line(""), None);
    }

    #[test]
    fn nvidia_lines_carry_the_card_and_its_load() {
        assert_eq!(nvidia_line("0, 37"), Some((0, 37.0)));
        assert_eq!(nvidia_line("1, [N/A]"), None);
        assert_eq!(nvidia_line("No devices were found"), None);
    }

    #[test]
    fn ioreg_reads_the_device_utilization() {
        let text = r#"| "PerformanceStatistics" = {"Tiler Utilization %"=3,"Device Utilization %"=21,"Renderer Utilization %"=20}
| "PerformanceStatistics" = {"Device Utilization %"=7}"#;
        assert_eq!(ioreg_utilization(text), Some(21.0));
        assert_eq!(ioreg_utilization("nothing"), None);
    }

    #[test]
    fn peak_clamps_and_skips_nan() {
        assert_eq!(peak([f32::NAN, 120.0, 3.0].into_iter()), Some(100.0));
        assert_eq!(peak(std::iter::empty()), None);
    }
}
