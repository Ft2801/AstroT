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

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The surveys of the combo of the CBE dialog (`HiPSClient::SUR_*`).
pub mod survey {
    /// `HiPSClient::SUR_PANSTARRS_DR1_COLOR`.
    pub const PANSTARRS_DR1_COLOR: &str = "CDS/P/PanSTARRS/DR1/color-z-zg-g";
    /// `HiPSClient::SUR_DSS2_RED`.
    pub const DSS2_RED: &str = "CDS/P/DSS2/red";
    /// The three DSS2 plates in colour.
    pub const DSS2_COLOR: &str = "CDS/P/DSS2/color";
    /// Northern Sky Narrowband Survey DR0.2, visual continuum: linear, wide-field, its background
    /// kept, north of about -17 degrees. By Stefan Ziegenbalg, CC BY-NC-SA 4.0.
    pub const NSNS_CONTINUUM: &str = "simg.de/P/NSNS/DR0_2/vc";
    /// `HiPSClient::SUR_UNWISE_COLOR`.
    pub const UNWISE_COLOR: &str = "CDS/P/unWISE/color-W2-W1W2-W1";

    /// The entries of the combo, in its order: the label and the identifier sent to the service.
    pub const ALL: [(&str, &str); 5] = [
        ("Pan-STARRS DR1 color", PANSTARRS_DR1_COLOR),
        ("DSS2 red", DSS2_RED),
        ("DSS2 color", DSS2_COLOR),
        ("NSNS continuum", NSNS_CONTINUUM),
        ("unWISE color", UNWISE_COLOR),
    ];

    /// The identifier of a label, for a dialog that stores the label instead of the identifier.
    pub fn id_of(label: &str) -> Option<&'static str> {
        ALL.iter().find(|(l, _)| *l == label).map(|(_, id)| *id)
    }
}

/// `HiPSClient::fetchFITS` posts to this endpoint.
pub const ENDPOINT: &str = "https://alasky.cds.unistra.fr/hips-image-services/hips2fits";
/// Its second server, asked when the first one fails or is silent for [`HEAD_START`].
pub const MIRROR: &str = "https://alaskybis.cds.unistra.fr/hips-image-services/hips2fits";
const HEAD_START: Duration = Duration::from_secs(45);
/// `CBEDialog::onApply`: `MAX_HIPS_DIM`, the cap on the requested size.
pub const MAX_DIM: usize = 2048;
/// `CBEDialog::m_paddingFactor`: the margin the field of view and the size are grown by.
pub const PADDING: f64 = 2.0;
/// `HiPSClient::s_maxCacheSize`: the cache budget, two gibibytes.
pub const MAX_CACHE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// The reference sends an agent of its own; AstroT names itself.
pub const USER_AGENT: &str = concat!("AstroT/", env!("CARGO_PKG_VERSION"), " (HiPS cutout client)");
/// The range `CBEDialog::onApply` accepts for the field of view, in degrees.
pub const FOV_RANGE: (f64, f64) = (0.001, 60.0);

/// One `hips2fits` request: the survey, the centre, the field of view of the larger axis in
/// degrees, the size in pixels and the position angle of the image, in degrees east of north.
#[derive(Debug, Clone, PartialEq)]
pub struct Cutout {
    /// The HiPS identifier, e.g. `CDS/P/DSS2/red`.
    pub hips: String,
    /// Right ascension of the centre, in degrees.
    pub ra: f64,
    /// Declination of the centre, in degrees.
    pub dec: f64,
    /// The field of view of the larger axis, in degrees.
    pub fov: f64,
    /// The width asked of the service, in pixels.
    pub width: usize,
    /// The height asked of the service, in pixels.
    pub height: usize,
    /// `rotation_angle`: the position angle of the image Y axis from north, east of north.
    pub rotation_angle: f64,
}

