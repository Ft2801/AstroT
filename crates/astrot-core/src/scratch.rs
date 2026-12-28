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

//! The temporary files of AstroT. Large ones go to the disk also where `/tmp` is in the memory, and
//! the copies of the open images that the tools read live in a folder of the session, which is
//! removed when AstroT closes, or by a later start when it could not close.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

const VIEWS: &str = "astrot-views-";
const LOCK: &str = "session.lock";
/// The folder all the sessions shared in the versions up to 1.2.
const SHARED: &str = "astrot-views";
const DAY: u64 = 86_400;

struct Session {
    dir: PathBuf,
    /// Held as long as the session lives: a crash lets it go.
    _lock: Option<File>,
}

/// How many sessions this process has begun: two in the same millisecond have two folders.
static BEGUN: AtomicU32 = AtomicU32::new(0);
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn session() -> MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folder of the temporary files. `/tmp` is in the memory on many Linux systems, `/var/tmp` is
/// on the disk; `TMPDIR` names another one.
pub fn folder() -> PathBuf {
    let disk = Path::new("/var/tmp");
    if cfg!(target_os = "linux") && std::env::var_os("TMPDIR").is_none() && disk.is_dir() {
        return disk.to_path_buf();
    }
    std::env::temp_dir()
}

/// A new folder only the user can read.
fn private(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(false).create(dir)
}

fn hold(dir: &Path) -> Option<File> {
    let file = File::options().create(true).truncate(false).write(true).open(dir.join(LOCK)).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// The folder of the copies of the open images, one for each running AstroT: the numbers of the
/// images begin again in each of them.
pub fn views() -> PathBuf {
    let mut session = session();
    if let Some(s) = &*session {
        return s.dir.clone();
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let begun = BEGUN.fetch_add(1, Ordering::Relaxed);
    let dir = folder().join(format!("{VIEWS}{}-{now}-{begun}", std::process::id()));
    // a folder that cannot be made is reported by who writes in it
    let lock = private(&dir).ok().and_then(|()| hold(&dir));
    *session = Some(Session { dir: dir.clone(), _lock: lock });
    dir
}

/// Removes the folder of the session.
pub fn end() {
    if let Some(Session { dir, _lock }) = session().take() {
        drop(_lock);
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn old(path: &Path) -> bool {
    let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    changed.and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > DAY)
}

/// Removes the folders of the sessions that could not close.
pub fn sweep() {
    sweep_in(&folder());
    let shared = std::env::temp_dir().join(SHARED);
    for file in std::fs::read_dir(&shared).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| old(p)) {
        let _ = std::fs::remove_file(file);
    }
    // only when it is empty
    let _ = std::fs::remove_dir(&shared);
}

fn sweep_in(root: &Path) {
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let dir = entry.path();
        if !entry.file_name().to_string_lossy().starts_with(VIEWS) || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let gone = match File::options().write(true).open(dir.join(LOCK)) {
            Ok(lock) => lock.try_lock().is_ok(),
            // the folder of a session that is starting has no lock yet
            Err(_) => old(&dir),
        };
        if gone {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_the_folders_of_closed_sessions_are_swept() {
        let root = std::env::temp_dir().join(format!("astrot scratch {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let made = |name: &str| {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("view1-r0.fit"), b"x").unwrap();
            dir
        };
        let (open, crashed, starting, other) =
            (made("astrot-views-1-1"), made("astrot-views-2-2"), made("astrot-views-3-3"), made("something else"));
        let lock = hold(&open).unwrap();
        drop(hold(&crashed).unwrap());
        sweep_in(&root);
        assert!(open.is_dir() && !crashed.exists() && starting.is_dir() && other.is_dir());
        drop(lock);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_session_has_one_folder_until_it_ends() {
        let mut names = std::collections::HashSet::new();
        for _ in 0..50 {
            let dir = views();
            assert_eq!(dir, views());
            assert!(dir.is_dir());
            std::fs::write(dir.join("view1-r0.fit"), b"x").unwrap();
            end();
            assert!(!dir.exists());
            assert!(names.insert(dir), "a folder of a closed session is never used again");
        }
    }
}
