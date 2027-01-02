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
        let system = system_memory();
        available_of(system.total_memory(), system.available_memory(), system.used_memory())
    }
}

/// The available memory of a system that reports `total`, `available` and `used`. macOS takes the
/// compressed pages away from the free ones, and tells zero while there is still room: what is not
/// used counts then. `None` only when the system tells nothing, which the callers take as no limit.
#[cfg(any(not(target_os = "linux"), test))]
fn available_of(total: u64, available: u64, used: u64) -> Option<u64> {
    (total > 0).then(|| available.max(total.saturating_sub(used)).clamp(1, total))
}

/// The processors the work may use, as the user limited them; 0: all of them.
static CORE_LIMIT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// An error when an image of this size does not fit in the memory that is free: asking for more
/// than there is would end the program.
pub fn room_for_image(width: usize, height: usize, channels: usize) -> crate::Result<()> {
    let bytes = width as u128 * height as u128 * channels as u128 * 4;
    if available_memory_bytes().is_some_and(|free| bytes > u128::from(free)) || bytes > usize::MAX as u128 / 2 {
        let gb = bytes as f64 / (1u64 << 30) as f64;
        return Err(crate::Error::param("size", format!("an image of {width}x{height} needs {gb:.1} GB of memory, more than is free")));
    }
    Ok(())
}

/// Limits the processors the work uses from now on (`None`: all of them).
pub fn limit_cores(limit: Option<usize>) {
    CORE_LIMIT.store(limit.unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
}

/// The logical processors of the machine.
pub fn all_cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// The processors the work may use: all of them, or as many as [`limit_cores`] says.
pub fn cores() -> usize {
    match CORE_LIMIT.load(std::sync::atomic::Ordering::Relaxed) {
        0 => all_cores(),
        limit => limit.min(all_cores()),
    }
}

/// Runs `work` with at most `limit` processors for its parallel loops, those of the libraries it
/// calls included. Work already inside such a group, or without a limit under the processors of
/// the machine, runs where it is.
pub fn with_cores<T: Send>(limit: usize, work: impl FnOnce() -> T + Send) -> T {
    if limit >= all_cores() || rayon::current_thread_index().is_some() {
        return work();
    }
    // the command goes on in a thread of the group, with the room of a main thread
    match rayon::ThreadPoolBuilder::new().num_threads(limit.max(1)).stack_size(8 << 20).build() {
        Ok(pool) => {
            let stop = crate::stop::token();
            pool.install(|| stop.carry(work))
        }
        Err(_) => work(),
    }
}

/// Lets the process open as many files as the system allows it: a stack keeps every frame open,
/// and the usual limits are 256 files on macOS and 1024 on Linux. Windows has none to raise.
pub fn raise_file_limit() {
    #[cfg(unix)]
    {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        let now = getrlimit(Resource::Nofile);
        let most = now.maximum.unwrap_or(u64::MAX).min(1 << 18);
        // macOS may refuse more than `OPEN_MAX`, 10240
        for wanted in [most, most.min(10_240)] {
            if now.current.is_none_or(|c| c >= wanted)
                || setrlimit(Resource::Nofile, Rlimit { current: Some(wanted), maximum: now.maximum }).is_ok()
            {
                return;
            }
        }
    }
}

/// The space left for a file in `dir`, in bytes, on the disk that holds it (the folder may not
/// exist yet); `None` where the system does not tell, as on some network folders.
pub fn free_disk_bytes(dir: &std::path::Path) -> Option<u64> {
    let there = dir.ancestors().find(|p| p.exists())?;
    let full = std::fs::canonicalize(there).ok()?;
    // the disk is asked itself: the list of the disks leaves out some file systems of Linux
    #[cfg(target_os = "linux")]
    if let Ok(s) = rustix::fs::statvfs(&full) {
        return Some(s.f_bavail.saturating_mul(s.f_frsize));
    }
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
#[test]
fn work_with_a_limit_stays_on_its_processors_and_can_be_stopped() {
    if all_cores() < 3 {
        return;
    }
    let inside = with_cores(2, || (rayon::current_num_threads(), with_cores(1, rayon::current_num_threads)));
    assert_eq!(inside, (2, 2));
    assert_eq!(with_cores(usize::MAX, || 7), 7);
    let out = crate::stop::run(|| {
        with_cores(2, || {
            assert!(crate::stop::active());
            crate::stop::request();
            crate::stop::point();
        });
    });
    assert!(out.is_none());
    with_cores(2, || assert!(!crate::stop::active()));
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
    fn a_machine_short_of_memory_is_not_one_without_a_limit() {
        const GB: u64 = 1 << 30;
        assert_eq!(available_of(16 * GB, 6 * GB, 9 * GB), Some(7 * GB));
        assert_eq!(available_of(16 * GB, 0, 15 * GB), Some(GB));
        assert_eq!(available_of(16 * GB, 0, 17 * GB), Some(1));
        assert_eq!(available_of(0, 0, 0), None);
    }

    #[test]
    fn many_files_can_be_open_together() {
        raise_file_limit();
        let path = std::env::temp_dir().join(format!("astrot-many-files-{}", std::process::id()));
        std::fs::write(&path, b"x").unwrap();
        let open: Vec<std::fs::File> = (0..1500).map_while(|_| std::fs::File::open(&path).ok()).collect();
        assert_eq!(open.len(), 1500);
        drop(open);
        std::fs::remove_file(&path).unwrap();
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