impl Cutout {
    /// The request `CBEDialog::onApply` builds for a frame: the field of view of the larger WCS
    /// axis, the frame size, both grown by [`PADDING`] and the size capped at [`MAX_DIM`] with the
    /// aspect ratio kept, and the position angle of the solution.
    ///
    /// A field of view outside [`FOV_RANGE`] falls back to one degree, as the dialog does, and the
    /// warning it logs comes back with the request so the command can report it.
    #[allow(clippy::too_many_arguments)] // the field of view and the raster it is drawn on
    pub fn for_field(
        hips: &str,
        ra: f64,
        dec: f64,
        fov_x: f64,
        fov_y: f64,
        width: usize,
        height: usize,
        rotation_angle: f64,
    ) -> (Cutout, Option<String>) {
        let mut fov = fov_x.max(fov_y);
        let mut warning = None;
        if !fov.is_finite() || fov < FOV_RANGE.0 || fov > FOV_RANGE.1 {
            warning = Some(format!(
                "WARNING: computed FoV ({fov:.4} deg) is out of range. WCS may be stale. Re-plate-solving is recommended. Falling back to 1.0 deg."
            ));
            fov = 1.0;
        }
        let (mut req_w, mut req_h) =
            ((width as f64 * PADDING).round().max(1.0) as usize, (height as f64 * PADDING).round().max(1.0) as usize);
        if req_w > MAX_DIM || req_h > MAX_DIM {
            let scale = (MAX_DIM as f64 / req_w as f64).min(MAX_DIM as f64 / req_h as f64);
            req_w = ((req_w as f64 * scale).round() as usize).max(1);
            req_h = ((req_h as f64 * scale).round() as usize).max(1);
        }
        let cutout = Cutout { hips: hips.to_string(), ra, dec, fov: fov * PADDING, width: req_w, height: req_h, rotation_angle };
        (cutout, warning)
    }

    /// The URL of the request against a given endpoint, with the parameters of the reference in
    /// its order: `hips`, `width`, `height`, `fov`, `projection`, `coordsys`, `ra`, `dec`,
    /// `rotation_angle`, `format`.
    pub fn url_with(&self, endpoint: &str) -> String {
        format!(
            "{endpoint}?hips={hips}&width={w}&height={h}&fov={fov:.6}&projection=TAN&coordsys=icrs&ra={ra:.6}&dec={dec:.6}&rotation_angle={rot:.3}&format=fits",
            hips = self.hips,
            w = self.width,
            h = self.height,
            fov = self.fov,
            ra = self.ra,
            dec = self.dec,
            rot = self.rotation_angle
        )
    }

    /// The URL of the request against [`ENDPOINT`].
    pub fn url(&self) -> String {
        self.url_with(ENDPOINT)
    }

    /// The key the cache names the answer after (`HiPSClient::getCacheFilePath`): the survey and
    /// the request rounded the way the reference rounds it, the coordinates by a tenth of the
    /// field of view (at least a thousandth of a degree) so nearby fields share an answer, the
    /// field of view by a hundredth of a degree and the angle by a tenth of a degree.
    pub fn cache_key(&self) -> String {
        let step = (self.fov * 0.1).max(0.001);
        let ra = (self.ra / step).round() * step;
        let dec = (self.dec / step).round() * step;
        let fov = (self.fov * 100.0).round() / 100.0;
        let rot = (self.rotation_angle * 10.0).round() / 10.0;
        format!("{}_{ra:.6}_{dec:.6}_{fov:.6}_{}_{}_{rot:.1}", self.hips, self.width, self.height)
    }
}

/// The answer of the service, refused when it is empty or when it is the error page the service
/// sends instead of a FITS (`HiPSClient::onReplyFinished`).
pub fn accept_body(body: &[u8]) -> Result<(), String> {
    if body.is_empty() {
        return Err("Received empty response from HiPS server.".to_string());
    }
    let head = &body[..body.len().min(300)];
    let text = String::from_utf8_lossy(head);
    let refused = text.starts_with("Error") || text.starts_with("<!DOCTYPE") || text.starts_with("<html");
    if refused {
        return Err(format!("HiPS service error: {text}"));
    }
    Ok(())
}

/// Download one cutout. `ASTROT_NO_NETWORK` disables the transfer, as it does for the downloads
/// of `astrot-net`.
pub fn fetch(cutout: &Cutout, timeout: Duration) -> Result<Vec<u8>, String> {
    fetch_url(&cutout.url(), timeout)
}

/// Download a URL as bytes, refusing what [`accept_body`] refuses.
pub fn fetch_url(url: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    if std::env::var_os("ASTROT_NO_NETWORK").is_some() {
        return Err("network disabled (ASTROT_NO_NETWORK is set)".to_string());
    }
    let agent =
        ureq::AgentBuilder::new().timeout(timeout).timeout_connect(timeout.min(Duration::from_secs(8))).user_agent(USER_AGENT).build();
    let response = agent.get(url).call().map_err(|err| match err {
        ureq::Error::Status(..) | ureq::Error::Transport(_) => "the sky survey server cannot be reached at the moment".to_string(),
    })?;
    let mut body = Vec::new();
    response.into_reader().take(512 * 1024 * 1024).read_to_end(&mut body).map_err(|err| format!("the answer could not be read: {err}"))?;
    accept_body(&body)?;
    Ok(body)
}

