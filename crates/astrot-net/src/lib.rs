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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable))]

use std::io::Read;
use std::time::Duration;

pub mod hash;
pub mod hips;
pub mod models;
pub mod update;

/// The host of the star catalogues the solvers download, and how long the check at startup waits.
pub const CATALOGUE_HOST: &str = "tapvizier.cds.unistra.fr";
pub const CATALOGUE_PING_TIMEOUT: Duration = Duration::from_secs(4);

/// The mirrors of VizieR, tried in turn when the server of the reference does not answer.
pub const VIZIER_MIRRORS: [&str; 7] = [
    "https://vizier.cfa.harvard.edu",
    "https://vizier.idia.ac.za",
    "https://vizier.nao.ac.jp",
    "https://vizier.iucaa.in",
    "http://vizier.china-vo.org",
    "https://vizier.cds.unistra.fr",
    "https://vizier.u-strasbg.fr",
];

/// A cone of a VizieR table asked to the mirrors, which speak ASU instead of TAP.
#[derive(Debug, Clone, Copy)]
pub struct MirrorCone<'a> {
    /// The table, as `I/297/out`.
    pub source: &'a str,
    /// `(column, alias)` of the answer.
    pub columns: &'a [(&'a str, &'a str)],
    pub mag_column: &'a str,
    pub limit: Option<f64>,
    pub ra: f64,
    pub dec: f64,
    pub radius_arcmin: f64,
}

impl MirrorCone<'_> {
    /// The ASU request of the cone on a mirror.
    pub fn url(&self, mirror: &str) -> String {
        let columns: Vec<&str> = self.columns.iter().map(|c| c.0).collect();
        let sign = if self.dec < 0.0 { "-" } else { "%2B" };
        let mut url = format!(
            "{mirror}/viz-bin/asu-tsv?-source={}&-c={:.4}%20{sign}{:.4}&-c.eq=J2000&-c.rm={:.2}&-c.geom=r&-out.max=unlimited&-oc.form=dec&-out={}",
            self.source,
            self.ra,
            self.dec.abs(),
            self.radius_arcmin,
            columns.join(",")
        );
        if let Some(limit) = self.limit {
            url.push_str(&format!("&{}=%3C%3D{limit:.1}", self.mag_column));
        }
        url
    }
}

/// The table of an ASU answer as the CSV of a TAP answer, with the aliases as header: `None` when
/// it holds no star, or not the columns asked (a mirror does not carry every catalogue).
pub fn asu_to_csv(text: &str, columns: &[(&str, &str)]) -> Option<String> {
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty() && !l.starts_with('#'));
    let header: Vec<&str> = lines.next()?.split('\t').map(str::trim).collect();
    let at: Option<Vec<usize>> = columns.iter().map(|c| header.iter().position(|h| *h == c.0)).collect();
    let at = at?;
    let mut csv = columns.iter().map(|c| c.1).collect::<Vec<_>>().join(",");
    csv.push('\n');
    let mut rows = 0usize;
    for line in lines {
        let fields: Vec<&str> = line.split('\t').map(str::trim).collect();
        // The line of the units and the rule under the header have no number in them.
        if fields.first().is_none_or(|f| f.parse::<f64>().is_err()) {
            continue;
        }
        let row: Vec<&str> = at.iter().map(|&k| fields.get(k).copied().unwrap_or("")).collect();
        csv.push_str(&row.join(","));
        csv.push('\n');
        rows += 1;
    }
    (rows > 0).then_some(csv)
}

/// How long the server of the reference is left aside after it failed to answer.
pub const PRIMARY_REST: Duration = Duration::from_secs(5 * 60);

/// When the server of the reference failed last: until [`PRIMARY_REST`] has passed the requests
/// go straight to the mirrors, instead of waiting for the server once more on every frame of a
/// sequence.
static PRIMARY_FAILED_AT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Whether the server of the reference failed less than [`PRIMARY_REST`] ago.
pub fn primary_resting() -> bool {
    PRIMARY_FAILED_AT.lock().ok().and_then(|at| *at).is_some_and(|at| at.elapsed() < PRIMARY_REST)
}

