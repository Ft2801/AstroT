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

//! The downloadable model bundles of the AI tools: the manifest, the store on disk, the
//! transport and the download itself.
//!
//! The suite never downloads behind the back of the user and never runs a model it cannot check.
//! Every bundle of the manifest names its files, their size, their SHA-256, the mirrors that
//! serve them and the license they are published under; a file is written to a `.part` beside its
//! destination, resumed from the bytes already on disk when the connection drops, moved into place
//! only after its checksum matches, and forgotten when it does not.
//!
//! The layout of a store is one directory per bundle:
//!
//! ```text
//! <root>/graxpert/denoise.gx   the files the provider publishes
//! <root>/graxpert/denoise.gx.part   the bytes of a download that is not finished
//! ```

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::hash::sha256_file;

/// Where a bundle comes from, so that the window can group them and the log can say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// The background, noise and deconvolution models of GraXpert.
    Graxpert,
    /// The star removal models (the RAR family and the networks of StarNet).
    StarRemoval,
    /// The packages of AstroT itself.
    AstroT,
}

impl Provider {
    /// The name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            Provider::Graxpert => "GraXpert",
            Provider::StarRemoval => "star removal",
            Provider::AstroT => "AstroT",
        }
    }
}

/// One file of a bundle: what to fetch, from where, how big it is and how it is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Download {
    /// The name of the file inside the directory of the bundle.
    pub file: &'static str,
    /// The primary URL.
    pub url: &'static str,
    /// A second URL that serves the same bytes, tried when the primary fails.
    pub mirror: Option<&'static str>,
    /// The size of the file, when it is pinned.
    pub bytes: Option<u64>,
    /// The SHA-256 of the file, when it is pinned. A file without a checksum is only sized.
    pub sha256: Option<&'static str>,
}

impl Download {
    /// Every URL this file can be fetched from, the primary first.
    pub fn urls(&self) -> Vec<&'static str> {
        let mut out = vec![self.url];
        if let Some(mirror) = self.mirror {
            out.push(mirror);
        }
        out
    }
}

/// One bundle of the manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bundle {
    /// The identifier the command and the store use (`graxpert`, `star-removal`, ...).
    pub id: &'static str,
    /// The name shown to the user.
    pub title: &'static str,
    /// Who publishes the files.
    pub provider: Provider,
    /// The license the files are published under.
    pub license: &'static str,
    /// The page a user reads before downloading.
    pub homepage: &'static str,
    /// The files of the bundle.
    pub downloads: &'static [Download],
}

impl Bundle {
    /// The total size of the bundle, when every file is sized.
    pub fn bytes(&self) -> Option<u64> {
        self.downloads.iter().try_fold(0u64, |total, d| Some(total + d.bytes?))
    }

    /// True when every file of the bundle is pinned with a checksum.
    pub fn is_pinned(&self) -> bool {
        self.downloads.iter().all(|d| d.sha256.is_some())
    }
}

