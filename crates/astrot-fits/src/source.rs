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

//! Where the bytes of a FITS file come from: a buffer, or the file itself, of which only the parts
//! asked for are read. A sequence kept in one file can be larger than the memory.

use std::borrow::Cow;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use astrot_core::{Error, Result};

pub(crate) trait Source {
    fn size(&self) -> usize;
    /// The bytes `start .. end`; `what` says what is wrong when the file ends before.
    fn get(&mut self, start: usize, end: usize, what: &str) -> Result<Cow<'_, [u8]>>;
}

impl Source for &[u8] {
    fn size(&self) -> usize {
        self.len()
    }
    fn get(&mut self, start: usize, end: usize, what: &str) -> Result<Cow<'_, [u8]>> {
        (**self).get(start..end).map(Cow::Borrowed).ok_or_else(|| Error::format("FITS", what))
    }
}

/// An open file.
pub(crate) struct Opened<'a> {
    file: &'a mut File,
    path: &'a Path,
    size: usize,
}

impl<'a> Opened<'a> {
    pub fn new(file: &'a mut File, path: &'a Path) -> Result<Self> {
        let size = file.metadata().map_err(|e| Error::io(path, e))?.len();
        let size = usize::try_from(size).map_err(|_| Error::format("FITS", "data size overflow"))?;
        Ok(Self { file, path, size })
    }
}

impl Source for Opened<'_> {
    fn size(&self) -> usize {
        self.size
    }
    fn get(&mut self, start: usize, end: usize, what: &str) -> Result<Cow<'_, [u8]>> {
        if start > end || end > self.size {
            return Err(Error::format("FITS", what));
        }
        let mut bytes = vec![0u8; end - start];
        self.file.seek(SeekFrom::Start(start as u64)).map_err(|e| Error::io(self.path, e))?;
        self.file.read_exact(&mut bytes).map_err(|e| Error::io(self.path, e))?;
        Ok(Cow::Owned(bytes))
    }
}
