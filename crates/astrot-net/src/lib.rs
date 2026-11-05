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
    let agent = ureq::AgentBuilder::new()
        .timeout(timeout)
        .user_agent(concat!("AstroT/", env!("CARGO_PKG_VERSION"), " (package downloader)"))
        .build();
    let response = agent.get(url).call().map_err(|err| match err {
        ureq::Error::Status(code, _) => format!("the server answered HTTP {code}"),
        ureq::Error::Transport(t) => format!("the request failed: {t}"),
    })?;
    let total = response.header("Content-Length").and_then(|v| v.parse::<u64>().ok());
    let mut file = std::fs::File::create(dest).map_err(|e| format!("cannot create {}: {e}", dest.display()))?;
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
            let _ = std::fs::remove_file(dest);
            return Err(format!("the download exceeded the {max_bytes} byte cap"));
        }
        std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
        progress(written, total);
    }
    std::io::Write::flush(&mut file).map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
    Ok(written)
}

/// Fetch a URL. The timeout is a connect and read timeout; the user agent names AstroT and the
/// catalogue interfaces it speaks, as the reference identifies itself.
pub fn fetch(url: &str, timeout: Duration) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(timeout)
        .user_agent(concat!("AstroT/", env!("CARGO_PKG_VERSION"), " (catalogue TAP client)"))
        .build();
    let response = agent.get(url).call().map_err(|err| match err {
        ureq::Error::Status(code, _) => format!("the server answered HTTP {code}"),
        ureq::Error::Transport(t) => format!("the request failed: {t}"),
    })?;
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
    let body = fetch(&url, Duration::from_secs(60))?;
    parse_csv(&body)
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
