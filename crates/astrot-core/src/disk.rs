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

//! Reading folders and files that may live on a card, a stick or an external disk: the files a
//! system hides beside the images are left out, a read that fails for a moment is tried again,
//! and a copy is on the disk, whole, when it is said to be done.

use std::fs::File;
use std::io::{ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Whether `name` is one of the files and folders the systems keep for themselves: the ones that
/// start with a dot (macOS leaves a `._name.fit` beside every `name.fit` on a disk formatted for
/// Windows) and the folders Windows makes on every disk.
pub fn hidden(name: &str) -> bool {
    name.starts_with('.') || ["$RECYCLE.BIN", "System Volume Information"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// What a folder holds, without the [`hidden`] names; empty when it cannot be read.
pub fn entries(dir: &Path) -> Vec<PathBuf> {
    let listed = std::fs::read_dir(dir).into_iter().flatten().flatten();
    listed.filter(|e| !hidden(&e.file_name().to_string_lossy())).map(|e| e.path()).collect()
}

/// The pauses before a read is tried again: an external disk that lost the link for a moment, or
/// that was asleep, is back within them.
const PAUSES: [u64; 3] = [200, 800, 2000];

/// Runs `read` again when it fails for a reason that can pass. A file that is not there, or that
/// ends too early, fails at once.
pub fn retry<T>(mut read: impl FnMut() -> Result<T>) -> Result<T> {
    let mut first = match read() {
        Ok(v) => return Ok(v),
        Err(e) => e,
    };
    if !can_pass(&first) {
        return Err(first);
    }
    for pause in PAUSES {
        std::thread::sleep(Duration::from_millis(pause));
        match read() {
            Ok(v) => return Ok(v),
            // the disk may still be away
            Err(e) if can_pass(&e) || e.kind() == ErrorKind::NotFound => {}
            Err(e) => first = e,
        }
    }
    Err(first)
}

fn can_pass(e: &std::io::Error) -> bool {
    use ErrorKind::{
        InvalidData, InvalidInput, IsADirectory, NotADirectory, NotFound, OutOfMemory, PermissionDenied, UnexpectedEof, Unsupported,
    };
    !matches!(
        e.kind(),
        NotFound | PermissionDenied | UnexpectedEof | InvalidInput | InvalidData | IsADirectory | NotADirectory | OutOfMemory | Unsupported
    )
}

/// [`std::fs::read`] with [`retry`].
pub fn read(path: impl AsRef<Path>) -> Result<Vec<u8>> {
    let path = path.as_ref();
    retry(|| std::fs::read(path))
}

/// Fills `out` with the bytes of `file` from `start` on. When the read fails for a moment the file
/// is opened again from `path`: the link of a disk that came back is a new one.
pub fn read_at(file: &mut File, path: &Path, start: u64, out: &mut [u8]) -> Result<()> {
    let mut again = false;
    retry(|| {
        if again {
            *file = File::open(path)?;
        }
        again = true;
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(out)
    })
}

/// Copies a file and waits until the copy is on its disk, whole.
pub fn copy(from: &Path, to: &Path) -> Result<()> {
    let copied = (|| {
        let bytes = std::fs::copy(from, to)?;
        let file = std::fs::OpenOptions::new().write(true).open(to);
        // a read-only original makes a read-only copy, which cannot be asked to reach the disk
        if let Ok(file) = file {
            file.sync_all()?;
        }
        let (whole, there) = (std::fs::metadata(from)?.len(), std::fs::metadata(to)?.len());
        if bytes == whole && there == whole { Ok(()) } else { Err(std::io::Error::other("the copy is shorter than the original")) }
    })();
    if copied.is_err() {
        let _ = std::fs::remove_file(to);
    }
    copied
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_the_system_are_not_listed() {
        let dir = std::env::temp_dir().join(format!("astrot-disk-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("$Recycle.Bin")).unwrap();
        for name in ["a.fit", "._a.fit", ".DS_Store"] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        assert_eq!(entries(&dir), [dir.join("a.fit")]);
        assert!(entries(&dir.join("none")).is_empty());
        copy(&dir.join("a.fit"), &dir.join("b.fit")).unwrap();
        assert_eq!(read(dir.join("b.fit")).unwrap(), b"x");
        assert!(copy(&dir.join("none"), &dir.join("c.fit")).is_err() && !dir.join("c.fit").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_read_that_fails_for_a_moment_is_tried_again() {
        let mut left = 2;
        let read = retry(|| {
            left -= 1;
            if left > 0 { Err(std::io::Error::other("no link")) } else { Ok(5) }
        });
        assert_eq!(read.unwrap(), 5);
        let mut tried = 0;
        let ends = retry(|| -> Result<()> {
            tried += 1;
            Err(ErrorKind::UnexpectedEof.into())
        });
        assert!(ends.is_err() && tried == 1);
    }

    #[test]
    fn a_part_of_a_file_is_read_again_from_its_path() {
        let path = std::env::temp_dir().join(format!("astrot-disk-part-{}", std::process::id()));
        std::fs::write(&path, b"0123456789").unwrap();
        let mut file = File::open(&path).unwrap();
        let mut out = [0u8; 4];
        read_at(&mut file, &path, 3, &mut out).unwrap();
        assert_eq!(&out, b"3456");
        assert!(read_at(&mut file, &path, 8, &mut out).is_err());
        std::fs::remove_file(&path).unwrap();
    }
}