/// The manifest of the bundles the AI tools can use.
///
/// Every entry names the project that publishes the files, so the attribution of the repository
/// covers them, and every file carries the size and the SHA-256 it was pinned at: the bytes are
/// checked before they are moved into the store, and a model that does not match its checksum is
/// never run.  The sizes and the checksums were measured on 2026-10-29 by downloading each asset
/// once; `docs/models.md` records how to measure them again when a provider publishes a release.
pub const BUNDLES: &[Bundle] = &[
    Bundle {
        id: "graxpert",
        title: "GraXpert background, denoise and object deconvolution",
        provider: Provider::Graxpert,
        license: "CC BY-NC-SA 4.0 (networks), GPL-3.0 (application)",
        homepage: "https://github.com/Steffenhir/GraXpert",
        downloads: &[
            Download {
                file: "graxpert-background-1.0.1.onnx",
                url: "https://huggingface.co/jromanghf/graxpert-models/resolve/main/graxpert-background-1.0.1.onnx",
                mirror: None,
                bytes: Some(217_663_463),
                sha256: Some("4ed3ef68c9f44e821ea4e47572770bb9d4d5df447feae3e758d4c0480fca1f03"),
            },
            Download {
                file: "graxpert-denoise-3.0.2.onnx",
                url: "https://huggingface.co/jromanghf/graxpert-models/resolve/main/graxpert-denoise-3.0.2.onnx",
                mirror: None,
                bytes: Some(477_703_971),
                sha256: Some("e61c880e7fb955917e91141660e66801c9de5c4f3d9946dc449e5a7dd7346563"),
            },
            Download {
                file: "graxpert-deconv-object-1.0.1.onnx",
                url: "https://huggingface.co/jromanghf/graxpert-models/resolve/main/graxpert-deconv-object-1.0.1.onnx",
                mirror: None,
                bytes: Some(279_252_211),
                sha256: Some("36b88b422cf98521a27187bc230a5b9bb3565100f66c967911f7f5602bbe7198"),
            },
            Download {
                file: "graxpert-deconv-stellar-1.0.0.onnx",
                url: "https://huggingface.co/jromanghf/graxpert-models/resolve/main/graxpert-deconv-stellar-1.0.0.onnx",
                mirror: None,
                bytes: Some(279_252_211),
                sha256: Some("c9a8a2a4fa40eaca6c3d62f68d060cbeed3f583ca8d6ec07d5f860957f356bba"),
            },
        ],
    },
    Bundle {
        id: "rar",
        title: "Aberration remover network",
        provider: Provider::StarRemoval,
        license: "CC BY-NC-SA 4.0",
        homepage: "https://github.com/riccardoalberghi/abberation_models",
        downloads: &[Download {
            file: "model_v2_5_0.onnx",
            url: "https://github.com/riccardoalberghi/abberation_models/releases/download/2.5.0/model_v2_5_0.onnx",
            mirror: None,
            bytes: Some(24_700_202),
            sha256: Some("6fd8f488b7522f6afdf75545632ef9b8b7df1765b8fa40bca13beae250ec2233"),
        }],
    },
];

/// The bundle with this identifier.
pub fn bundle(id: &str) -> Option<&'static Bundle> {
    let wanted = id.trim().to_ascii_lowercase();
    BUNDLES.iter().find(|b| b.id == wanted)
}

/// The identifiers of every bundle, in the order of the manifest.
pub fn ids() -> Vec<&'static str> {
    BUNDLES.iter().map(|b| b.id).collect()
}

/// The root of the store: `$ASTROT_MODELS_DIR`, else `<data>/AstroT/models` (`~/.local/share` or
/// `$XDG_DATA_HOME` on Unix, `%LOCALAPPDATA%` on Windows).
pub fn default_root() -> PathBuf {
    if let Ok(dir) = std::env::var("ASTROT_MODELS_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    astrot_core::dirs::data_home().unwrap_or_else(std::env::temp_dir).join("AstroT").join("models")
}

/// The directory a bundle lives in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// A store rooted at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Store {
        Store { root: root.into() }
    }

    /// A store at [`default_root`].
    pub fn at_default() -> Store {
        Store::new(default_root())
    }

    /// The root of the store.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The directory of one bundle.
    pub fn dir_of(&self, bundle: &Bundle) -> PathBuf {
        self.root.join(bundle.id)
    }

    /// Where one file of a bundle is stored.
    pub fn path_of(&self, bundle: &Bundle, download: &Download) -> PathBuf {
        self.dir_of(bundle).join(download.file)
    }

    /// Where the bytes of an unfinished download are kept.
    pub fn part_of(&self, bundle: &Bundle, download: &Download) -> PathBuf {
        self.dir_of(bundle).join(format!("{}.part", download.file))
    }

    /// True when every file of the bundle is on disk; it does not check the bytes.
    pub fn is_present(&self, bundle: &Bundle) -> bool {
        bundle.downloads.iter().all(|d| self.path_of(bundle, d).is_file())
    }

    /// Checks every file of the bundle against its manifest entry. A file that is not pinned is
    /// only checked for its size, and a file with neither is accepted as it is.
    pub fn verify(&self, bundle: &Bundle) -> Result<(), String> {
        for download in bundle.downloads {
            let path = self.path_of(bundle, download);
            if !path.is_file() {
                return Err(format!("{}: the file {} is not in the store", bundle.id, download.file));
            }
            verify_file(&path, download).map_err(|err| format!("{}: {err}", bundle.id))?;
        }
        Ok(())
    }

    /// True when the bundle is pinned, present and its bytes verify. An unpinned bundle is never
    /// reported as usable: the store must not be the reason to trust bytes no checksum covers.
    pub fn is_installed(&self, bundle: &Bundle) -> bool {
        bundle.is_pinned() && self.is_present(bundle) && self.verify(bundle).is_ok()
    }

    /// The bundles of the manifest that are installed, in manifest order.
    pub fn installed(&self) -> Vec<&'static Bundle> {
        BUNDLES.iter().filter(|b| self.is_installed(b)).collect()
    }

    /// Removes a bundle and the unfinished downloads it left behind.
    pub fn remove(&self, bundle: &Bundle) -> std::io::Result<()> {
        let dir = self.dir_of(bundle);
        if dir.is_dir() {
            std::fs::remove_dir_all(dir)?;
        }
        Ok(())
    }

    /// The bytes the store occupies.
    pub fn size(&self) -> u64 {
        let mut total = 0u64;
        if let Ok(entries) = std::fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                if let Ok(listing) = std::fs::read_dir(entry.path()) {
                    for file in listing.flatten() {
                        if let Ok(meta) = file.metadata() {
                            total += meta.len();
                        }
                    }
                }
            }
        }
        total
    }
}