/// The disk cache of the answered cutouts (`HiPSClient`'s `m_cacheDir`): one FITS per request key,
/// evicted oldest first when the folder grows past its budget.
#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
    max_bytes: u64,
}

impl Cache {
    /// A cache in `dir` with the two gibibyte budget of the reference.
    pub fn new(dir: impl Into<PathBuf>) -> Cache {
        Cache { dir: dir.into(), max_bytes: MAX_CACHE_BYTES }
    }

    /// A cache in `dir` with an explicit budget, for tests and for a caller that knows better.
    pub fn with_limit(dir: impl Into<PathBuf>, max_bytes: u64) -> Cache {
        Cache { dir: dir.into(), max_bytes }
    }

    /// The folder of the reference, `hips_cache` under the cache location of the reference;
    /// `ASTROT_HIPS_CACHE` overrides it, as the data folder does for the catalogues.
    pub fn default_dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("ASTROT_HIPS_CACHE") {
            return PathBuf::from(dir);
        }
        match astrot_core::dirs::cache_home() {
            Some(cache) => cache.join("astrot").join("hips_cache"),
            None => std::env::temp_dir().join("astrot-hips-cache"),
        }
    }

    /// The folder the answers are written to.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The budget of the folder, in bytes.
    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// The file of one request: the hexadecimal MD5 of the key, as `getCacheFilePath` names it.
    pub fn path(&self, cutout: &Cutout) -> PathBuf {
        self.dir.join(format!("{}.fits", md5_hex(cutout.cache_key().as_bytes())))
    }

    /// The answer of a request when it is already on disk. Reading it stamps it as the most recent
    /// one, which is the LRU order of the reference.
    pub fn get(&self, cutout: &Cutout) -> Option<Vec<u8>> {
        let path = self.path(cutout);
        let bytes = std::fs::read(&path).ok()?;
        if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&path) {
            let _ = file.set_modified(std::time::SystemTime::now());
        }
        if bytes.is_empty() { None } else { Some(bytes) }
    }

    /// Store the answer of a request and return the file it went to.
    pub fn put(&self, cutout: &Cutout, bytes: &[u8]) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("cannot create {}: {e}", self.dir.display()))?;
        let path = self.path(cutout);
        astrot_core::atomic::save_quick(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        Ok(path)
    }

    /// Forget one answer, used when the file on disk turns out not to be a FITS.
    pub fn forget(&self, cutout: &Cutout) {
        let _ = std::fs::remove_file(self.path(cutout));
    }

    /// The answers in the folder and their total size, in bytes.
    pub fn entries(&self) -> Vec<(PathBuf, u64)> {
        let Ok(read) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        read.filter_map(|e| e.ok())
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                meta.is_file().then(|| (e.path(), meta.len()))
            })
            .collect()
    }

    /// The total size of the folder, in bytes (`HiPSClient::getCacheSize`).
    pub fn size(&self) -> u64 {
        self.entries().iter().map(|(_, len)| *len).sum()
    }

    /// Delete the oldest answers until the folder fits in its budget, and return how many files
    /// went (`HiPSClient::cleanupCache`).
    pub fn cleanup(&self) -> usize {
        let mut files = self.entries();
        let mut total: u64 = files.iter().map(|(_, len)| *len).sum();
        if total <= self.max_bytes {
            return 0;
        }
        files.sort_by_key(|(path, _)| std::fs::metadata(path).and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH));
        let mut removed = 0;
        for (path, len) in files {
            if total <= self.max_bytes {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
                removed += 1;
            }
        }
        removed
    }

    /// Delete every answer (`HiPSClient::clearCache`).
    pub fn clear(&self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }

    /// The FITS of a request: from the folder when it is already there, otherwise downloaded,
    /// checked and stored. The path is returned so the caller can hand it to the FITS reader.
    pub fn file(&self, cutout: &Cutout, timeout: Duration) -> Result<PathBuf, String> {
        self.file_from(ENDPOINT, cutout, timeout)
    }

    /// The same, against another endpoint: a mirror of the service, or the loopback server of the
    /// tests. The cache key does not change, because the answer of a survey does not depend on the
    /// server that serves it.
    pub fn file_from(&self, endpoint: &str, cutout: &Cutout, timeout: Duration) -> Result<PathBuf, String> {
        if let Some(bytes) = self.get(cutout) {
            let path = self.put(cutout, &bytes)?;
            return Ok(path);
        }
        let servers: &[&str] = if endpoint == ENDPOINT { &[ENDPOINT, MIRROR] } else { &[endpoint] };
        let ask = |server: &&str| {
            let url = cutout.url_with(server);
            crate::Source::new(server, move || fetch_url(&url, timeout))
        };
        let body = crate::patiently(|| crate::first_answer(servers.iter().map(ask).collect(), HEAD_START))?;
        let path = self.put(cutout, &body)?;
        self.cleanup();
        Ok(path)
    }
}

