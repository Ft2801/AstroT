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

//! The header of an image without its pixels, for the tools that go through whole folders.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use astrot_core::{Error, Metadata, Result};

use crate::FileFormat;

/// The first bytes of a camera file, where its shooting data are.
const START: u64 = 1 << 20;

/// What the header of an image says, with its width and height; a file that does not tell its
/// size without being decoded (the RAW files, the pictures) has 0 for both.
pub fn read_header(path: impl AsRef<Path>) -> Result<(Metadata, usize, usize)> {
    let path = path.as_ref();
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if crate::raw::is_raw_ext(&ext) {
        return shooting(path).map(|meta| (meta, 0, 0));
    }
    if ext == "fz" {
        return astrot_fits::read_metadata(path);
    }
    match crate::detect(path) {
        Some(FileFormat::Fits) => astrot_fits::read_metadata(path),
        Some(FileFormat::Xisf) => astrot_xisf::read_header(path),
        Some(FileFormat::Tiff) => tiff_header(path),
        Some(FileFormat::Jpeg) => shooting(path).map(|meta| (meta, 0, 0)),
        _ => Ok((Metadata::default(), 0, 0)),
    }
}

/// The shooting data of a camera file: its beginning is enough, the rest is read only when they
/// are further on.
fn shooting(path: &Path) -> Result<Metadata> {
    let read = |limit: u64| -> Result<Vec<u8>> {
        astrot_core::disk::retry(|| {
            let mut bytes = Vec::new();
            File::open(path)?.take(limit).read_to_end(&mut bytes).map(|_| bytes)
        })
        .map_err(|e| Error::io(path, e))
    };
    let mut meta = Metadata::default();
    let start = read(START)?;
    crate::exif::shooting_cards(&start, &mut meta);
    if start.len() as u64 == START && meta.get_f64("EXPTIME").is_none() {
        crate::exif::shooting_cards(&read(u64::MAX)?, &mut meta);
    }
    Ok(meta)
}

fn tiff_header(path: &Path) -> Result<(Metadata, usize, usize)> {
    let file = astrot_core::disk::retry(|| File::open(path)).map_err(|e| Error::io(path, e))?;
    let mut dec = tiff::decoder::Decoder::new(BufReader::new(file)).map_err(crate::tiff_err)?;
    let (w, h) = dec.dimensions().map_err(crate::tiff_err)?;
    let mut meta = Metadata::default();
    match dec.get_tag_ascii_string(tiff::tags::Tag::ImageDescription).ok().filter(|t| t.starts_with("SIMPLE  =")) {
        Some(text) => crate::header_cards(&text, &mut meta, h as usize),
        None => meta = shooting(path)?,
    }
    Ok((meta, w as usize, h as usize))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    /// The header read alone is the one of the whole image, in every format that keeps it.
    #[test]
    fn the_header_is_the_one_of_the_image() {
        let dir = std::env::temp_dir().join(format!("astrot-header-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut img = Image::from_planar(6, 4, 1, vec![0.25; 24]).unwrap();
        img.meta.set("IMAGETYP", CardValue::Str("Dark Frame".into()), "");
        img.meta.set("EXPTIME", CardValue::Real(300.0), "");
        for name in ["a.fit", "a.xisf"] {
            let path = dir.join(name);
            crate::save(&path, &img, &crate::SaveOptions::default()).unwrap();
            let (meta, w, h) = read_header(&path).unwrap();
            assert_eq!((w, h), (6, 4), "{name}");
            assert_eq!((meta.get_str("IMAGETYP").map(str::trim), meta.get_f64("EXPTIME")), (Some("Dark Frame"), Some(300.0)), "{name}");
        }
        std::fs::write(dir.join("a.nef"), b"not a tiff").unwrap();
        assert!(read_header(dir.join("a.nef")).unwrap().0.cards.is_empty());
        assert!(read_header(dir.join("none.fit")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