/// One read of a URL: how many bytes arrived, whether the server started from the beginning (a
/// mirror that ignores `Range` restarts the file) and how big the file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fetched {
    pub bytes: u64,
    pub from_start: bool,
    pub total: Option<u64>,
}

/// The network the download talks to. The tests replace it with an in-memory server, so nothing
/// in the suite ever touches the network.
pub trait Transport {
    /// The size announced for a URL, when the server announces one (`HEAD`).
    fn size(&self, url: &str) -> Result<Option<u64>, String>;
    /// Streams `url` from byte `from` on, handing every block to `sink`.
    fn fetch(&self, url: &str, from: u64, sink: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<Fetched, String>;
}

/// How long the connection to a server may take, whatever the limit of the whole transfer.
const CONNECT_LIMIT: Duration = Duration::from_secs(30);

/// The HTTP transport: `ureq` with a timeout per request, no redirect downgrades and the version
/// of the suite in the user agent, so a server operator can see who is asking.
#[derive(Debug, Clone)]
pub struct Http {
    timeout: Duration,
    agent: String,
}

impl Http {
    /// A transport that gives up on a request after `timeout`.
    pub fn new(timeout: Duration) -> Http {
        Http { timeout, agent: format!("AstroT/{}", env!("CARGO_PKG_VERSION")) }
    }
}

impl Default for Http {
    fn default() -> Self {
        Http::new(Duration::from_secs(30))
    }
}

impl Transport for Http {
    fn size(&self, url: &str) -> Result<Option<u64>, String> {
        let response = ureq::builder()
            .timeout_connect(self.timeout.min(CONNECT_LIMIT))
            .timeout(self.timeout)
            .user_agent(&self.agent)
            .build()
            .head(url)
            .call()
            .map_err(|err| format!("{url}: {err}"))?;
        Ok(response.header("Content-Length").and_then(|v| v.trim().parse::<u64>().ok()))
    }

    fn fetch(&self, url: &str, from: u64, sink: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<Fetched, String> {
        use std::io::Read;
        let mut request =
            // the limit is on the silence of the server, not on the whole file, which may take hours
            ureq::builder().timeout_connect(self.timeout.min(CONNECT_LIMIT)).timeout_read(self.timeout).user_agent(&self.agent).build().get(url);
        if from > 0 {
            request = request.set("Range", &format!("bytes={from}-"));
        }
        let response = request.call().map_err(|err| format!("{url}: {err}"))?;
        let status = response.status();
        let from_start = status == 200;
        let total = response
            .header("Content-Range")
            .and_then(|v| v.rsplit('/').next().map(str::trim).and_then(|t| t.parse::<u64>().ok()))
            .or_else(|| response.header("Content-Length").and_then(|v| v.trim().parse::<u64>().ok()).map(|len| len + from));
        let mut reader = response.into_reader();
        let mut buffer = vec![0u8; 1 << 16];
        let mut bytes = 0u64;
        loop {
            let read = reader.read(&mut buffer).map_err(|err| format!("{url}: {err}"))?;
            if read == 0 {
                break;
            }
            sink(&buffer[..read])?;
            bytes += read as u64;
        }
        Ok(Fetched { bytes, from_start, total })
    }
}

/// How a download retries: how many attempts per URL, how long to wait between them and how long
/// a single request may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub attempts: u32,
    pub backoff: Duration,
    pub timeout: Duration,
}

impl Default for Policy {
    fn default() -> Self {
        Policy { attempts: 3, backoff: Duration::from_millis(750), timeout: Duration::from_secs(30) }
    }
}

/// The state of one download, handed to the progress callback after every block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// How many bytes of the file are on disk.
    pub done: u64,
    /// How many the file is expected to be, when the manifest or the server says so.
    pub total: Option<u64>,
}

