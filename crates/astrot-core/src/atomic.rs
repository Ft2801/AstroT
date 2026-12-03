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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------

//! Replacement of a file in one step, so that a crash, a full disk or a power
//! loss never leaves a truncated result behind the previous one.
//!
//! The rule of the module: a destination is written to a temporary file in the
//! same directory, the bytes are flushed to the disk (`sync_all`), and only then
//! a rename publishes them. The rename is atomic on every file system the
//! suite supports: a reader sees the old file or the new one, never a mixed
//! state. The temporary file is removed if the write fails, and the name of a
//! temporary file left by an interrupted process is marked, so that a later
//! sweep can recognize it (`is_temporary`).
//!
//! The temporary file lives in the destination directory, not in the system
//! temporary directory, because a rename across file systems is a copy: the
//! atomic step would become a copy again and the promise would be lost.
//!
//! A destination that exists with the same bytes is left untouched (the rename
//! is skipped), which keeps the modification time of a re-exported identical
//! frame and avoids touching a file another reader has open.

use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, Result};

/// Prefix of every temporary file of the module: the suffix carries the process
/// id and a counter, and `is_temporary` recognizes it from a file name.
pub const TEMP_PREFIX: &str = ".astrot-write-";
/// Independent files published by this process, to keep the names distinct
/// when two threads write in the same directory in the same millisecond.
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// The temporary name of `path`: beside the destination, with the extension
/// preserved so that format detection by extension still works, and with a
/// name a sweep or the user can recognize.
pub fn temporary_path_for(path: &Path) -> PathBuf {
    let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp_name = format!("{TEMP_PREFIX}{}-{seq}-{file_name}", std::process::id());
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(temp_name),
        _ => PathBuf::from(temp_name),
    }
}

/// Whether a file name is a temporary file of this module (an interrupted
/// write, or one in progress in another process).
pub fn is_temporary(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(TEMP_PREFIX))
}

/// A temporary file that removes itself unless it is published.
///
/// `write_atomic` uses it; a caller that needs to build the file itself (a
/// streamed writer, a codec with its own file handle) creates it, writes into
/// `path()`, and calls `publish()` or lets the drop delete the partial file.
#[derive(Debug)]
pub struct StagedFile {
    path: PathBuf,
    destination: PathBuf,
    published: bool,
}

