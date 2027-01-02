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

//! Replacement of a file in one step, so that a crash, a full disk or a power
//! loss never leaves a truncated result behind the previous one.
//!
//! The rule of the module: a destination is written to a temporary file in the
//! same directory, the bytes are flushed to the disk (`sync_all`), and only then
//! a rename publishes them. The rename is atomic on every file system the
//! suite supports: a reader sees the old file or the new one, never a mixed
//! state. The temporary file is removed if the write fails, and the name of a
//! temporary file left by an interrupted process is marked, so that the next
//! write in the same folder removes it once it is a day old (`sweep`).
//!
//! The temporary file lives in the destination directory, not in the system
//! temporary directory, because a rename across file systems is a copy: the
//! atomic step would become a copy again and the promise would be lost.
//!
//! A destination that exists with the same bytes is left untouched (the rename
//! is skipped), which keeps the modification time of a re-exported identical
//! frame and avoids touching a file another reader has open.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, Result};

/// Prefix of every temporary file of the module: the suffix carries the process
/// id and a counter.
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
    // the end of a long name, so that the prefix does not take it past the limit of the system
    let from = file_name.len().saturating_sub(180);
    let from = (from..=file_name.len()).find(|&i| file_name.is_char_boundary(i)).unwrap_or(0);
    let file_name = &file_name[from..];
    let temp_name = format!("{TEMP_PREFIX}{}-{seq}-{file_name}", std::process::id());
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(temp_name),
        _ => PathBuf::from(temp_name),
    }
}

/// How old a temporary file has to be before it counts as left behind: no write lasts that long.
const LEFT_BEHIND: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// Remove from `dir` the temporary files of processes that ended half way, once per folder and
/// per run.
fn sweep(dir: &Path) {
    static SWEPT: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    let first = SWEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(dir.to_path_buf());
    if first {
        remove_left_behind(dir);
    }
}

fn remove_left_behind(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(TEMP_PREFIX)
            && let Ok(meta) = entry.metadata()
            && meta.is_file()
            && meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > LEFT_BEHIND)
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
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
        // on Windows `M42:Ha.fit` would be a hidden part of a file `M42`, and the others are refused
        if cfg!(windows)
            && let Some(name) = destination.file_name().map(|n| n.to_string_lossy())
            && let Some(wrong) = name.chars().find(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        {
            let why = format!("a file name cannot hold the character {wrong}");
            return Err(Error::io(destination, std::io::Error::new(std::io::ErrorKind::InvalidInput, why)));
        }
        let parent = parent_of(destination);
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(&parent).map_err(|e| Error::io(&parent, e))?;
        }
        sweep(&parent);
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
        replace(&self.path, &self.destination).map_err(|e| Error::io(&self.destination, e))?;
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

/// [`std::fs::rename`] over an existing file. On Windows an antivirus or an indexer may hold the
/// file for a moment just after it was written: the rename is tried again for half a second.
pub fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut left = if cfg!(windows) { 10 } else { 0 };
    loop {
        match std::fs::rename(from, to) {
            // 5: access denied, 32: sharing violation
            Err(e) if left > 0 && matches!(e.raw_os_error(), Some(5 | 32)) => {
                left -= 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            done => return done,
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

/// A drop-in for [`std::fs::write`] for the files of the user (scripts, presets, tables): the
/// previous file stays whole when the disk is full or the program ends half way.
///
/// It behaves like the plain write in everything else: a missing folder is an error, a link is
/// followed, the permissions of the file stay, and a folder that takes no new file still lets an
/// existing one be written in place.
pub fn save(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    save_with(path.as_ref(), bytes.as_ref(), true)
}

/// [`save`] without waiting for the disk, for files written many times in a run.
pub fn save_quick(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    save_with(path.as_ref(), bytes.as_ref(), false)
}

fn save_with(path: &Path, bytes: &[u8], sync: bool) -> std::io::Result<()> {
    let link = path.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink());
    let target = if link { std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()) } else { path.to_path_buf() };
    let before = std::fs::metadata(&target).ok();
    // a device or a pipe has no name to put a new file under, and a rename would go over a
    // read-only file on some systems
    if before.as_ref().is_some_and(|m| !m.is_file() || m.permissions().readonly()) {
        return std::fs::write(&target, bytes);
    }
    let temp = temporary_path_for(&target);
    let staged = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        if let Some(m) = &before {
            let _ = file.set_permissions(m.permissions());
        }
        if sync {
            file.sync_all()?;
        }
        drop(file);
        replace(&temp, &target)
    })();
    let Err(error) = staged else {
        if sync {
            sync_parent(&target);
        }
        return Ok(());
    };
    let _ = std::fs::remove_file(&temp);
    // 32: sharing violation, a program that has the file open but lets others write in it
    if before.is_some() && (error.kind() == std::io::ErrorKind::PermissionDenied || (cfg!(windows) && error.raw_os_error() == Some(32))) {
        return std::fs::write(&target, bytes);
    }
    Err(error)
}

/// Like [`write_atomic`], but nil when the destination already holds exactly
/// these bytes (the file and its modification time are left alone).
pub fn write_atomic_unless_identical(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Ok(existing) = std::fs::metadata(path)
        && existing.len() == bytes.len() as u64
        && let Ok(current) = std::fs::read(path)
        && current == bytes
    {
        return Ok(());
    }
    write_atomic(path, bytes)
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
    fn save_replaces_the_file_and_leaves_nothing_beside_it() {
        let dir = scratch("save");
        let target = dir.join("script.atsf");
        save(&target, "first").unwrap();
        save_quick(&target, "second").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"second");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        // a missing folder is an error, as with the plain write, and is not made
        assert!(save(dir.join("none").join("a.txt"), "x").is_err());
        assert!(!dir.join("none").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_the_old_temporary_files_are_removed() {
        let dir = scratch("sweep");
        let old = |name: &str| {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            file.set_modified(std::time::SystemTime::now() - LEFT_BEHIND * 2).unwrap();
        };
        old(".astrot-write-1-0-a.fit");
        old("light.fit");
        std::fs::write(dir.join(".astrot-write-2-0-b.fit"), "being written").unwrap();
        remove_left_behind(&dir);
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, [".astrot-write-2-0-b.fit", "light.fit"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_refuses_a_read_only_file_and_keeps_it() {
        let dir = scratch("readonly");
        let target = dir.join("preset.xml");
        std::fs::write(&target, "kept").unwrap();
        let mut p = std::fs::metadata(&target).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&target, p).unwrap();
        let done = save(&target, "new");
        if cfg!(windows) {
            assert!(done.is_err());
            assert_eq!(std::fs::read(&target).unwrap(), b"kept");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let mut p = std::fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        std::fs::set_permissions(&target, p).unwrap();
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
        assert!(first.file_name().is_some_and(|n| n.to_string_lossy().starts_with(TEMP_PREFIX)), "the name is recognizable");
        assert!(first.to_string_lossy().ends_with("out.fit"), "the extension is preserved: {first:?}");
    }

    #[test]
    fn a_file_with_the_longest_name_is_written() {
        let dir = scratch("long");
        let target = dir.join(format!("{}.fit", "è".repeat(if cfg!(windows) { 100 } else { 125 })));
        write_atomic(&target, b"bytes").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"bytes");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_is_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = scratch("held");
        let target = dir.join("out.fit");
        std::fs::write(&target, b"old").unwrap();
        let held = std::fs::File::options().read(true).share_mode(0).open(&target).unwrap();
        let free = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(held);
        });
        write_atomic(&target, b"new").unwrap();
        free.join().unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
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
}