/// MD5 of `bytes` as lower case hexadecimal (`QCryptographicHash::Md5` in the reference, which
/// only names the cache files; RFC 1321).
pub fn md5_hex(bytes: &[u8]) -> String {
    let digest = md5(bytes);
    let mut out = String::with_capacity(32);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The sixteen byte MD5 digest of `bytes`.
fn md5(bytes: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: [u32; 64] = std::array::from_fn(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32);
    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let mut message = bytes.to_vec();
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_le_bytes());
    for chunk in message.as_chunks::<64>().0 {
        let mut words = [0u32; 16];
        for (i, word) in words.iter_mut().enumerate() {
            *word = u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (state[0], state[1], state[2], state[3]);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(words[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn the_request_is_the_one_of_the_cbe_dialog() {
        // A 1000x800 frame at 1.5 arcsec/pixel: 0.4167 x 0.3333 degrees.
        let (cutout, warning) = Cutout::for_field(survey::DSS2_RED, 83.8, -5.4, 0.4167, 0.3333, 1000, 800, 12.5);
        assert!(warning.is_none());
        assert_eq!(cutout.fov, 0.4167 * 2.0, "the larger axis grown by the padding factor");
        assert_eq!((cutout.width, cutout.height), (2000, 1600), "the size grown by the padding factor");
        let url = cutout.url();
        assert_eq!(
            url,
            "https://alasky.cds.unistra.fr/hips-image-services/hips2fits?hips=CDS/P/DSS2/red&width=2000&height=1600&fov=0.833400&projection=TAN&coordsys=icrs&ra=83.800000&dec=-5.400000&rotation_angle=12.500&format=fits"
        );
    }

    #[test]
    fn the_size_is_capped_keeping_the_aspect_ratio() {
        let (cutout, _) = Cutout::for_field(survey::UNWISE_COLOR, 10.0, 20.0, 2.0, 1.5, 3000, 2000, 0.0);
        assert_eq!(cutout.width, MAX_DIM);
        assert_eq!(cutout.height, 1365, "2000 x 2 scaled by 2048/6000");
    }

    #[test]
    fn an_out_of_range_field_falls_back_to_one_degree_and_says_so() {
        let (cutout, warning) = Cutout::for_field(survey::DSS2_RED, 0.0, 0.0, 90.0, 0.5, 100, 100, 0.0);
        assert_eq!(cutout.fov, 2.0, "one degree grown by the padding factor");
        let warning = warning.expect("the warning of the dialog");
        assert!(warning.starts_with("WARNING: computed FoV (90.0000 deg) is out of range"), "{warning}");
        let (_, none) = Cutout::for_field(survey::DSS2_RED, 0.0, 0.0, 0.0000001, 0.0000001, 100, 100, 0.0);
        assert!(none.is_some(), "a field of view under a thousandth of a degree is out of range too");
        let (_, edge) = Cutout::for_field(survey::DSS2_RED, 0.0, 0.0, 0.001, 0.001, 100, 100, 0.0);
        assert!(edge.is_none(), "a thousandth of a degree is the low edge of the accepted range");
    }

    #[test]
    fn the_cache_key_rounds_the_way_the_reference_rounds() {
        let a =
            Cutout { hips: "CDS/P/DSS2/red".into(), ra: 83.801, dec: -5.401, fov: 0.834, width: 200, height: 160, rotation_angle: 12.44 };
        let b = Cutout { ra: 83.803, dec: -5.399, fov: 0.834, rotation_angle: 12.44, ..a.clone() };
        let c2 = Cutout { rotation_angle: 12.46, ..a.clone() };
        assert_ne!(a.cache_key(), c2.cache_key(), "a tenth of a degree of rotation is not noise");
        assert_eq!(a.cache_key(), b.cache_key(), "the rounding step of the field of view swallows the difference");
        let c = Cutout { ra: 84.9, ..a.clone() };
        assert_ne!(a.cache_key(), c.cache_key());
        assert_eq!(a.cache_key(), "CDS/P/DSS2/red_83.817000_-5.421000_0.830000_200_160_12.4");
    }

    #[test]
    fn the_md5_is_the_one_of_rfc_1321() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(md5_hex(b"message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
        assert_eq!(md5_hex(b"abcdefghijklmnopqrstuvwxyz"), "c3fcd3d76192e4007dfb496cca67e13b");
        // Sixty four bytes, the block size: the padding adds a whole block.
        assert_eq!(md5_hex(&[b'a'; 64]), "014842d480b571495a4a0363793f7367");
    }

    #[test]
    fn an_error_page_is_refused_before_it_reaches_the_reader() {
        assert!(accept_body(b"").unwrap_err().contains("empty response"));
        assert!(accept_body(b"Error: unknown hips").unwrap_err().starts_with("HiPS service error: Error: unknown hips"));
        assert!(accept_body(b"<!DOCTYPE html><html>").is_err());
        assert!(accept_body(b"<html><body>502</body></html>").is_err());
        assert!(accept_body(b"SIMPLE  =                    T").is_ok(), "a FITS is accepted");
    }

    #[test]
    fn the_cache_stores_returns_and_forgets_one_answer() {
        let dir = std::env::temp_dir().join(format!("astrot_hips_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = Cache::new(&dir);
        let (cutout, _) = Cutout::for_field(survey::DSS2_RED, 10.0, 20.0, 1.0, 1.0, 100, 100, 0.0);
        assert!(cache.get(&cutout).is_none(), "nothing is cached yet");
        let path = cache.put(&cutout, b"SIMPLE  = T").expect("the answer on disk");
        assert!(path.ends_with(format!("{}.fits", md5_hex(cutout.cache_key().as_bytes()))));
        assert_eq!(cache.get(&cutout), Some(b"SIMPLE  = T".to_vec()));
        assert_eq!(cache.size(), 11);
        cache.forget(&cutout);
        assert!(cache.get(&cutout).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_oldest_answers_go_first_when_the_folder_is_over_budget() {
        let dir = std::env::temp_dir().join(format!("astrot_hips_lru_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = Cache::with_limit(&dir, 12);
        let mut paths = Vec::new();
        for i in 0..4u8 {
            let (cutout, _) = Cutout::for_field(survey::DSS2_RED, 10.0 + i as f64, 20.0, 1.0, 1.0, 100, 100, 0.0);
            let path = cache.put(&cutout, &[i; 6]).expect("the answer on disk");
            // Distinguish the ages: the filesystem may stamp them within the same tick.
            let age = std::time::SystemTime::now() - std::time::Duration::from_secs(100 - u64::from(i) * 10);
            if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&path) {
                let _ = file.set_modified(age);
            }
            paths.push(path);
        }
        assert_eq!(cache.size(), 24, "four six byte answers");
        assert_eq!(cache.cleanup(), 2, "the two oldest go");
        assert!(!paths[0].exists() && !paths[1].exists());
        assert!(paths[2].exists() && paths[3].exists());
        assert_eq!(cache.size(), 12);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cutout_is_downloaded_once_and_served_from_the_folder() {
        let dir = std::env::temp_dir().join(format!("astrot_hips_fetch_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("the address").port();
        let handle = std::thread::spawn(move || {
            // One answer only: a second request would wait forever and fail the test.
            if let Ok((mut socket, _)) = listener.accept() {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request);
                let body = b"SIMPLE  =                    T / the FITS magic";
                let mut response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/fits\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                response.extend_from_slice(body);
                let _ = socket.write_all(&response);
            }
        });
        let cache = Cache::new(&dir);
        let (cutout, _) = Cutout::for_field(survey::DSS2_RED, 1.0, 2.0, 1.0, 1.0, 50, 50, 0.0);
        let endpoint = format!("http://127.0.0.1:{port}/hips2fits");
        let body = fetch_url(&cutout.url_with(&endpoint), Duration::from_secs(10)).expect("the answer");
        assert!(body.starts_with(b"SIMPLE"));
        let path = cache.put(&cutout, &body).expect("the answer on disk");
        assert_eq!(cache.file(&cutout, Duration::from_secs(1)).expect("the cached file"), path);
        handle.join().expect("the server thread");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_combos_labels_map_to_the_identifiers() {
        assert_eq!(survey::id_of("DSS2 red"), Some(survey::DSS2_RED));
        assert_eq!(survey::id_of("nothing"), None);
        assert_eq!(survey::ALL.len(), 5);
    }
}
