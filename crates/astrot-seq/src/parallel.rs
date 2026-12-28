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

//! The parallel frame processing of the reference (`generic_sequence_worker`): the frames of a
//! sequence are processed by as many workers as the memory and the thread limit allow
//! (`seq_compute_mem_limits`, `compute_nb_images_fit_memory`), each worker loading, processing
//! and saving its own frame; the results come back in the order of the frames.

/// The default of `com.pref.memory_ratio`: the share of the available memory the processing may use.
pub const MEMORY_RATIO: f64 = 0.9;

static MEMORY_RATIO_BITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `setmem`: the share of the available memory the processing may use from now on.
pub fn set_memory_ratio(ratio: f64) {
    MEMORY_RATIO_BITS.store(ratio.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

fn memory_ratio() -> f64 {
    match MEMORY_RATIO_BITS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => MEMORY_RATIO,
        bits => f64::from_bits(bits),
    }
}

/// `com.max_thread`: the logical processors the work may use.
pub fn max_threads() -> usize {
    astrot_core::host::cores()
}

/// `get_max_memory_in_MB` with the memory ratio of the reference: the memory the processing
/// may use, in MB (`None` when the system does not say how much memory is available).
pub fn max_memory_mb() -> Option<u64> {
    let bytes = astrot_core::host::available_memory_bytes()?;
    Some((memory_ratio() * bytes as f64 / (1024.0 * 1024.0)).round() as u64)
}

/// The size of one image in MB (`compute_nb_images_fit_memory_from_dimensions`), at least 1.
pub fn image_mb(width: usize, height: usize, layers: usize, bytes_per_sample: usize) -> u64 {
    ((width as u64 * height as u64 * layers as u64 * bytes_per_sample as u64) / (1024 * 1024)).max(1)
}

/// `seq_compute_mem_limits`: how many frames are processed at once when each worker needs
/// `required_mb` of memory, at most the thread limit and the number of frames, at least one.
pub fn parallel_images(required_mb: u64, frames: usize) -> usize {
    let threads = max_threads();
    let by_memory = max_memory_mb().map_or(threads, |avail| (avail / required_mb.max(1)) as usize);
    by_memory.min(threads).min(frames).max(1)
}

/// `compute_thread_distribution(nb_workers, max)`: the threads each worker may use inside its
/// own image, the remainder going to the first workers.
pub fn threads_per_worker(workers: usize) -> Vec<usize> {
    let max = max_threads();
    let workers = workers.max(1);
    let (base, mut rem) = (max / workers, max % workers);
    (0..workers)
        .map(|_| {
            let mut t = base;
            if rem > 0 {
                t += 1;
                rem -= 1;
            }
            t.max(1)
        })
        .collect()
}

/// Run `work` on every item, at most `workers` items at once, and return the results in the
/// order of the items. As `generic_sequence_worker` with `compute_thread_distribution`, every
/// worker owns its share of the processors: the parallel loops inside its images run on its own
/// threads only, so the images do not wait for each other. One worker runs everything on the
/// calling thread.
pub fn map_ordered<I, T, F>(items: &[I], workers: usize, work: F) -> Vec<T>
where
    I: Sync,
    T: Send,
    F: Fn(&I) -> T + Sync,
{
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let workers = workers.min(items.len());
    if workers <= 1 {
        return items
            .iter()
            .map(|i| {
                astrot_core::stop::point();
                work(i)
            })
            .collect();
    }
    let next = AtomicUsize::new(0);
    let slots: Mutex<Vec<Option<T>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    let stop = astrot_core::stop::token();
    let run = || loop {
        if stop.requested() {
            break;
        }
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(item) = items.get(i) else { break };
        let out = work(item);
        if let Ok(mut s) = slots.lock() {
            s[i] = Some(out);
        }
    };
    std::thread::scope(|scope| {
        for threads in threads_per_worker(workers) {
            let run = &run;
            scope.spawn(move || match rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
                Ok(pool) => pool.install(run),
                Err(_) => run(),
            });
        }
    });
    // the frames in hand are finished, the other ones are not started
    stop.point();
    slots.into_inner().unwrap_or_default().into_iter().flatten().collect()
}

/// The progress of `generic_sequence_worker` on the live log: after each image,
/// `<description>. Processing image <n> (<file>), <done / total>`.
#[derive(Debug)]
pub struct Progress {
    description: String,
    total: usize,
    done: std::sync::atomic::AtomicUsize,
}

impl Progress {
    pub fn new(description: impl Into<String>, total: usize) -> Self {
        Self { description: description.into(), total: total.max(1), done: std::sync::atomic::AtomicUsize::new(0) }
    }

    /// Image `index` (from 0) of the sequence, file `name`, is done.
    pub fn image_done(&self, index: usize, name: &str) {
        let done = self.done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        astrot_core::live::progress(
            &format!("{}. Processing image {} ({name})", self.description, index + 1),
            done as f64 / self.total as f64,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_leaves_out_the_frames_not_started() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let done = AtomicUsize::new(0);
        let items: Vec<usize> = (0..200).collect();
        let out = astrot_core::stop::run(|| {
            map_ordered(&items, 4, |_| {
                if done.fetch_add(1, Ordering::SeqCst) == 8 {
                    astrot_core::stop::request();
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            })
        });
        assert!(out.is_none());
        assert!(done.load(Ordering::SeqCst) < 30, "{}", done.load(Ordering::SeqCst));
    }

    #[test]
    fn the_results_keep_the_order_of_the_frames() {
        let items: Vec<usize> = (0..50).collect();
        let out = map_ordered(&items, 8, |i| i * 2);
        assert_eq!(out, items.iter().map(|i| i * 2).collect::<Vec<_>>());
    }

    #[test]
    fn the_threads_are_distributed_over_the_workers() {
        let t = threads_per_worker(max_threads());
        assert!(t.iter().all(|&n| n >= 1));
        assert_eq!(t.iter().sum::<usize>(), max_threads());
    }

    #[test]
    fn at_least_one_image_is_processed() {
        assert_eq!(parallel_images(u64::MAX, 9), 1);
        assert!(parallel_images(1, 9) <= 9);
    }
}
