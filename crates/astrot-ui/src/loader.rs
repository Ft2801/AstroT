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

//! Images opened without blocking the interface, the way the reference does it (`MainWindow::openFile`,
//! `MainWindow::dropEvent`): the files are read on background threads (one per core but one, a
//! single one when the batch holds a large file), the
//! results wait in a queue, and the interface shows one of them every 50 ms
//! (`m_imageDisplayTimer`), so a selection of large files never freezes the window.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use astrot_core::Image;

/// The size from which a file of a batch is read alone, 128 MB.
const LARGE_FILE: u64 = 128 << 20;

/// The interval of the reference's display timer between two images of a batch.
pub const DISPLAY_INTERVAL: f64 = 0.05;

/// One file read by a worker: every image it holds, as `MainWindow::loadImageFile` lists them.
pub struct Loaded {
    /// The resolved path of the file.
    pub path: PathBuf,
    /// What the file held: one entry per image HDU of a FITS or image of an XISF with its name
    /// (`Some` when there is more than one, the reference's `file [name]` titles), a single
    /// unnamed image otherwise, or the reason the file could not be read.
    pub result: Result<Vec<(Option<String>, Image)>, String>,
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = self.result.as_ref().map(|v| v.len()).unwrap_or(0);
        f.debug_struct("Loaded").field("path", &self.path).field("ok", &self.result.is_ok()).field("images", &n).finish()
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
    matches!(
        ext.as_str(),
        "fits" | "fit" | "fts" | "fz" | "xisf" | "tiff" | "tif" | "png" | "jpg" | "jpeg" | "webp" | "bmp" | "jxl" | "pnm" | "ppm" | "pgm"
    ) || astrot_io::raw::is_raw_ext(&ext)
}

impl Loader {
    /// True while files are read or wait to be shown.
    pub fn busy(&self) -> bool {
        self.in_flight > 0 || !self.ready.is_empty()
    }

    /// Reads `paths` on `cores - 1` background threads; each result is queued and wakes `window`,
    /// which otherwise draws nothing until the mouse moves over it.
    pub fn start(&mut self, paths: Vec<PathBuf>, window: Option<&egui::Context>) {
        if paths.is_empty() {
            return;
        }
        if !self.busy() {
            self.total = 0;
            self.done = 0;
        }
        self.total += paths.len();
        self.in_flight += paths.len();
        // Large frames are read one after the other: several of them at once take the memory and
        // the cores the window needs to show the first, and every image arrives later.
        let large = paths.iter().any(|p| std::fs::metadata(p).is_ok_and(|m| m.len() >= LARGE_FILE));
        let workers = if large { 1 } else { astrot_core::host::cores().saturating_sub(1).max(1).min(paths.len()) };
        let queue = Arc::new(Mutex::new(VecDeque::from(paths)));
        if let Some(window) = window {
            window.request_repaint();
        }
        for _ in 0..workers {
            let (queue, tx, window) = (queue.clone(), self.tx.clone(), window.cloned());
            let _ = std::thread::Builder::new().name("astrot-image-load".into()).spawn(move || {
                loop {
                    let next = queue.lock().map(|mut q| q.pop_front()).unwrap_or(None);
                    let Some(path) = next else { break };
                    // `MainWindow::loadImageFile`: the image HDUs of a FITS and the images of an
                    // XISF each become a view of their own, the rest a single image. The engine's
                    // scaling (`load_plan`) is the one the console and `Session::open_all` use, so
                    // the same file reads the same whichever door opens it.
                    let result = astrot_core::catch_panic("load", || astrot_io::load_all_plan(&path)).map_err(|e| e.to_string());
                    if tx.send(Loaded { path, result }).is_err() {
                        break;
                    }
                    if let Some(window) = &window {
                        window.request_repaint();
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
        for ok in [
            "a.fits", "a.FIT", "a.fts", "a.fit.fz", "b.xisf", "c.tif", "c.TIFF", "d.png", "e.jpg", "e.jpeg", "e.webp", "e.bmp", "e.jxl",
            "e.ppm", "e.pgm", "f.cr2", "g.NEF", "h.dng",
        ] {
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
        let ctx = egui::Context::default();
        let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = woken.clone();
        ctx.set_request_repaint_callback(move |_| {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        loader.start(paths, Some(&ctx));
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
        assert!(woken.load(std::sync::atomic::Ordering::Relaxed) > 0, "the window is woken, with no mouse over it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `MainWindow::loadImageFile`: what the loader hands over is the list of images the file
    /// holds (one entry, unnamed, for a single-image file), not a bare image: the views and the
    /// summary line of the reference are built from that list by `Session::add_opened`.
    #[test]
    fn a_file_is_read_as_the_list_of_images_it_holds() {
        let dir = std::env::temp_dir().join(format!("astrot_loader_list_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = Image::filled(4, 3, 1, 0.25).unwrap();
        let path = dir.join("one.fit");
        astrot_io::save(&path, &img, &astrot_io::SaveOptions::default()).unwrap();

        let mut loader = Loader::default();
        loader.start(vec![path], None);
        let (mut loaded, mut t) = (None, 0.0);
        while loader.busy() {
            if let Some((l, _, _)) = loader.next(t) {
                loaded = Some(l);
                break;
            }
            t += DISPLAY_INTERVAL;
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let images = loaded.expect("the file is shown").result.expect("the file reads");
        assert_eq!(images.len(), 1, "a single-image file is one image");
        assert!(images[0].0.is_none(), "and it has no extension name to show");
        assert_eq!(images[0].1.data(), img.data(), "and its pixels are the file's, unscaled: .25 stays .25");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
