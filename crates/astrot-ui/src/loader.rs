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

//! Images opened without blocking the interface, the way TStar does it (`MainWindow::openFile`,
//! `MainWindow::dropEvent`): the files are read on background threads (one per core but one), the
//! results wait in a queue, and the interface shows one of them every 50 ms
//! (`m_imageDisplayTimer`), so a selection of large files never freezes the window.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use astrot_core::Image;

/// The interval of TStar's display timer between two images of a batch.
pub const DISPLAY_INTERVAL: f64 = 0.05;

/// One file read by a worker.
pub struct Loaded {
    /// The resolved path of the file.
    pub path: PathBuf,
    /// The image, or the reason it could not be read.
    pub result: Result<Image, String>,
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Loaded").field("path", &self.path).field("ok", &self.result.is_ok()).finish()
    }
}

/// The batch being loaded: the files still to read, the images ready to show.
#[derive(Debug)]
pub struct Loader {
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
    ready: VecDeque<Loaded>,
    /// Files of the current batch still being read.
    in_flight: usize,
    /// Size of the current batch and how many of its files are done (the "i/n" of the log).
    total: usize,
    done: usize,
    /// When the last image was shown (the time base of [`DISPLAY_INTERVAL`]).
    last_shown: f64,
}

impl Default for Loader {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, ready: VecDeque::new(), in_flight: 0, total: 0, done: 0, last_shown: f64::NEG_INFINITY }
    }
}

/// The formats `MainWindow::dragEnterEvent` accepts: the standard images and the RAW containers.
pub fn accepts(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "fits" | "fit" | "xisf" | "tiff" | "tif" | "png" | "jpg" | "jpeg") || astrot_io::raw::is_raw_ext(&ext)
}

impl Loader {
    /// True while files are read or wait to be shown.
    pub fn busy(&self) -> bool {
        self.in_flight > 0 || !self.ready.is_empty()
    }

    /// Reads `paths` on `cores - 1` background threads; each result is queued.
    pub fn start(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if !self.busy() {
            self.total = 0;
            self.done = 0;
        }
        self.total += paths.len();
        self.in_flight += paths.len();
        let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).max(1).min(paths.len());
        let queue = Arc::new(Mutex::new(VecDeque::from(paths)));
        for _ in 0..workers {
            let (queue, tx) = (queue.clone(), self.tx.clone());
            let _ = std::thread::Builder::new().name("astrot-image-load".into()).spawn(move || {
                loop {
                    let next = queue.lock().map(|mut q| q.pop_front()).unwrap_or(None);
                    let Some(path) = next else { break };
                    let result = astrot_core::catch_panic("load", || astrot_io::load(&path)).map_err(|e| e.to_string());
                    if tx.send(Loaded { path, result }).is_err() {
                        break;
                    }
                }
            });
        }
    }

    /// The next image to show, at most one every [`DISPLAY_INTERVAL`] seconds, with its position
    /// in the batch (`i`, `n`).
    pub fn next(&mut self, now: f64) -> Option<(Loaded, usize, usize)> {
        while let Ok(loaded) = self.rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            self.ready.push_back(loaded);
        }
        if now - self.last_shown < DISPLAY_INTERVAL {
            return None;
        }
        let loaded = self.ready.pop_front()?;
        self.last_shown = now;
        self.done += 1;
        Some((loaded, self.done, self.total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_formats_of_the_drop_are_the_ones_tstar_accepts() {
        for ok in ["a.fits", "a.FIT", "b.xisf", "c.tif", "c.TIFF", "d.png", "e.jpg", "e.jpeg", "f.cr2", "g.NEF", "h.dng"] {
            assert!(accepts(Path::new(ok)), "{ok}");
        }
        for no in ["a.txt", "b", "c.ssf", "d.zip"] {
            assert!(!accepts(Path::new(no)), "{no}");
        }
    }

    #[test]
    fn a_batch_is_read_in_the_background_and_shown_one_image_at_a_time() {
        let dir = std::env::temp_dir().join(format!("astrot_loader_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut paths = Vec::new();
        for i in 0..3 {
            let img = Image::filled(4, 3, 1, i as f32 / 4.0).unwrap();
            let path = dir.join(format!("f{i}.fit"));
            astrot_io::save(&path, &img, &astrot_io::SaveOptions::default()).unwrap();
            paths.push(path);
        }
        paths.push(dir.join("missing.fit"));
        let mut loader = Loader::default();
        loader.start(paths);
        assert!(loader.busy());
        let (mut shown, mut failed, mut t) = (0, 0, 0.0);
        while loader.busy() {
            if let Some((loaded, i, n)) = loader.next(t) {
                assert_eq!(n, 4);
                assert_eq!(i, shown + failed + 1);
                if loaded.result.is_ok() {
                    shown += 1
                } else {
                    failed += 1
                }
                // A second image in the same instant waits for the display interval.
                assert!(loader.next(t).is_none());
            }
            t += DISPLAY_INTERVAL;
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!((shown, failed), (3, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