impl StagedFile {
    /// Stage a write for `destination`.
    pub fn new(destination: &Path) -> Result<Self> {
        let parent = parent_of(destination);
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(&parent).map_err(|e| Error::io(&parent, e))?;
        }
        let path = temporary_path_for(destination);
        // Create the file at once: a directory without write permission fails
        // here, before any byte is produced, with the destination in the error.
        match std::fs::File::create(&path) {
            Ok(_) => Ok(Self { path, destination: destination.to_path_buf(), published: false }),
            Err(e) => Err(Error::io(destination, e)),
        }
    }

    /// The temporary path the bytes go to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The destination the bytes will be published under.
    pub fn destination(&self) -> &Path {
        &self.destination
    }

    /// Open the temporary file for writing (truncating what `new` created).
    pub fn create(&self) -> Result<std::fs::File> {
        std::fs::File::create(&self.path).map_err(|e| Error::io(&self.destination, e))
    }

    /// Flush the bytes to the disk and rename the temporary file over the
    /// destination. The rename is the only step another process can observe.
    pub fn publish(mut self) -> Result<()> {
        let file = std::fs::OpenOptions::new().write(true).open(&self.path).map_err(|e| Error::io(&self.destination, e))?;
        file.sync_all().map_err(|e| Error::io(&self.destination, e))?;
        drop(file);
        std::fs::rename(&self.path, &self.destination).map_err(|e| Error::io(&self.destination, e))?;
        self.published = true;
        sync_parent(&self.destination);
        Ok(())
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        if !self.published {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Write `bytes` to `path` through a [`StagedFile`].
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let staged = StagedFile::new(path)?;
    {
        let mut file = staged.create()?;
        file.write_all(bytes).map_err(|e| Error::io(path, e))?;
        file.flush().map_err(|e| Error::io(path, e))?;
    }
    staged.publish()
}

/// Like [`write_atomic`], but nil when the destination already holds exactly
/// these bytes (the file and its modification time are left alone).
pub fn write_atomic_unless_identical(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Ok(existing) = std::fs::metadata(path) {
        if existing.len() == bytes.len() as u64 {
            if let Ok(current) = std::fs::read(path) {
                if current == bytes {
                    return Ok(());
                }
            }
        }
    }
    write_atomic(path, bytes)
}

/// Create the directory of `path` when it does not exist yet.
pub fn ensure_parent(path: &Path) -> Result<()> {
    let parent = parent_of(path);
    if parent.as_os_str().is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(&parent).map_err(|e| Error::io(&parent, e))
}

/// The parent a write of `path` goes to: `Path::parent`, with an empty path
/// mapped to the working directory.
fn parent_of(path: &Path) -> PathBuf {
    path.parent().filter(|p| !p.as_os_str().is_empty()).map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Flush the directory entry of a rename to the disk, so that the new name
/// survives a power loss too. Best effort: a platform that cannot open a
/// directory for reading (Windows) keeps the rename, which the system journals.
fn sync_parent(path: &Path) {
    #[cfg(unix)]
    {
        if let Some(parent) = path.parent() {
            let dir = if parent.as_os_str().is_empty() { Path::new(".") } else { parent };
            if let Ok(handle) = std::fs::File::open(dir) {
                let _ = handle.sync_all();
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// The name of `path` fits a filesystem path on the platform? The check is
/// explicit because a write that fails only at the end of a long export is
/// expensive: the components with a name longer than the limit of the platform
/// are reported before any work is done.
pub fn check_path_length(path: &Path) -> Result<()> {
    #[cfg(windows)]
    const NAME_LIMIT: usize = 255;
    #[cfg(unix)]
    const NAME_LIMIT: usize = 255;
    for component in path.components() {
        if let Component::Normal(name) = component {
            if name.to_string_lossy().chars().count() > NAME_LIMIT {
                return Err(Error::param("path", format!("a name of the path is longer than {NAME_LIMIT} characters: {}", path.display())));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-atomic-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_written_file_appears_only_at_the_end() {
        let dir = scratch("publish");
        let target = dir.join("out.fit");
        std::fs::write(&target, b"old").unwrap();
        let staged = StagedFile::new(&target).unwrap();
        {
            let mut file = staged.create().unwrap();
            file.write_all(b"new").unwrap();
        }
        assert_eq!(std::fs::read(&target).unwrap(), b"old", "the destination is untouched until the publish");
        staged.publish().unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_dropped_stage_leaves_no_temporary_file_and_no_partial_destination() {
        let dir = scratch("drop");
        let target = dir.join("keep.fit");
        std::fs::write(&target, b"previous").unwrap();
        {
            let staged = StagedFile::new(&target).unwrap();
            let mut file = staged.create().unwrap();
            file.write_all(b"half").unwrap();
            // `staged` is dropped here without publishing: a failed write.
        }
        assert_eq!(std::fs::read(&target).unwrap(), b"previous");
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "keep.fit")
            .collect();
        assert!(leftovers.is_empty(), "no temporary file survives a dropped write: {leftovers:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_temporary_name_beside_the_destination_is_recognizable_and_unique() {
        let target = Path::new("/data/lights/out.fit");
        let first = temporary_path_for(target);
        let second = temporary_path_for(target);
        assert_ne!(first, second, "two writes never share a temporary name");
        assert_eq!(first.parent(), target.parent(), "the temporary file lives beside the destination");
        assert!(is_temporary(&first), "the name is recognizable");
        assert!(!is_temporary(target));
        assert!(first.to_string_lossy().ends_with("out.fit"), "the extension is preserved: {first:?}");
    }

    #[test]
    fn identical_bytes_do_not_touch_the_destination() {
        let dir = scratch("identical");
        let target = dir.join("same.fit");
        std::fs::write(&target, b"content").unwrap();
        let before = std::fs::metadata(&target).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write_atomic_unless_identical(&target, b"content").unwrap();
        let after = std::fs::metadata(&target).unwrap().modified().unwrap();
        assert_eq!(before, after, "an identical export leaves the file and its date alone");
        write_atomic_unless_identical(&target, b"different").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"different");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_write_into_a_missing_directory_creates_it() {
        let dir = scratch("mkdir");
        let target = dir.join("deep").join("er").join("out.fit");
        write_atomic(&target, b"bytes").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"bytes");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_short_name_is_accepted_and_a_too_long_one_is_named() {
        assert!(check_path_length(Path::new("/data/lights/out.fit")).is_ok());
        let long = "x".repeat(300);
        let err = check_path_length(Path::new(&format!("/data/{long}.fit"))).expect_err("the name is too long");
        assert!(err.to_string().contains("longer than"), "{err}");
    }
}