/// Note that the server of the reference did not answer (`ok == false`) or answered.
pub fn primary_answered(ok: bool) {
    if let Ok(mut at) = PRIMARY_FAILED_AT.lock() {
        *at = if ok { None } else { Some(std::time::Instant::now()) };
    }
}

/// The mirror that answered last: the next requests of the run start from it.
static GOOD_MIRROR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The cone from the first mirror that gives it, as CSV, with the name of the mirror.
pub fn fetch_from_mirrors(cone: &MirrorCone, timeout: Duration) -> Result<(String, &'static str), String> {
    let n = VIZIER_MIRRORS.len();
    let first = GOOD_MIRROR.load(std::sync::atomic::Ordering::Relaxed);
    for k in (first..first + n).map(|k| k % n) {
        let mirror = VIZIER_MIRRORS[k];
        let Ok(body) = fetch(&cone.url(mirror), timeout) else { continue };
        if let Some(csv) = asu_to_csv(&body, cone.columns) {
            GOOD_MIRROR.store(k, std::sync::atomic::Ordering::Relaxed);
            return Ok((csv, mirror));
        }
    }
    Err("no VizieR server can be reached at the moment".to_string())
}

/// Whether the server of the reference or any mirror of VizieR accepts a connection in time.
pub fn catalogue_servers_reachable() -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let hosts =
        std::iter::once(CATALOGUE_HOST.to_string()).chain(VIZIER_MIRRORS.iter().map(|m| m.rsplit('/').next().unwrap_or(m).to_string()));
    let mut asked = 0usize;
    for host in hosts {
        let tx = tx.clone();
        let spawned = std::thread::Builder::new().name("astrot-ping".into()).spawn(move || {
            let port = 443;
            let _ = tx.send(reachable(&host, port, CATALOGUE_PING_TIMEOUT) || reachable(&host, 80, CATALOGUE_PING_TIMEOUT));
        });
        asked += usize::from(spawned.is_ok());
    }
    drop(tx);
    (0..asked).any(|_| rx.recv().unwrap_or(false))
}

/// Whether `host` accepts a connection on `port` within `timeout`: nothing is sent, and a slow name
/// lookup counts in the time.
pub fn reachable(host: &str, port: u16, timeout: Duration) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    let (tx, rx) = std::sync::mpsc::channel();
    let host = host.to_string();
    let worker = std::thread::Builder::new().name("astrot-ping".into()).spawn(move || {
        let address = (host.as_str(), port).to_socket_addrs().ok().and_then(|mut all| all.next());
        let _ = tx.send(address.is_some_and(|a| TcpStream::connect_timeout(&a, timeout).is_ok()));
    });
    worker.is_ok() && rx.recv_timeout(timeout).unwrap_or(false)
}

/// The TAP endpoints of the reference.
pub mod server {
    /// `VIZIER_TAP_QUERY` of `remote_catalogues.h`.
    pub const VIZIER: &str = "https://tapvizier.cds.unistra.fr/TAPVizieR/tap/sync";
    /// `SIMBAD_TAP_QUERY`.
    pub const SIMBAD: &str = "https://simbad.cds.unistra.fr/simbad/sim-tap/sync";
    /// `GAIA_DR3_QUERY` (the reference posts asynchronously; the synchronous endpoint answers
    /// the same ADQL and is used here).
    pub const GAIA: &str = "https://gea.esac.esa.int/tap-server/tap/sync";
}

/// One catalogue the engine knows, with the table code and the columns of its TAP query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Table {
    pub name: &'static str,
    pub code: &'static str,
    pub server: &'static str,
    pub ra: &'static str,
    pub dec: &'static str,
    pub mag: &'static str,
    pub bmag: &'static str,
    pub pmra: &'static str,
    pub pmdec: &'static str,
    pub teff: Option<&'static str>,
    pub name_col: Option<&'static str>,
}

