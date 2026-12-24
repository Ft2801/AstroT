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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! The memory and the processor of the machine, on every system.
//!
//! Linux reads `/proc/meminfo`, the file the memory budgets of the reference are computed from,
//! so the numbers there are the ones the reference prints. Windows and macOS ask the system
//! through `sysinfo`, so a budget is the memory of the machine and never a guess.

/// One field of the text of `/proc/meminfo` (`MemTotal`, `MemAvailable`, ...), in bytes.
pub fn meminfo_field(text: &str, field: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (name, rest) = line.split_once(':')?;
        if name.trim() != field {
            return None;
        }
        let kib = rest.split_whitespace().next()?.parse::<u64>().ok()?;
        Some(kib.saturating_mul(1024))
    })
}

#[cfg(target_os = "linux")]
fn meminfo(field: &str) -> Option<u64> {
    meminfo_field(&std::fs::read_to_string("/proc/meminfo").ok()?, field)
}

#[cfg(not(target_os = "linux"))]
fn system_memory() -> sysinfo::System {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    system
}

/// The physical memory of the machine, in bytes.
pub fn total_memory_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        meminfo("MemTotal")
    }
    #[cfg(not(target_os = "linux"))]
    {
        Some(system_memory().total_memory()).filter(|&b| b > 0)
    }
}

/// The memory a process can still take without swapping, in bytes.
pub fn available_memory_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        meminfo("MemAvailable")
    }
    #[cfg(not(target_os = "linux"))]
    {
        Some(system_memory().available_memory()).filter(|&b| b > 0)
    }
}

/// The space left for a file in `dir`, in bytes, on the disk that holds it (the folder may not
/// exist yet); `None` where the system does not tell, as on some network folders.
pub fn free_disk_bytes(dir: &std::path::Path) -> Option<u64> {
    let there = dir.ancestors().find(|p| p.exists())?;
    let full = std::fs::canonicalize(there).ok()?;
    let text = full.to_string_lossy();
    // Windows writes the long form of the path of a drive.
    let full = std::path::Path::new(text.strip_prefix(r"\\?\").unwrap_or(&text)).to_path_buf();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .iter()
        .filter(|d| full.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

/// The load of the processor between two calls of [`CpuMeter::sample`].
pub struct CpuMeter {
    system: sysinfo::System,
    primed: bool,
}

impl std::fmt::Debug for CpuMeter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CpuMeter").field("primed", &self.primed).finish()
    }
}

impl Default for CpuMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuMeter {
    /// A meter with no sample yet.
    pub fn new() -> Self {
        Self { system: sysinfo::System::new(), primed: false }
    }

    /// The load of all the cores since the previous call, in percent; the first call only
    /// records the starting point and returns `None`, as a load needs two readings.
    pub fn sample(&mut self) -> Option<f32> {
        self.system.refresh_cpu_usage();
        if !self.primed {
            self.primed = true;
            return None;
        }
        let usage = self.system.global_cpu_usage();
        usage.is_finite().then_some(usage.clamp(0.0, 100.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEMINFO: &str = "MemTotal:       16324252 kB\nMemFree:         1000000 kB\nMemAvailable:    8118992 kB\n";

    #[test]
    fn the_fields_of_meminfo_are_read_in_bytes() {
        assert_eq!(meminfo_field(MEMINFO, "MemTotal"), Some(16_324_252 * 1024));
        assert_eq!(meminfo_field(MEMINFO, "MemAvailable"), Some(8_118_992 * 1024));
        assert_eq!(meminfo_field(MEMINFO, "SwapTotal"), None);
        assert_eq!(meminfo_field("MemTotal: lots kB", "MemTotal"), None);
    }

    #[test]
    fn the_machine_reports_its_memory() {
        let total = total_memory_bytes().unwrap();
        let available = available_memory_bytes().unwrap();
        assert!(total > 0 && available > 0 && available <= total, "{available} of {total}");
    }

    #[test]
    fn the_free_space_is_the_one_of_the_disk_of_the_folder() {
        let dir = std::env::temp_dir();
        assert!(free_disk_bytes(&dir).unwrap() > 0);
        assert!(free_disk_bytes(&dir.join("not/there/yet")).is_some());
    }

    #[test]
    fn the_first_reading_of_the_processor_is_only_a_starting_point() {
        let mut meter = CpuMeter::new();
        assert_eq!(meter.sample(), None);
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let load = meter.sample().unwrap();
        assert!((0.0..=100.0).contains(&load), "{load}");
    }
}