/// What a finished download did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub path: PathBuf,
    pub bytes: u64,
    pub resumed_from: u64,
    pub url: &'static str,
    pub attempts: u32,
}

/// Checks one file against its manifest entry.
pub fn verify_file(path: &Path, download: &Download) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|err| format!("{}: {err}", path.display()))?;
    if let Some(expected) = download.bytes
        && meta.len() != expected
    {
        return Err(format!("{}: {} bytes, expected {expected}", download.file, meta.len()));
    }
    if let Some(expected) = download.sha256 {
        let got = sha256_file(path).map_err(|err| format!("{}: {err}", path.display()))?;
        if !got.eq_ignore_ascii_case(expected) {
            return Err(format!("{}: checksum {got}, expected {expected}", download.file));
        }
    }
    Ok(())
}

/// Downloads one file of a bundle into the store, resuming what is already there.
///
/// The bytes of an unfinished download live in a `.part` file beside the destination, so a
/// connection that drops mid-file is resumed from where it stopped and a server that ignores the
/// range request simply restarts the file. The destination appears only after the checksum of the
/// manifest matches; a file that does not match is removed, never left to be run.
pub fn download_file(
    store: &Store,
    bundle: &Bundle,
    download: &Download,
    transport: &dyn Transport,
    policy: &Policy,
    progress: &mut dyn FnMut(Progress),
) -> Result<Outcome, String> {
    let dir = store.dir_of(bundle);
    std::fs::create_dir_all(&dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let final_path = store.path_of(bundle, download);
    let part = store.part_of(bundle, download);
    if final_path.is_file() && verify_file(&final_path, download).is_ok() {
        let bytes = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
        return Ok(Outcome { path: final_path, bytes, resumed_from: bytes, url: download.url, attempts: 0 });
    }
    // Every byte had arrived when the program was closed: the server has nothing more to send.
    if download.bytes.is_some() && std::fs::metadata(&part).map(|m| m.len()).ok() == download.bytes {
        match verify_file(&part, download) {
            Ok(()) => {
                astrot_core::atomic::replace(&part, &final_path).map_err(|err| format!("{}: {err}", final_path.display()))?;
                let bytes = download.bytes.unwrap_or(0);
                return Ok(Outcome { path: final_path, bytes, resumed_from: bytes, url: download.url, attempts: 0 });
            }
            Err(_) => {
                let _ = std::fs::remove_file(&part);
            }
        }
    }
    let mut attempts = 0u32;
    let mut resumed_from = 0u64;
    let mut last_error = String::from("no URL was tried");
    // A payload whose checksum does not match is the one cause worth reporting: a later mirror
    // that answers "not found" would hide the fact that the bytes were refused.
    let mut digest_error = None;
    for url in download.urls() {
        for _ in 0..policy.attempts.max(1) {
            // what has arrived stays in the `.part`, for the next time
            astrot_core::stop::point();
            attempts += 1;
            let already = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            let expected = download.bytes;
            if let Some(expected) = expected
                && already > expected
            {
                // A part longer than the file it promises is not a part of it.
                let _ = std::fs::remove_file(&part);
            }
            let already = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            let mut file = match std::fs::OpenOptions::new().create(true).append(true).open(&part) {
                Ok(file) => file,
                Err(err) => return Err(format!("{}: {err}", part.display())),
            };
            let start = already;
            resumed_from = resumed_from.max(start);
            let written = std::cell::Cell::new(0u64);
            let stop = astrot_core::stop::token();
            let mut sink = |block: &[u8]| -> Result<(), String> {
                if stop.requested() {
                    return Err("stopped".to_string());
                }
                file.write_all(block).map_err(|err| format!("{}: {err}", part.display()))?;
                written.set(written.get() + block.len() as u64);
                progress(Progress { done: start + written.get(), total: expected });
                Ok(())
            };
            match transport.fetch(url, start, &mut sink) {
                Ok(fetched) => {
                    if fetched.from_start && start > 0 {
                        // The server sent the whole file: the bytes that were already there are
                        // now doubled, so the file is taken again from zero.
                        let _ = std::fs::remove_file(&part);
                        last_error = format!("{url}: the mirror ignored the range request, restarting");
                        continue;
                    }
                    drop(file);
                    if let Some(expected) = expected
                        && fetched.bytes + start != expected
                    {
                        last_error = format!("{url}: {} bytes, expected {expected}", fetched.bytes + start);
                        continue;
                    }
                    match verify_file(&part, download) {
                        Ok(()) => {
                            astrot_core::atomic::replace(&part, &final_path).map_err(|err| format!("{}: {err}", final_path.display()))?;
                            let bytes = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
                            return Ok(Outcome { path: final_path, bytes, resumed_from: resumed_from.min(start), url, attempts });
                        }
                        Err(err) => {
                            let _ = std::fs::remove_file(&part);
                            last_error = format!("{url}: {err}");
                            digest_error = Some(last_error.clone());
                        }
                    }
                }
                Err(err) => {
                    drop(file);
                    // A `.part` that holds nothing is not worth resuming: it is the trace of a
                    // request that never answered.
                    if std::fs::metadata(&part).is_ok_and(|m| m.len() == 0) {
                        let _ = std::fs::remove_file(&part);
                    }
                    last_error = format!("{url}: {err}");
                }
            }
            if !policy.backoff.is_zero() {
                std::thread::sleep(policy.backoff);
            }
        }
    }
    Err(format!("{}: {}", bundle.id, digest_error.unwrap_or(last_error)))
}

/// Downloads every file of a bundle, in manifest order.
///
/// A bundle without a checksum is refused before any URL is tried: the store never installs
/// bytes it cannot verify.
pub fn download(
    store: &Store,
    bundle: &Bundle,
    transport: &dyn Transport,
    policy: &Policy,
    progress: &mut dyn FnMut(Progress),
) -> Result<Vec<Outcome>, String> {
    if !bundle.is_pinned() {
        return Err(format!("{}: the manifest entry has no SHA-256, refusing to download it", bundle.id));
    }
    let mut out = Vec::with_capacity(bundle.downloads.len());
    for download in bundle.downloads {
        out.push(download_file(store, bundle, download, transport, policy, progress)?);
    }
    Ok(out)
}

/// How far a bundle is from being usable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Every file is on disk and verifies.
    Installed(u64),
    /// Nothing is on disk.
    Missing,
    /// Some bytes of a download are on disk, ready to be resumed.
    Partial(u64),
    /// The files are on disk and one of them does not verify.
    Damaged(String),
    /// The manifest of the bundle is not pinned, so the store cannot fetch it.
    Unpinned,
}