/// The catalogue tables of `catalog_to_tap_fields`, with the names the command accepts.
pub const TABLES: &[Table] = &[
    Table {
        name: "gaia",
        code: "gaiadr3.gaia_source",
        server: server::GAIA,
        ra: "ra",
        dec: "dec",
        mag: "phot_g_mean_mag",
        bmag: "phot_bp_mean_mag",
        pmra: "pmra",
        pmdec: "pmdec",
        teff: Some("teff_gspphot"),
        name_col: None,
    },
    Table {
        name: "gaiadr3",
        code: "\"I/355/gaiadr3\"",
        server: server::VIZIER,
        ra: "RA_ICRS",
        dec: "DE_ICRS",
        mag: "Gmag",
        bmag: "BPmag",
        pmra: "pmRA",
        pmdec: "pmDE",
        teff: Some("teff_gspphot"),
        name_col: None,
    },
    Table {
        name: "apass",
        code: "\"II/336/apass9\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "Vmag",
        bmag: "Bmag",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: None,
    },
    Table {
        name: "nomad",
        code: "\"I/297/out\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "Vmag",
        bmag: "Bmag",
        pmra: "pmRA",
        pmdec: "pmDE",
        teff: None,
        name_col: None,
    },
    Table {
        name: "tycho2",
        code: "\"I/259/tyc2\"",
        server: server::VIZIER,
        ra: "RAmdeg",
        dec: "DEmdeg",
        mag: "VTmag",
        bmag: "BTmag",
        pmra: "pmRA",
        pmdec: "pmDE",
        teff: None,
        name_col: None,
    },
    Table {
        name: "bsc",
        code: "\"V/50/catalog\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "Vmag",
        bmag: "",
        pmra: "pmRA",
        pmdec: "pmDE",
        teff: None,
        name_col: Some("Name"),
    },
    Table {
        name: "ppmxl",
        code: "\"I/317/sample\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "Jmag",
        bmag: "",
        pmra: "pmRA",
        pmdec: "pmDE",
        teff: None,
        name_col: None,
    },
    Table {
        name: "gcvs",
        code: "\"B/gcvs/gcvs_cat\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "magMax",
        bmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: Some("VarName"),
    },
    Table {
        name: "vsx",
        code: "\"B/vsx/vsx\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "max",
        bmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: Some("Name"),
    },
    Table {
        name: "varisum",
        code: "\"I/358/varisum\"",
        server: server::VIZIER,
        ra: "RA_ICRS",
        dec: "DE_ICRS",
        mag: "Gmagmax",
        bmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: Some("Source"),
    },
    Table {
        name: "pgc",
        code: "\"VII/237/pgc\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "",
        bmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: Some("PGC"),
    },
    Table {
        name: "hyperleda",
        code: "\"VII/237/pgc\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "",
        bmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: Some("PGC"),
    },
    Table {
        name: "simbad",
        code: "basic",
        server: server::SIMBAD,
        ra: "ra",
        dec: "dec",
        mag: "V",
        bmag: "B",
        pmra: "pmra",
        pmdec: "pmdec",
        teff: None,
        name_col: Some("main_id"),
    },
];

/// The table of a name (`gaia`, `apass`, ...), or `None`.
pub fn table(name: &str) -> Option<&'static Table> {
    let name = name.to_ascii_lowercase();
    TABLES.iter().find(|t| t.name == name)
}

/// ADQL cone search with the columns renamed as `cat_columns` of the engine, formatted as the
/// reference formats it (`SELECT+col+as+alias,...+FROM+code+WHERE+CONTAINS(...)`), with an
/// optional magnitude limit and row cap.
pub fn cone_url(t: &Table, ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>, max: usize) -> String {
    let mut columns: Vec<String> = Vec::new();
    let mut push = |col: &str, alias: &str| {
        if !col.is_empty() {
            columns.push(format!("{col}+as+{alias}"));
        }
    };
    push(t.ra, "ra");
    push(t.dec, "dec");
    push(t.mag, "mag");
    push(t.bmag, "bmag");
    push(t.pmra, "pmra");
    push(t.pmdec, "pmdec");
    if let Some(teff) = t.teff {
        push(teff, "teff");
    }
    if let Some(name) = t.name_col {
        push(name, "name");
    }
    let mut url = format!(
        "{}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&MAXREC={}&QUERY=SELECT+{}+FROM+{}+WHERE+CONTAINS(POINT('ICRS',{},{})+CIRCLE('ICRS',{:.6},{:.6},{:.6}))=1",
        t.server,
        max.max(1),
        columns.join(","),
        t.code,
        t.ra,
        t.dec,
        ra,
        dec,
        radius_deg.max(0.0)
    );
    if let Some(mag) = limit_mag.filter(|m| m.is_finite()).filter(|_| !t.mag.is_empty()) {
        url.push_str(&format!("+AND+{}+<=+{:.3}", t.mag, mag));
    }
    url
}

