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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use std::io::Read;
use std::path::Path;

use astrot_core::{Error, Result};

const EOCD_SIG: u32 = 0x06056b50;
const CENTRAL_SIG: u32 = 0x02014b50;
const LOCAL_SIG: u32 = 0x04034b50;

fn zip_err(reason: impl Into<String>) -> Error {
    Error::param("zip", reason.into())
}

fn u16le(b: &[u8], at: usize) -> Result<u16> {
    b.get(at..at + 2).map(|w| u16::from_le_bytes([w[0], w[1]])).ok_or_else(|| zip_err("truncated archive"))
}

fn u32le(b: &[u8], at: usize) -> Result<u32> {
    b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).ok_or_else(|| zip_err("truncated archive"))
}

/// One archive member: its path (as written in the archive) and its unpacked bytes.
#[derive(Debug)]
pub struct ZipEntry {
    pub name: String,
    pub data: Vec<u8>,
}

/// Read every file entry of `archive` (directory entries are skipped).
pub fn read_zip_entries(archive: &[u8]) -> Result<Vec<ZipEntry>> {
    // The End Of Central Directory record is found by scanning backwards for its signature
    // (the comment can make it sit anywhere in the last 64 KiB).
    let eocd_at = archive
        .windows(4)
        .rposition(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) == EOCD_SIG)
        .ok_or_else(|| zip_err("no end of central directory record"))?;
    let disk = u16le(archive, eocd_at + 4)?;
    let cd_disk = u16le(archive, eocd_at + 6)?;
    if disk != 0 || cd_disk != 0 {
        return Err(zip_err("multi-disk archives are not supported"));
    }
    let count = u16le(archive, eocd_at + 10)? as usize;
    let cd_size = u32le(archive, eocd_at + 12)? as usize;
    let cd_start = u32le(archive, eocd_at + 16)? as usize;
    let cd_end =
        cd_start.checked_add(cd_size).filter(|e| *e <= archive.len()).ok_or_else(|| zip_err("central directory outside the archive"))?;
    let cd = &archive[cd_start..cd_end];

    let mut entries = Vec::with_capacity(count);
    let mut at = 0usize;
    for _ in 0..count {
        if u32le(cd, at)? != CENTRAL_SIG {
            return Err(zip_err("bad central directory entry"));
        }
        let method = u16le(cd, at + 10)?;
        let compressed = u32le(cd, at + 20)? as usize;
        let unpacked = u32le(cd, at + 24)? as usize;
        let name_len = u16le(cd, at + 28)? as usize;
        let extra_len = u16le(cd, at + 30)? as usize;
        let comment_len = u16le(cd, at + 32)? as usize;
        let disk_start = u16le(cd, at + 34)?;
        let local_at = u32le(cd, at + 42)? as usize;
        if disk_start != 0 {
            return Err(zip_err("multi-disk archives are not supported"));
        }
        let name_bytes = cd.get(at + 46..at + 46 + name_len).ok_or_else(|| zip_err("truncated file name"))?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        at += 46 + name_len + extra_len + comment_len;
        if name.ends_with('/') {
            continue;
        }

        // The local header carries name and extra fields again; the data follows them.
        if u32le(archive, local_at)? != LOCAL_SIG {
            return Err(zip_err(format!("bad local file header for {name}")));
        }
        let l_name = u16le(archive, local_at + 26)? as usize;
        let l_extra = u16le(archive, local_at + 28)? as usize;
        let data_at = local_at + 30 + l_name + l_extra;
        let raw = archive.get(data_at..data_at + compressed).ok_or_else(|| zip_err(format!("truncated data of {name}")))?;
        let data = match method {
            0 => raw.to_vec(),
            8 => {
                let mut out = Vec::with_capacity(unpacked);
                flate2::read::DeflateDecoder::new(raw).read_to_end(&mut out).map_err(|e| zip_err(format!("cannot inflate {name}: {e}")))?;
                out
            }
            m => return Err(zip_err(format!("unsupported compression method {m} for {name}"))),
        };
        if data.len() != unpacked {
            return Err(zip_err(format!("size mismatch for {name}: expected {unpacked} bytes, got {}", data.len())));
        }
        entries.push(ZipEntry { name, data });
    }
    Ok(entries)
}