/// The status of a bundle in a store.
pub fn status(store: &Store, bundle: &Bundle) -> Status {
    if !bundle.is_pinned() {
        return Status::Unpinned;
    }
    if store.is_present(bundle) {
        return match store.verify(bundle) {
            Ok(()) => Status::Installed(bundle.bytes().unwrap_or(0)),
            Err(err) => Status::Damaged(err),
        };
    }
    let partial: u64 = bundle.downloads.iter().map(|d| std::fs::metadata(store.part_of(bundle, d)).map(|m| m.len()).unwrap_or(0)).sum();
    if partial > 0 { Status::Partial(partial) } else { Status::Missing }
}

/// The latency of the first reachable URL of a bundle, in milliseconds: the window asks before it
/// offers a download, so that a user without a connection is told so at once.
pub fn probe(transport: &dyn Transport, bundle: &Bundle) -> Result<(String, u128), String> {
    let mut last = String::from("no URL was tried");
    for url in bundle.downloads.iter().flat_map(|d| d.urls()) {
        let started = Instant::now();
        match transport.size(url) {
            Ok(_) => return Ok((url.to_string(), started.elapsed().as_millis())),
            Err(err) => last = err,
        }
    }
    Err(last)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// An in-memory server: the bytes of every URL, how many times each was asked, and whether it
    /// honours a range request or sends the whole file regardless (a mirror that does not).
    struct Fake {
        files: HashMap<&'static str, Vec<u8>>,
        honour_range: bool,
        fail_times: Mutex<HashMap<&'static str, u32>>,
        asked: Mutex<Vec<String>>,
    }

    impl Fake {
        fn new(files: &[(&'static str, Vec<u8>)]) -> Fake {
            Fake {
                files: files.iter().cloned().collect(),
                honour_range: true,
                fail_times: Mutex::new(HashMap::new()),
                asked: Mutex::new(Vec::new()),
            }
        }

        fn failing(mut self, url: &'static str, times: u32) -> Fake {
            self.fail_times.get_mut().unwrap().insert(url, times);
            self
        }
    }

    impl Transport for Fake {
        fn size(&self, url: &str) -> Result<Option<u64>, String> {
            self.files.get(url).map(|f| Some(f.len() as u64)).ok_or_else(|| format!("{url}: not found"))
        }

        fn fetch(&self, url: &str, from: u64, sink: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<Fetched, String> {
            self.asked.lock().unwrap().push(url.to_string());
            {
                let mut failures = self.fail_times.lock().unwrap();
                if let Some(left) = failures.get_mut(url)
                    && *left > 0
                {
                    *left -= 1;
                    return Err(format!("{url}: connection reset"));
                }
            }
            let data = self.files.get(url).ok_or_else(|| format!("{url}: not found"))?.clone();
            let start = if self.honour_range { (from as usize).min(data.len()) } else { 0 };
            sink(&data[start..])?;
            Ok(Fetched { bytes: (data.len() - start) as u64, from_start: !self.honour_range || from == 0, total: Some(data.len() as u64) })
        }
    }

    fn fixture(payload: &[u8]) -> (&'static Bundle, Download) {
        let download = Download {
            file: "model.bin",
            url: "https://example.invalid/model.bin",
            mirror: Some("https://mirror.invalid/model.bin"),
            bytes: Some(payload.len() as u64),
            sha256: Some(Box::leak(crate::hash::sha256_hex(payload).into_boxed_str())),
        };
        let bundle: &'static Bundle = Box::leak(Box::new(Bundle {
            id: "test-bundle",
            title: "test",
            provider: Provider::Graxpert,
            license: "test",
            homepage: "https://example.invalid",
            downloads: Box::leak(vec![download].into_boxed_slice()),
        }));
        (bundle, download)
    }

    fn temp_store(name: &str) -> Store {
        let root = std::env::temp_dir().join(format!("astrot-models-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Store::new(root)
    }

    /// A whole file arrives, the checksum matches, the destination appears and no `.part` is left.
    #[test]
    fn a_clean_download_lands_and_verifies() {
        let payload: Vec<u8> = (0..4096u32).map(|i| (i % 200) as u8).collect();
        let (bundle, download) = fixture(&payload);
        let store = temp_store("clean");
        let fake = Fake::new(&[("https://example.invalid/model.bin", payload.clone())]);
        let outcome = download_file(
            &store,
            bundle,
            &download,
            &fake,
            &Policy { attempts: 1, backoff: Duration::ZERO, timeout: Duration::from_secs(1) },
            &mut |_| {},
        )
        .expect("the download");
        assert_eq!(outcome.bytes, payload.len() as u64);
        assert_eq!(std::fs::read(&outcome.path).unwrap(), payload);
        assert!(!store.part_of(bundle, &download).exists());
        assert!(store.is_installed(bundle));
        let _ = store.remove(bundle);
        let _ = std::fs::remove_dir_all(store.root());
    }

    /// A `.part` on disk is resumed, not restarted: the server is asked for the tail only.
    #[test]
    fn a_partial_file_is_resumed_from_its_last_byte() {
        let payload: Vec<u8> = (0..9000u32).map(|i| (i % 253) as u8).collect();
        let (bundle, download) = fixture(&payload);
        let store = temp_store("resume");
        std::fs::create_dir_all(store.dir_of(bundle)).unwrap();
        std::fs::write(store.part_of(bundle, &download), &payload[..5000]).unwrap();
        let fake = Fake::new(&[("https://example.invalid/model.bin", payload.clone())]);
        let outcome = download_file(
            &store,
            bundle,
            &download,
            &fake,
            &Policy { attempts: 1, backoff: Duration::ZERO, timeout: Duration::from_secs(1) },
            &mut |_| {},
        )
        .expect("the resumed download");
        assert_eq!(outcome.resumed_from, 5000);
        assert_eq!(std::fs::read(&outcome.path).unwrap(), payload);
        let _ = std::fs::remove_dir_all(store.root());
    }

    /// The program was closed when every byte had arrived: no server is asked again. Bytes that do
    /// not match are thrown away and taken from the start.
    #[test]
    fn a_complete_part_is_checked_and_not_asked_again() {
        let payload: Vec<u8> = (0..4000u32).map(|i| (i % 241) as u8).collect();
        let (bundle, download) = fixture(&payload);
        let store = temp_store("complete");
        let policy = Policy { attempts: 1, backoff: Duration::ZERO, timeout: Duration::from_secs(1) };
        for (part, asked) in [(payload.clone(), 0), (vec![1; payload.len()], 1)] {
            let _ = std::fs::remove_dir_all(store.root());
            std::fs::create_dir_all(store.dir_of(bundle)).unwrap();
            std::fs::write(store.part_of(bundle, &download), &part).unwrap();
            let fake = Fake::new(&[("https://example.invalid/model.bin", payload.clone())]);
            let outcome = download_file(&store, bundle, &download, &fake, &policy, &mut |_| {}).expect("the download");
            assert_eq!(outcome.attempts, asked);
            assert_eq!(std::fs::read(&outcome.path).unwrap(), payload);
        }
        let _ = std::fs::remove_dir_all(store.root());
    }

    /// A server that ignores the range request sends the whole file, and the bytes already on
    /// disk are thrown away instead of being doubled into a corrupt model.
    #[test]
    fn a_mirror_that_ignores_the_range_restarts_the_file() {
        let payload: Vec<u8> = (0..3000u32).map(|i| (i % 97) as u8).collect();
        let (bundle, download) = fixture(&payload);
        let store = temp_store("range");
        std::fs::create_dir_all(store.dir_of(bundle)).unwrap();
        std::fs::write(store.part_of(bundle, &download), &payload[..1000]).unwrap();
        let mut fake = Fake::new(&[("https://example.invalid/model.bin", payload.clone())]);
        fake.honour_range = false;
        let policy = Policy { attempts: 2, backoff: Duration::ZERO, timeout: Duration::from_secs(1) };
        let outcome = download_file(&store, bundle, &download, &fake, &policy, &mut |_| {}).expect("the download");
        assert_eq!(std::fs::read(&outcome.path).unwrap(), payload);
        let _ = std::fs::remove_dir_all(store.root());
    }

    /// A payload that does not match the checksum of the manifest is discarded, and the file
    /// never reaches the destination where a tool would run it.
    #[test]
    fn a_corrupt_payload_is_rejected() {
        let payload: Vec<u8> = vec![7u8; 2048];
        let (bundle, download) = fixture(&payload);
        let store = temp_store("corrupt");
        let wrong = vec![9u8; 2048];
        let fake = Fake::new(&[("https://example.invalid/model.bin", wrong.clone())]);
        let policy = Policy { attempts: 1, backoff: Duration::ZERO, timeout: Duration::from_secs(1) };
        let err = download_file(&store, bundle, &download, &fake, &policy, &mut |_| {}).expect_err("the checksum must fail");
        assert!(err.contains("checksum"), "{err}");
        assert!(!store.path_of(bundle, &download).exists());
        assert!(!store.part_of(bundle, &download).exists());
        assert!(!store.is_installed(bundle));
        let _ = std::fs::remove_dir_all(store.root());
    }

    /// A dead primary URL falls through to the mirror of the manifest.
    #[test]
    fn a_dead_primary_falls_through_to_the_mirror() {
        let payload: Vec<u8> = (0..1500u32).map(|i| (i % 251) as u8).collect();
        let (bundle, download) = fixture(&payload);
        let store = temp_store("mirror");
        let fake = Fake::new(&[("https://mirror.invalid/model.bin", payload.clone())]);
        let policy = Policy { attempts: 1, backoff: Duration::ZERO, timeout: Duration::from_secs(1) };
        let outcome = download_file(&store, bundle, &download, &fake, &policy, &mut |_| {}).expect("the mirror must answer");
        assert_eq!(outcome.url, "https://mirror.invalid/model.bin");
        assert_eq!(std::fs::read(&outcome.path).unwrap(), payload);
        let _ = std::fs::remove_dir_all(store.root());
    }

    /// A connection that drops is retried, and the retry continues the file instead of starting
    /// it again: the finished bytes are the whole payload.
    #[test]
    fn a_dropped_connection_is_retried_and_resumed() {
        let payload: Vec<u8> = (0..6000u32).map(|i| (i % 199) as u8).collect();
        let (bundle, download) = fixture(&payload);
        let store = temp_store("retry");
        let fake = Fake::new(&[("https://example.invalid/model.bin", payload.clone())]).failing("https://example.invalid/model.bin", 1);
        let policy = Policy { attempts: 3, backoff: Duration::ZERO, timeout: Duration::from_secs(1) };
        let outcome = download_file(&store, bundle, &download, &fake, &policy, &mut |_| {}).expect("the retry must land");
        assert!(outcome.attempts >= 2);
        assert_eq!(std::fs::read(&outcome.path).unwrap(), payload);
        let _ = std::fs::remove_dir_all(store.root());
    }

    /// A bundle whose asset is not pinned reports itself as such instead of fetching a web page
    /// and calling it a model.
    #[test]
    fn an_unpinned_bundle_says_so() {
        let store = temp_store("unpinned");
        let unpinned: &'static Bundle = Box::leak(Box::new(Bundle {
            id: "unpinned",
            title: "unpinned",
            provider: Provider::Graxpert,
            license: "n/a",
            homepage: "https://example.invalid",
            downloads: &[Download { file: "x", url: "https://example.invalid/x", mirror: None, bytes: None, sha256: None }],
        }));
        assert_eq!(status(&store, unpinned), Status::Unpinned);
        assert!(!store.is_installed(unpinned));
        let fake = Fake::new(&[("https://example.invalid/x", b"unverified".to_vec())]);
        let policy = Policy { attempts: 1, backoff: Duration::ZERO, timeout: Duration::from_secs(1) };
        let err = download(&store, unpinned, &fake, &policy, &mut |_| {}).expect_err("an unpinned bundle must not be downloaded");
        assert!(err.contains("no SHA-256"), "{err}");
        assert!(!store.dir_of(unpinned).exists(), "the store must not be created for an unpinned bundle");
        let _ = std::fs::remove_dir_all(store.root());
    }

    /// Every bundle the suite ships is pinned: a size and a checksum for every file, so a
    /// download can never be installed unverified.
    #[test]
    fn every_shipped_bundle_is_pinned() {
        for bundle in BUNDLES {
            assert!(bundle.is_pinned(), "{} is not pinned", bundle.id);
            assert!(bundle.bytes().is_some_and(|b| b > 0), "{} has no size", bundle.id);
        }
    }

    /// The identifiers of the manifest are unique and lower case: the command matches them as
    /// they are typed.
    #[test]
    fn the_manifest_is_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for bundle in BUNDLES {
            assert!(seen.insert(bundle.id), "{} appears twice", bundle.id);
            assert_eq!(bundle.id, bundle.id.to_ascii_lowercase());
            assert!(bundle.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
            assert!(!bundle.downloads.is_empty(), "{} has no file", bundle.id);
            for download in bundle.downloads {
                assert!(download.sha256.is_none_or(|h| h.len() == 64), "{}: the checksum is not a sha256", bundle.id);
                assert!(download.url.starts_with("https://"), "{}: the primary is not https", bundle.id);
                assert!(download.mirror.is_none_or(|m| m.starts_with("https://")), "{}: the mirror is not https", bundle.id);
            }
        }
    }
}