/// One row of an answer, the fields the engine keeps of a `cat_item`.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub ra: f64,
    pub dec: f64,
    pub mag: Option<f64>,
    pub bmag: Option<f64>,
    pub pmra: Option<f64>,
    pub pmdec: Option<f64>,
    pub teff: Option<f64>,
}

/// Parse a TAP CSV answer. The header names the columns with the aliases `cone_url` asks for;
/// blank lines and lines starting with a hash are skipped, as are the rows without a position.
pub fn parse_csv(text: &str) -> Result<Vec<Row>, String> {
    let mut header: Option<Vec<String>> = None;
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let Some(cols) = header.as_ref() else {
            let parsed: Vec<String> =
                fields.iter().map(|f| f.trim_start_matches('\u{feff}').trim_matches('"').to_ascii_lowercase()).collect();
            if !parsed.iter().any(|c| c == "ra") || !parsed.iter().any(|c| c == "dec") {
                return Err("the answer has no ra and dec columns".into());
            }
            header = Some(parsed);
            continue;
        };
        if fields.len() != cols.len() {
            return Err(format!("a row has {} fields, the header has {}", fields.len(), cols.len()));
        }
        let at = |name: &str| cols.iter().position(|c| c == name);
        let value = |name: &str| at(name).and_then(|i| fields.get(i)).map(|v| v.trim_matches('"').trim()).filter(|v| !v.is_empty());
        let number = |name: &str| value(name).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        let Some(ra) = number("ra") else { continue };
        let Some(dec) = number("dec") else { continue };
        rows.push(Row {
            name: value("name").unwrap_or("object").to_string(),
            ra,
            dec,
            mag: number("mag"),
            bmag: number("bmag"),
            pmra: number("pmra"),
            pmdec: number("pmdec"),
            teff: number("teff"),
        });
    }
    Ok(rows)
}

/// Download a URL to a local file, streaming it in fixed chunks with a size cap (used by the
/// TStar ModelDownloader/AstapDownloader ports: the model archives are several hundred
/// megabytes and do not belong in memory). `progress` gets (bytes written, total or None).
pub fn download_to_file(
    url: &str,
    dest: &std::path::Path,
    timeout: Duration,
    max_bytes: u64,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    // Scripts and test harnesses can disable the network entirely (CI, offline labs, the
    // panic hunt draining every command with hostile arguments).
    if std::env::var_os("ASTROT_NO_NETWORK").is_some() {
        return Err("network disabled (ASTROT_NO_NETWORK is set)".to_string());
    }
    let name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| format!("download destination {} has no file name", dest.display()))?;
    // Stage beside the final file so the final rename stays on the same file system. The name is
    // private to this process and `create_new` refuses to overwrite a leftover or attacker-made
    // staging file. No caller sees a partially downloaded final file.
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let partial = dest.with_file_name(format!(".{name}.part-{}-{nonce}", std::process::id()));
    let result = (|| {
        let agent = ureq::AgentBuilder::new()
            .timeout(timeout)
            .user_agent(concat!("AstroT/", env!("CARGO_PKG_VERSION"), " (package downloader)"))
            .build();
        let response = agent.get(url).call().map_err(|_| "the server cannot be reached at the moment".to_string())?;
        let total = response.header("Content-Length").and_then(|v| v.parse::<u64>().ok());
        if total.is_some_and(|bytes| bytes > max_bytes) {
            return Err(format!("the download exceeds the {max_bytes} byte cap"));
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)
            .map_err(|e| format!("cannot create {}: {e}", partial.display()))?;
        let mut written: u64 = 0;
        let mut buf = vec![0u8; 512 * 1024];
        let mut reader = response.into_reader();
        loop {
            let n = std::io::Read::read(&mut reader, &mut buf).map_err(|e| format!("the download was interrupted: {e}"))?;
            if n == 0 {
                break;
            }
            written += n as u64;
            if written > max_bytes {
                return Err(format!("the download exceeded the {max_bytes} byte cap"));
            }
            std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| format!("cannot write {}: {e}", partial.display()))?;
            progress(written, total);
        }
        std::io::Write::flush(&mut file).map_err(|e| format!("cannot write {}: {e}", partial.display()))?;
        drop(file);
        // `std::fs::rename` replaces an existing file on every platform (`MoveFileExW` with
        // `MOVEFILE_REPLACE_EXISTING` on Windows), so the old file stays whole until the new one
        // takes its place.
        std::fs::rename(&partial, dest).map_err(|e| format!("cannot finalize {}: {e}", dest.display()))?;
        Ok(written)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

/// Fetch a URL. The timeout is a connect and read timeout; the user agent names AstroT and the
/// catalogue interfaces it speaks, as the reference identifies itself.
pub fn fetch(url: &str, timeout: Duration) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(timeout)
        .user_agent(concat!("AstroT/", env!("CARGO_PKG_VERSION"), " (catalogue TAP client)"))
        .build();
    let response = agent.get(url).call().map_err(|_| "the VizieR servers cannot be reached at the moment".to_string())?;
    let mut body = String::new();
    response
        .into_reader()
        .take(16 * 1024 * 1024)
        .read_to_string(&mut body)
        .map_err(|err| format!("the answer could not be read: {err}"))?;
    Ok(body)
}

