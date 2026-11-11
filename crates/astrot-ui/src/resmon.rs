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

#[derive(Default, Debug)]
pub struct ResourceMonitor {
    /// The counters of the previous reading of `/proc/stat` (Linux).
    #[cfg(target_os = "linux")]
    prev_idle: u64,
    #[cfg(target_os = "linux")]
    prev_total: u64,
    #[cfg(target_os = "linux")]
    have_prev: bool,
    /// Last tick time (seconds) at which the label was recomputed; egui needs
    /// it to throttle the readings to the upstream 500 ms period.
    last_tick: f64,
    /// The load of the processor where `/proc/stat` does not exist (Windows, macOS).
    #[cfg(not(target_os = "linux"))]
    meter: astrot_core::host::CpuMeter,
    /// The load of the graphics card, read on a thread of its own.
    gpu: crate::gpu::GpuMeter,
    /// The headless sessions (the tests) leave the card alone: no reading process is started.
    pub gpu_off: bool,
    pub text: String,
}

impl ResourceMonitor {
    /// Recompute the label at most every `PERIOD` seconds and return the
    /// current string (`self.text` until the first sample lands).
    pub fn sample(&mut self, now: f64) -> &str {
        if now - self.last_tick < PERIOD {
            return &self.text;
        }
        self.last_tick = now;
        let (cpu, ram) = self.read();
        let gpu = if self.gpu_off { None } else { self.gpu.sample() };
        self.text = label(cpu, gpu, ram);
        &self.text
    }
}

impl ResourceMonitor {
    /// The load of the processor and the memory: `/proc` on Linux, the system elsewhere.
    #[cfg(target_os = "linux")]
    fn read(&mut self) -> (Option<f32>, Option<(f32, f32, f32)>) {
        let cpu = cpu_stat().map(|(idle, total)| {
            let usage = if self.have_prev { cpu_usage(self.prev_idle, self.prev_total, idle, total) } else { None };
            self.prev_idle = idle;
            self.prev_total = total;
            self.have_prev = true;
            usage
        });
        (cpu.unwrap_or(None), meminfo().as_deref().and_then(ram_stats))
    }

    #[cfg(not(target_os = "linux"))]
    fn read(&mut self) -> (Option<f32>, Option<(f32, f32, f32)>) {
        let ram = match (astrot_core::host::total_memory_bytes(), astrot_core::host::available_memory_bytes()) {
            (Some(total), Some(available)) => Some(ram_from_bytes(total, available)),
            _ => None,
        };
        (self.meter.sample(), ram)
    }
}

/// Upstream refresh period (QTimer `m_timer->start(500)`).
pub const PERIOD: f64 = 0.5;

/// `100 * (1 - idleDelta / totalDelta)`, clamped 0..=100 ("CPU: N%"), or `None`
/// when the first delta is not usable (the upstream `totalDelta == 0` guard
/// returns 0.0; the first sample ever has no previous counters and mirrors
/// the "not yet measured" path instead).
pub fn cpu_usage(prev_idle: u64, prev_total: u64, idle: u64, total: u64) -> Option<f32> {
    let idle_delta = idle.checked_sub(prev_idle)?;
    let total_delta = total.checked_sub(prev_total)?;
    if total_delta == 0 {
        return Some(0.0);
    }
    let usage = 100.0 * (1.0 - idle_delta as f32 / total_delta as f32);
    Some(usage.clamp(0.0, 100.0))
}

/// Parse `/proc/stat`'s aggregate `cpu` line: Linux counts idle as
/// `idle + iowait` (matching how the Windows/macOS upstream code treats its
/// idle ticks), the total is the sum of every column.
pub fn cpu_stat_text(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let cols: Vec<u64> = line.split_whitespace().skip(1).filter_map(|c| c.parse().ok()).collect();
    if cols.len() < 4 {
        return None;
    }
    let idle_and_iowait = cols[3] + cols.get(4).copied().unwrap_or(0);
    let total: u64 = cols.iter().sum();
    Some((idle_and_iowait, total))
}

/// Used/total/percent GB from `/proc/meminfo` text, matching the upstream
/// `used = total - available` rule (Windows `GlobalMemoryStatusEx`).
pub fn ram_stats(text: &str) -> Option<(f32, f32, f32)> {
    let get =
        |key: &str| -> Option<u64> { text.lines().find(|l| l.starts_with(key))?.split_whitespace().nth(1).and_then(|v| v.parse().ok()) };
    let total_kb = get("MemTotal:")?;
    let avail_kb = get("MemAvailable:")?;
    let total_gb = total_kb as f32 / 1024.0 / 1024.0;
    let used_gb = (total_kb.saturating_sub(avail_kb)) as f32 / 1024.0 / 1024.0;
    let pct = if total_gb > 0.0 { used_gb / total_gb * 100.0 } else { 0.0 };
    Some((used_gb, total_gb, pct))
}