/// Validate one zip entry path for extraction inside `root`: no absolute paths, no `..`, no
/// drive prefixes (the sanitisation TStar applies in `ModelDownloaderWorker::extractZip`).
pub fn safe_entry_path(root: &Path, name: &str) -> Result<std::path::PathBuf> {
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(zip_err(format!("unsafe entry path {name}")));
    }
    let mut out = root.to_path_buf();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(zip_err(format!("unsafe entry path {name}")));
        }
        out.push(part);
    }
    Ok(out)
}

pub fn extract_zip_file_bounded(archive_path: &Path, staging: &Path, max_total: u64, max_entries: usize) -> Result<usize> {
    let file = std::fs::File::open(archive_path).map_err(|e| Error::io(archive_path, e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| zip_err(format!("invalid ZIP: {e}")))?;
    if zip.len() > max_entries {
        return Err(zip_err(format!("too many ZIP members: {}", zip.len())));
    }
    let mut total = 0u64;
    let mut written = 0usize;
    for idx in 0..zip.len() {
        let mut member = zip.by_index(idx).map_err(|e| zip_err(format!("ZIP entry {idx}: {e}")))?;
        let name = member.name().to_owned();
        if member.is_dir() {
            continue;
        }
        if member.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
            return Err(zip_err(format!("symlink entry is forbidden: {name}")));
        }
        total = total
            .checked_add(member.size())
            .filter(|n| *n <= max_total)
            .ok_or_else(|| zip_err("ZIP uncompressed size exceeds the installation limit"))?;
        let output = safe_entry_path(staging, &name)?;
        if output == staging {
            return Err(zip_err("ZIP entry has no filename"));
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let mut dest = std::fs::OpenOptions::new().write(true).create_new(true).open(&output).map_err(|e| Error::io(&output, e))?;
        let declared_size = member.size();
        let copied = std::io::copy(&mut (&mut member).take(declared_size.saturating_add(1)), &mut dest)
            .map_err(|e| zip_err(format!("cannot extract {name}: {e}")))?;
        if copied != declared_size {
            return Err(zip_err(format!("uncompressed size mismatch for {name}")));
        }
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a small archive in memory (one stored entry, one deflated entry).
    fn tiny_zip() -> (Vec<u8>, Vec<(String, Vec<u8>)>) {
        let files: Vec<(String, Vec<u8>)> = vec![("dir/answer.txt".into(), b"42".to_vec()), ("dir/client.xml".into(), vec![b'<'; 4096])];
        let payload: Vec<(String, usize, Vec<u8>, Vec<u8>)> = files
            .iter()
            .map(|(n, d)| {
                // Entry 0 is stored, entry 1 deflated: write the data through the encoder so the
                // archive carries a real deflate stream.
                let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
                use std::io::Write as _;
                let compressed = enc.write_all(d).and_then(|()| enc.finish()).expect("deflate the entry");
                let comp = if n.ends_with(".txt") { d.clone() } else { compressed };
                (n.clone(), if n.ends_with(".txt") { 0 } else { 8 }, comp, d.clone())
            })
            .collect();
        let mut out = Vec::new();
        let mut cdir = Vec::new();
        for (name, method, comp, raw) in &payload {
            let crc = 0u32; // the reader does not check the CRC
            let lh = out.len();
            out.extend_from_slice(&LOCAL_SIG.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&(*method as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(comp);

            cdir.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
            cdir.extend_from_slice(&20u16.to_le_bytes());
            cdir.extend_from_slice(&20u16.to_le_bytes());
            cdir.extend_from_slice(&0u16.to_le_bytes());
            cdir.extend_from_slice(&(*method as u16).to_le_bytes());
            cdir.extend_from_slice(&0u16.to_le_bytes());
            cdir.extend_from_slice(&0u16.to_le_bytes());
            cdir.extend_from_slice(&crc.to_le_bytes());
            cdir.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            cdir.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            cdir.extend_from_slice(&(name.len() as u16).to_le_bytes());
            cdir.extend_from_slice(&0u16.to_le_bytes()); // extra len
            cdir.extend_from_slice(&0u16.to_le_bytes()); // comment len
            cdir.extend_from_slice(&0u16.to_le_bytes()); // disk start
            cdir.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            cdir.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            cdir.extend_from_slice(&(lh as u32).to_le_bytes());
            cdir.extend_from_slice(name.as_bytes());
        }
        let cd_start = out.len();
        out.extend_from_slice(&cdir);
        out.extend_from_slice(&EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cdir.len() as u32).to_le_bytes());
        out.extend_from_slice(&(cd_start as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        (out, files)
    }

    #[test]
    fn streaming_extraction_is_bounded_and_checks_crc() {
        use std::io::{Cursor, Write as _};
        let dir = std::env::temp_dir().join(format!("astrot_zip_stream_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("test directory");
        let archive = dir.join("models.zip");
        let stage = dir.join("staging");
        std::fs::create_dir_all(&stage).expect("staging directory");
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file("models/stellar.onnx", options).expect("entry");
        writer.write_all(b"test model").expect("payload");
        std::fs::write(&archive, writer.finish().expect("final ZIP").into_inner()).expect("archive");
        assert!(extract_zip_file_bounded(&archive, &stage, 4, 10).is_err());
        assert_eq!(extract_zip_file_bounded(&archive, &stage, 100, 10).expect("extract"), 1);
        assert_eq!(std::fs::read(stage.join("models/stellar.onnx")).expect("read"), b"test model");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_ai4_archive_extracts_when_supplied() {
        let Ok(archive) = std::env::var("ASTROT_TEST_AI4_ZIP") else {
            return;
        };
        let stage = Path::new(&archive).parent().expect("archive parent").join(format!("astrot_ai4_extract_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&stage);
        std::fs::create_dir_all(&stage).expect("stage");
        let result = extract_zip_file_bounded(Path::new(&archive), &stage, 3_000_000_000, 256);
        if let Ok(count) = result.as_ref() {
            assert_eq!(*count, 31);
            assert!(stage.join("deep_sharp_stellar_AI4.pth").is_file());
            assert!(stage.join("deep_denoise_mono_AI4.onnx").is_file());
        }
        std::fs::remove_dir_all(&stage).expect("remove staged models");
        result.expect("verified AI4 ZIP must extract completely");
    }

    #[test]
    fn stored_and_deflated_entries_roundtrip() {
        let (zip, files) = tiny_zip();
        let entries = read_zip_entries(&zip).expect("read archive");
        assert_eq!(entries.len(), files.len());
        for (e, (n, d)) in entries.iter().zip(&files) {
            assert_eq!(&e.name, n);
            assert_eq!(&e.data, d);
        }
    }

    #[test]
    fn unsafe_paths_are_rejected() {
        let root = Path::new("/tmp/models");
        assert!(safe_entry_path(root, "a/b/c.onnx").is_ok());
        assert!(safe_entry_path(root, "../evil").is_err());
        assert!(safe_entry_path(root, "/abs/path").is_err());
        assert!(safe_entry_path(root, "C:/win").is_err());
        assert!(safe_entry_path(root, "ok/../..").is_err());
    }

    #[test]
    fn truncation_is_an_error_not_panic() {
        let (zip, _) = tiny_zip();
        assert!(read_zip_entries(&zip[..zip.len() - 30]).is_err());
        assert!(read_zip_entries(&[]).is_err());
    }
}