/// Query a table around a position and parse the answer.
pub fn cone_search(t: &Table, ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>, max: usize) -> Result<Vec<Row>, String> {
    if !(ra.is_finite() && dec.is_finite() && radius_deg.is_finite()) || radius_deg <= 0.0 {
        return Err("the cone search needs a finite position and a positive radius".into());
    }
    let url = cone_url(t, ra, dec, radius_deg, limit_mag, max);
    let vizier = t.server == server::VIZIER;
    let answer = if vizier && primary_resting() {
        Err("the catalogue server did not answer a few minutes ago, the mirrors are asked instead".to_string())
    } else {
        let answer = fetch(&url, Duration::from_secs(60));
        if vizier {
            primary_answered(answer.is_ok());
        }
        answer
    };
    match answer {
        Ok(body) => parse_csv(&body),
        Err(err) if vizier => {
            // The mirrors carry the same tables under the same names.
            let mut columns: Vec<(&str, &str)> =
                vec![(t.ra, "ra"), (t.dec, "dec"), (t.mag, "mag"), (t.bmag, "bmag"), (t.pmra, "pmra"), (t.pmdec, "pmdec")];
            if let Some(teff) = t.teff {
                columns.push((teff, "teff"));
            }
            if let Some(name) = t.name_col {
                columns.push((name, "name"));
            }
            columns.retain(|c| !c.0.is_empty());
            let cone = MirrorCone {
                source: t.code.trim_matches('"'),
                columns: &columns,
                mag_column: t.mag,
                limit: limit_mag.filter(|m| m.is_finite() && !t.mag.is_empty()),
                ra,
                dec,
                radius_arcmin: radius_deg * 60.0,
            };
            let (csv, _) = fetch_from_mirrors(&cone, Duration::from_secs(30)).map_err(|_| err)?;
            let mut rows = parse_csv(&csv)?;
            rows.truncate(max.max(1));
            Ok(rows)
        }
        Err(err) => Err(err),
    }
}

/// The CDS name resolver Siril asks for the coordinates of an object (`CDSSESAME`).
pub const SESAME: &str = "https://cds.unistra.fr/cgi-bin/nph-sesame";

/// `g_uri_escape_string(name, NULL, FALSE)`: every byte outside the unreserved set escaped.
fn uri_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The coordinates of the answer of Sesame (`parse_resolver_buffer`): the first `%J ra dec`
/// line, in degrees.
pub fn parse_sesame(text: &str) -> Option<(f64, f64)> {
    text.lines().find_map(|line| {
        let rest = line.strip_prefix("%J ")?;
        let mut fields = rest.split_whitespace();
        let ra = fields.next()?.parse::<f64>().ok()?;
        let dec = fields.next()?.parse::<f64>().ok()?;
        (ra.is_finite() && dec.is_finite()).then_some((ra, dec))
    })
}