/// The same figures from the bytes the system reports (Windows, macOS).
pub fn ram_from_bytes(total: u64, available: u64) -> (f32, f32, f32) {
    const GIB: f32 = 1024.0 * 1024.0 * 1024.0;
    let total_gb = total as f32 / GIB;
    let used_gb = total.saturating_sub(available) as f32 / GIB;
    let pct = if total_gb > 0.0 { used_gb / total_gb * 100.0 } else { 0.0 };
    (used_gb, total_gb, pct)
}

/// The exact upstream label: `CPU: N%  |  GPU: N%  |  RAM: x.x / y.y GB (z%)`,
/// with `--`/`N/A` substitutions for unavailable values.
pub fn label(cpu: Option<f32>, gpu: Option<f32>, ram: Option<(f32, f32, f32)>) -> String {
    let mut text = String::new();
    match cpu {
        Some(c) => text += &format!("CPU: {c:.0}%"),
        None => text += "CPU: --",
    }
    text += "  |  ";
    match gpu {
        Some(g) => text += &format!("GPU: {g:.0}%"),
        None => text += "GPU: N/A",
    }
    text += "  |  ";
    match ram {
        Some((used, total, pct)) if total > 0.0 => {
            text += &format!("RAM: {used:.1} / {total:.1} GB ({pct:.0}%)");
        }
        _ => text += "RAM: --",
    }
    text
}

#[cfg(target_os = "linux")]
fn cpu_stat() -> Option<(u64, u64)> {
    cpu_stat_text(&std::fs::read_to_string("/proc/stat").ok()?)
}

#[cfg(target_os = "linux")]
fn meminfo() -> Option<String> {
    std::fs::read_to_string("/proc/meminfo").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "cpu  4705 356 584 36929 15728 407 3 0 0 0\n\
cpu0 2698 177 310 17433 9160 214 1 0 0 0\nintr 123\n";

    const MEMINFO: &str = "MemTotal:       16324252 kB\n\
MemFree:         1237204 kB\n\
MemAvailable:    8118992 kB\n\
Buffers:          445636 kB\n";

    #[test]
    fn cpu_stat_parses_aggregate_line() {
        let (idle, total) = cpu_stat_text(STAT).unwrap();
        assert_eq!(idle, 36929 + 15728);
        assert_eq!(total, 4705 + 356 + 584 + 36929 + 15728 + 407 + 3);
    }

    #[test]
    fn cpu_usage_matches_upstream_formula() {
        // idleDelta 25 of totalDelta 200 -> 87.5 %
        let u = cpu_usage(1000, 10000, 1025, 10200).unwrap();
        assert!((u - 87.5).abs() < 1e-4);
        // all-idle delta is 0 %, not NaN
        assert_eq!(cpu_usage(1000, 10000, 1000, 10000), Some(0.0));
        // counter reset must not wrap
        assert_eq!(cpu_usage(5000, 10000, 100, 200), None);
    }

    #[test]
    fn ram_stats_used_is_total_minus_available() {
        let (used, total, pct) = ram_stats(MEMINFO).unwrap();
        let total_gb = 16324252.0 / 1048576.0;
        let used_gb = (16324252.0 - 8118992.0) / 1048576.0;
        assert!((total - total_gb).abs() < 1e-4);
        assert!((used - used_gb).abs() < 1e-4);
        assert!((pct - (used_gb / total_gb * 100.0)).abs() < 1e-3);
    }

    #[test]
    fn ram_from_bytes_matches_the_meminfo_figures() {
        let from_text = ram_stats(MEMINFO).unwrap();
        let from_bytes = ram_from_bytes(16_324_252 * 1024, 8_118_992 * 1024);
        assert!((from_text.0 - from_bytes.0).abs() < 1e-4 && (from_text.1 - from_bytes.1).abs() < 1e-4);
        assert!((from_text.2 - from_bytes.2).abs() < 1e-3);
        assert_eq!(ram_from_bytes(0, 0), (0.0, 0.0, 0.0));
    }

    #[test]
    fn label_strict_tstar_format() {
        assert_eq!(label(Some(42.4), None, Some((3.5, 16.0, 21.9))), "CPU: 42%  |  GPU: N/A  |  RAM: 3.5 / 16.0 GB (22%)");
        assert_eq!(label(None, None, None), "CPU: --  |  GPU: N/A  |  RAM: --");
        assert_eq!(label(Some(7.0), Some(55.0), Some((1.2, 8.0, 15.0))), "CPU: 7%  |  GPU: 55%  |  RAM: 1.2 / 8.0 GB (15%)");
    }
}
