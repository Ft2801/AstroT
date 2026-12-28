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

//! Polling policy for headless live stacking. A stable size and modification
//! time are a readiness heuristic, not a guarantee that a camera has closed a
//! file. Acquisition software should preferably write elsewhere and rename.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const STABLE_FOR: Duration = Duration::from_secs(2);
const FRAME_EXTENSIONS: &[&str] =
    &["fit", "fits", "fts", "fz", "xisf", "tif", "tiff", "cr2", "cr3", "nef", "arw", "dng", "raf", "orf", "rw2"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Fingerprint {
    length: u64,
    modified: Option<SystemTime>,
}

#[derive(Debug, Clone)]
struct Observation {
    fingerprint: Fingerprint,
    since: Instant,
}

#[derive(Debug, Clone)]
pub(crate) struct LiveWatch {
    dir: PathBuf,
    excluded: HashSet<PathBuf>,
    observed: HashMap<PathBuf, Observation>,
    processed: HashSet<PathBuf>,
    failed: HashMap<PathBuf, Fingerprint>,
}

fn absolute(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn candidate_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return false };
    let lower = name.to_ascii_lowercase();
    // The files the session writes itself: the stacks (one per filter: `live_ha_stack_`), the
    // frames it registers and their registered copies.
    let own = ["live_stack_", "r_live_", "live_pp_", "live_input_", "live_ref_"].iter().any(|p| lower.starts_with(p))
        || lower.starts_with("live_") && lower.contains("_stack_");
    if lower.starts_with('.') || own {
        return false;
    }
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| FRAME_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

impl LiveWatch {
    pub(crate) fn new(dir: &Path, excluded: impl IntoIterator<Item = PathBuf>) -> io::Result<Self> {
        let dir = std::fs::canonicalize(dir)?;
        if !dir.is_dir() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "watch path is not a directory"));
        }
        Ok(Self {
            dir,
            excluded: excluded.into_iter().map(|p| absolute(&p)).collect(),
            observed: HashMap::new(),
            processed: HashSet::new(),
            failed: HashMap::new(),
        })
    }

    /// Return at most one candidate; do not mark it processed until the caller
    /// reports the outcome. Existing frames are eligible, just like the GUI.
    pub(crate) fn next_ready(&mut self, now: Instant) -> io::Result<Option<PathBuf>> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(&self.dir)? {
            let entry = entry?;
            let path = entry.path();
            if !candidate_name(&path) || !entry.file_type()?.is_file() {
                continue;
            }
            let path = absolute(&path);
            if self.excluded.contains(&path) || self.processed.contains(&path) {
                continue;
            }
            // A camera can rename or delete a file while we inspect the folder.
            let metadata = match entry.metadata() {
                Ok(m) => m,
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err),
            };
            let fingerprint = Fingerprint { length: metadata.len(), modified: metadata.modified().ok() };
            files.push((path, fingerprint));
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let present: HashSet<PathBuf> = files.iter().map(|(path, _)| path.clone()).collect();
        self.observed.retain(|path, _| present.contains(path));
        self.failed.retain(|path, _| present.contains(path));
        let mut ready = None;
        for (path, fingerprint) in files {
            let entry = self.observed.entry(path.clone()).or_insert_with(|| Observation { fingerprint: fingerprint.clone(), since: now });
            if entry.fingerprint != fingerprint {
                *entry = Observation { fingerprint: fingerprint.clone(), since: now };
            }
            let unchanged_failure = self.failed.get(&path) == Some(&fingerprint);
            if ready.is_none() && fingerprint.length > 0 && !unchanged_failure && now.saturating_duration_since(entry.since) >= STABLE_FOR {
                ready = Some(path);
            }
        }
        Ok(ready)
    }

    /// A failed unchanged file is reported once. A later rewrite is retried;
    /// a successfully processed pathname is never stacked a second time.
    pub(crate) fn mark(&mut self, path: &Path, success: bool) {
        let path = absolute(path);
        if success {
            self.processed.insert(path.clone());
            self.failed.remove(&path);
            self.observed.remove(&path);
        } else if let Some(observation) = self.observed.get(&path) {
            self.failed.insert(path, observation.fingerprint.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files a session writes in the folder it watches are never taken as new frames.
    #[test]
    fn the_files_of_the_session_are_not_frames() {
        let own = [
            "live_stack_00001.fit",
            "live_Ha_stack_00001.fit",
            "live_OIII_stack_00002.fits",
            "live_ref_00002.fit",
            "r_live_ref_00002.fit",
            "r_live_SII_stack_00003.fit",
        ];
        for name in own {
            assert!(!candidate_name(Path::new(name)), "{name}");
        }
        for name in ["Light_Ha_0001.fit", "live.fit", "frame_live_stack.fits", "M42_live_00001.fit"] {
            assert!(candidate_name(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn waits_for_stability_excludes_masters_and_outputs_and_never_repeats_success() {
        let dir = std::env::temp_dir().join(format!("astrot-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.fit", "dark.fit", "live_stack_00001.fit", "live_pp_a.fit", ".hidden.fit", "notes.txt"] {
            std::fs::write(dir.join(name), b"frame").unwrap();
        }
        let mut watch = LiveWatch::new(&dir, [dir.join("dark.fit")]).unwrap();
        let t = Instant::now();
        assert_eq!(watch.next_ready(t).unwrap(), None);
        assert_eq!(watch.next_ready(t + Duration::from_secs(1)).unwrap(), None);
        let ready = watch.next_ready(t + Duration::from_secs(2)).unwrap().unwrap();
        assert_eq!(ready, absolute(&dir.join("a.fit")));
        watch.mark(&ready, true);
        assert_eq!(watch.next_ready(t + Duration::from_secs(5)).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_file_is_retried_only_if_it_changes_and_becomes_stable_again() {
        let dir = std::env::temp_dir().join(format!("astrot-watch-retry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("light.fit");
        std::fs::write(&file, b"partial").unwrap();
        let mut watch = LiveWatch::new(&dir, []).unwrap();
        let t = Instant::now();
        watch.next_ready(t).unwrap();
        let ready = watch.next_ready(t + Duration::from_secs(2)).unwrap().unwrap();
        watch.mark(&ready, false);
        assert_eq!(watch.next_ready(t + Duration::from_secs(10)).unwrap(), None);
        std::fs::write(&file, b"complete and longer").unwrap();
        assert_eq!(watch.next_ready(t + Duration::from_secs(11)).unwrap(), None);
        assert_eq!(watch.next_ready(t + Duration::from_secs(13)).unwrap(), Some(ready));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