/// Resolve an object name to its J2000 coordinates through CDS Sesame (`/-oI/A?name`), as the
/// astrometry dialog of Siril does.
pub fn sesame(name: &str) -> Result<(f64, f64), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("no object name".into());
    }
    let body = fetch(&format!("{SESAME}/-oI/A?{}", uri_escape(name)), Duration::from_secs(30))?;
    parse_sesame(&body).ok_or_else(|| format!("{name} was not found"))
}

/// Write rows as the CSV of the command (`catalog_query` and the PCC cache): the catalogue
/// columns of the engine plus the provenance table.
pub fn to_csv(t: &Table, rows: &[Row]) -> String {
    let mut out = format!("# catalogue {}\nname,ra,dec,mag,bmag,pmra,pmdec,teff\n", t.name);
    for r in rows {
        let clean = |s: &str| s.replace(',', " ");
        out.push_str(&format!(
            "{},{:.6},{:.6},{},{},{},{},{}\n",
            clean(&r.name),
            r.ra,
            r.dec,
            r.mag.map(|v| format!("{v:.3}")).unwrap_or_default(),
            r.bmag.map(|v| format!("{v:.3}")).unwrap_or_default(),
            r.pmra.map(|v| format!("{v:.3}")).unwrap_or_default(),
            r.pmdec.map(|v| format!("{v:.3}")).unwrap_or_default(),
            r.teff.map(|v| format!("{v:.0}")).unwrap_or_default()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_table_of_a_mirror_becomes_the_csv_of_the_reference() {
        let columns = [("RAJ2000", "ra"), ("DEJ2000", "dec"), ("Vmag", "mag")];
        let answer =
            "#INFO\tname=x\n\n#RESOURCE=\nRAJ2000\tDEJ2000\tVmag\nmag\tdeg\tdeg\n---\t---\t---\n270.5\t-24.1\t 9.25\n271.0\t-24.2\t\n";
        assert_eq!(asu_to_csv(answer, &columns).as_deref(), Some("ra,dec,mag\n270.5,-24.1,9.25\n271.0,-24.2,\n"));
        assert_eq!(asu_to_csv("#only comments\n", &columns), None, "no table");
        assert_eq!(asu_to_csv("RAJ2000\tDEJ2000\tVmag\nmag\tdeg\tdeg\n", &columns), None, "no star");
        assert_eq!(asu_to_csv("RAJ2000\tVmag\n1\t2\n", &columns), None, "a column is missing");
    }

    #[test]
    fn the_request_of_a_mirror_keeps_the_cone_and_the_limit() {
        let columns = [("RAJ2000", "ra"), ("DEJ2000", "dec")];
        let cone = MirrorCone {
            source: "I/297/out",
            columns: &columns,
            mag_column: "Vmag",
            limit: Some(17.0),
            ra: 270.9,
            dec: -24.4,
            radius_arcmin: 60.0,
        };
        assert_eq!(
            cone.url("https://m"),
            "https://m/viz-bin/asu-tsv?-source=I/297/out&-c=270.9000%20-24.4000&-c.eq=J2000&-c.rm=60.00&-c.geom=r&-out.max=unlimited&-oc.form=dec&-out=RAJ2000,DEJ2000&Vmag=%3C%3D17.0"
        );
    }

    #[test]
    fn a_host_answers_or_the_time_runs_out() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(reachable("127.0.0.1", port, Duration::from_secs(2)));
        drop(listener);
        assert!(!reachable("127.0.0.1", port, Duration::from_millis(500)));
        assert!(!reachable("name that cannot resolve", 80, Duration::from_millis(500)));
    }

    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn the_gaia_query_is_the_reference_request_with_the_expected_columns() {
        let t = table("gaiadr3").expect("the Gaia table");
        let url = cone_url(t, 83.0, -5.0, 1.0, Some(20.0), 3000);
        assert!(url.starts_with(server::VIZIER), "{url}");
        assert!(url.contains("RA_ICRS+as+ra"), "{url}");
        assert!(url.contains("DE_ICRS+as+dec"), "{url}");
        assert!(url.contains("Gmag+as+mag"), "{url}");
        assert!(url.contains("BPmag+as+bmag"), "{url}");
        assert!(url.contains("teff_gspphot+as+teff"), "{url}");
        assert!(url.contains("FROM+\"I/355/gaiadr3\""), "{url}");
        assert!(url.contains("CIRCLE('ICRS',83.000000,-5.000000,1.000000)"), "{url}");
        assert!(url.contains("+AND+Gmag+<=+20.000"), "{url}");
    }

    #[test]
    fn the_pgc_query_names_the_hyperleda_table_without_a_magnitude_column() {
        let t = table("pgc").expect("the PGC table");
        let url = cone_url(t, 10.0, 20.0, 0.5, Some(18.0), 2000);
        assert!(url.contains("FROM+\"VII/237/pgc\""), "{url}");
        assert!(url.contains("PGC+as+name"), "{url}");
        assert!(url.contains("RAJ2000+as+ra"), "{url}");
        assert!(!url.contains("+as+mag"), "there is no magnitude column: {url}");
        assert!(!url.contains("<=+18.000"), "the limit is not applied without a column: {url}");
        assert_eq!(table("hyperleda").map(|t| t.code), Some("\"VII/237/pgc\""));
    }

    #[test]
    fn a_csv_answer_is_read_by_column_name() {
        let text = "ra,dec,mag,bmag,pmra,pmdec,teff\n83.1,-5.2,12.5,13.1,1.0,2.0,5800\na,84.0,1.0,9.0,10.0,,4000\n";
        let rows = parse_csv(text).expect("the answer");
        assert_eq!(rows.len(), 1, "the row without a position is skipped");
        assert!((rows[0].ra - 83.1).abs() < 1e-9);
        assert_eq!(rows[0].mag, Some(12.5));
        assert_eq!(rows[0].teff, Some(5800.0));
    }

    #[test]
    fn the_sesame_answer_gives_the_j2000_position() {
        let answer = "# M31
#=Sc=Simbad (via url):    1
%@ 503
%I.0 M  31
%J 10.68470833 +41.26875000 = 00:42:44.33 +41:16:07.5
";
        assert_eq!(parse_sesame(answer), Some((10.68470833, 41.26875)));
        assert_eq!(
            parse_sesame(
                "#! *** Nothing found ***
"
            ),
            None
        );
        assert_eq!(uri_escape("BD+30 3639"), "BD%2B30%203639");
    }

    #[test]
    fn an_answer_without_position_columns_is_refused() {
        let err = parse_csv("name,mag\nM1,8.0\n").expect_err("no ra/dec");
        assert!(err.contains("ra and dec"), "{err}");
    }

    #[test]
    fn fetch_reads_a_loopback_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("the address").port();
        let handle = std::thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut request = [0u8; 1024];
                let _ = socket.read(&mut request);
                let body = "ra,dec,mag\n1.0,2.0,3.0\n";
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/csv\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes());
            }
        });
        let body = fetch(&format!("http://127.0.0.1:{port}/tap"), Duration::from_secs(10)).expect("the answer");
        assert!(body.contains("ra,dec,mag"));
        handle.join().expect("the server thread");
    }

    #[test]
    fn the_csv_written_by_the_command_keeps_the_columns() {
        let rows =
            vec![Row { name: "M 42".into(), ra: 83.8, dec: -5.4, mag: Some(4.0), bmag: None, pmra: None, pmdec: None, teff: Some(5800.0) }];
        let csv = to_csv(table("gaia").unwrap_or(&TABLES[0]), &rows);
        assert!(csv.starts_with("# catalogue gaia\nname,ra,dec,mag,bmag,pmra,pmdec,teff\n"), "{csv}");
        assert!(csv.contains("M 42,83.800000,-5.400000,4.000,,,,"), "{csv}");
    }
}

#[cfg(test)]
mod primary_rest_tests {
    #[test]
    fn a_failed_server_rests_until_it_answers() {
        super::primary_answered(false);
        assert!(super::primary_resting());
        super::primary_answered(true);
        assert!(!super::primary_resting());
    }
}
