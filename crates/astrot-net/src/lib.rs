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
pub const CATALOGUE_HOST: &str = "tapvizier.u-strasbg.fr";
pub const CATALOGUE_PING_TIMEOUT: Duration = Duration::from_secs(4);

/// The mirrors of VizieR, tried in turn when the TAP server of the reference does not answer:
/// the list of `CatalogClient` in its order (Strasbourg, its alias, Cambridge, Tokyo, Pune,
/// Beijing), then Cape Town. The mirror that answered last is asked first afterwards.
pub const VIZIER_MIRRORS: [&str; 7] = [
    "https://vizier.u-strasbg.fr",
    "https://vizier.cds.unistra.fr",
    "https://vizier.cfa.harvard.edu",
    "https://vizier.nao.ac.jp",
    "https://vizier.iucaa.in",
    "http://vizier.china-vo.org",
    "https://vizier.idia.ac.za",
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
            columns.join(",").replace("'", "%27")
        );
        if let Some(limit) = self.limit {
            url.push_str(&format!("&{}=%3C%3D{limit:.1}", self.mag_column.replace("'", "%27")));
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

/// The pauses before the new attempts of [`patiently`].
const PAUSES: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(15)];

/// How long a query may have taken so far for [`patiently`] to try it again.
const PATIENCE: Duration = Duration::from_secs(90);

/// Whether an error of [`fetch`] is one a moment can heal: a server that is overloaded or in
/// maintenance, a connection that is refused or cut. A name nobody resolves (no network) and a
/// query the server refuses stay as they are.
pub fn temporary(err: &str) -> bool {
    const STATUS: [&str; 8] =
        ["error 408", "error 425", "error 429", "error 500", "error 502", "error 503", "error 504", "a page instead of a table"];
    const LINE: [&str; 7] = [
        "the service is busy",
        "cannot be reached at the moment",
        "was interrupted",
        "the request to ",
        "could not be read",
        "did not answer a few minutes ago",
        "no VizieR mirror answers",
    ];
    STATUS.iter().chain(&LINE).any(|text| err.contains(text))
}

/// Runs a query of an online service and asks again, twice at most and after a pause, when it fails
/// for a reason that passes ([`temporary`]). `ask` goes through its server and its mirrors: before
/// a new attempt the ones left aside are taken back, so every one gets another chance.
pub fn patiently<T>(ask: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    patiently_after(&PAUSES, ask)
}

fn patiently_after<T>(pauses: &[Duration], mut ask: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    let start = std::time::Instant::now();
    let mut answer = ask();
    for (k, pause) in pauses.iter().enumerate() {
        let Err(err) = &answer else { break };
        if !temporary(err) || start.elapsed() > PATIENCE || std::env::var_os("ASTROT_NO_NETWORK").is_some() {
            break;
        }
        if nobody_waits() {
            break;
        }
        say(&format!("The online service does not answer: attempt {} of {} in {} seconds", k + 2, pauses.len() + 1, pause.as_secs()));
        let until = std::time::Instant::now() + *pause;
        while std::time::Instant::now() < until {
            astrot_core::stop::point();
            if nobody_waits() {
                return answer;
            }
            std::thread::sleep(Duration::from_millis(100).min(*pause));
        }
        take_back_servers();
        answer = ask();
    }
    answer
}

/// Runs `ask`, which may wait for the network, so that a stop does not wait with it: the work of a
/// thread that can be stopped waits here and leaves at once, what was asked ends by its own time.
fn stoppable<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> T {
    if !astrot_core::stop::active() {
        return ask();
    }
    later(ask).wait()
}

/// A query that runs while who asked works at something else; when this goes, it is left.
#[derive(Debug)]
pub struct Later<T> {
    asked: std::thread::JoinHandle<T>,
    _awaited: Awaited,
}

/// Runs `ask` on a thread of its own.
pub fn later<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> Later<T> {
    let (awaited, over) = awaited();
    Later { asked: std::thread::spawn(move || while_awaited(over, ask)), _awaited: awaited }
}

impl<T> Later<T> {
    /// The answer; a stop does not wait for it.
    pub fn wait(self) -> T {
        while !self.asked.is_finished() {
            astrot_core::stop::point();
            std::thread::sleep(Duration::from_millis(20));
        }
        self.asked.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }
}

/// A server and how it is asked.
pub struct Source<T> {
    name: String,
    ask: Box<dyn FnOnce() -> Result<T, String> + Send>,
}

impl<T> std::fmt::Debug for Source<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Source").field(&self.name).finish()
    }
}

impl<T> Source<T> {
    /// The server at `url`, shown by its host.
    pub fn new(url: &str, ask: impl FnOnce() -> Result<T, String> + Send + 'static) -> Self {
        Self { name: host_port(url).map_or_else(|| url.to_string(), |(host, _)| host), ask: Box::new(ask) }
    }
}

/// How long a server has to answer before the next one is asked too.
const HEAD_START: Duration = Duration::from_secs(6);

/// Shared with the threads that work on an answer: true once nobody waits for it.
pub type Over = std::sync::Arc<std::sync::atomic::AtomicBool>;

thread_local! {
    /// Set when the answer of this thread is not awaited any more.
    static OVER: std::cell::RefCell<Option<Over>> = const { std::cell::RefCell::new(None) };
}

fn nobody_waits() -> bool {
    OVER.with_borrow(|over| over.as_ref().is_some_and(|o| o.load(std::sync::atomic::Ordering::Relaxed)))
}

/// Kept by who waits for an answer: when it goes, in any way, the servers still asked are left and
/// write nothing more in the log.
#[derive(Debug)]
pub struct Awaited(Over);

/// The guard of a wait and what its worker thread takes with it ([`while_awaited`]).
pub fn awaited() -> (Awaited, Over) {
    let over = Over::default();
    (Awaited(over.clone()), over)
}

/// Runs `ask` on this thread as long as somebody waits for its answer.
pub fn while_awaited<T>(over: Over, ask: impl FnOnce() -> T) -> T {
    OVER.set(Some(over));
    let answer = ask();
    OVER.set(None);
    answer
}

/// A line of the log, unless nobody waits for this query any more.
fn say(line: &str) {
    if !nobody_waits() {
        astrot_core::live::log(line);
    }
}

impl Drop for Awaited {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The first good answer of servers that hold the same table. They are asked in their order, the
/// next one as soon as one fails or has not answered within `head_start`: a server that accepts the
/// request and stays silent costs seconds, not its whole time.
pub fn first_answer<T: Send + 'static>(sources: Vec<Source<T>>, head_start: Duration) -> Result<T, String> {
    let start = std::time::Instant::now();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut left = std::collections::VecDeque::from(sources);
    let mut failures: Vec<String> = Vec::new();
    let mut asked = 0usize;
    let mut next = start;
    let ends = Awaited(Over::default());
    loop {
        if nobody_waits() {
            return Err("another server answered first".to_string());
        }
        if std::time::Instant::now() >= next
            && let Some(source) = left.pop_front()
        {
            say(&format!("Asking {}", source.name));
            let (tx, over) = (tx.clone(), ends.0.clone());
            std::thread::spawn(move || {
                let _ = tx.send((source.name, while_awaited(over, source.ask)));
            });
            asked += 1;
            next = std::time::Instant::now() + head_start;
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok((name, Ok(answer))) => {
                say(&format!("{name} answered in {:.1} s", start.elapsed().as_secs_f64()));
                return Ok(answer);
            }
            Ok((name, Err(err))) => {
                say(&format!("{name} does not give the answer"));
                failures.push(err);
                next = std::time::Instant::now();
            }
            Err(_) => astrot_core::stop::point(),
        }
        if left.is_empty() && failures.len() == asked {
            return Err(failures.join("; "));
        }
    }
}

/// Forgets which servers failed: the next query asks them all again.
fn take_back_servers() {
    if let Ok(mut at) = PRIMARY_FAILED_AT.lock() {
        *at = None;
    }
    if let Ok(mut failed) = MIRROR_FAILED_AT.lock() {
        *failed = [None; VIZIER_MIRRORS.len()];
    }
    SLOW_MIRRORS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Every server failed once: the next election of the mirrors takes a slow one too.
static SLOW_MIRRORS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How long the health check waits for a mirror when nothing else answers.
const SLOW_PROBE_TIMEOUT: Duration = Duration::from_secs(40);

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
    let now = std::time::Instant::now();
    if let Ok(mut at) = PRIMARY_FAILED_AT.lock() {
        *at = if ok { None } else { Some(now) };
    }
    if let Ok(mut at) = PRIMARY_OK_AT.lock() {
        *at = ok.then_some(now);
    }
}

/// When each mirror failed last (an error page, a refused or empty answer): a mirror that failed
/// is left aside for [`PRIMARY_REST`] like the server of the reference, so the frames of a sequence
/// do not ask it again one after the other.
static MIRROR_FAILED_AT: std::sync::Mutex<[Option<std::time::Instant>; VIZIER_MIRRORS.len()]> =
    std::sync::Mutex::new([None; VIZIER_MIRRORS.len()]);

/// Note that mirror `k` answered (`ok`) or failed.
fn mirror_answered(k: usize, ok: bool) {
    if let Ok(mut failed) = MIRROR_FAILED_AT.lock()
        && let Some(at) = failed.get_mut(k)
    {
        *at = if ok { None } else { Some(std::time::Instant::now()) };
    }
}

/// The indices of the mirrors that are not resting: all of them when every one failed a short
/// while ago, so a request still has somewhere to go.
fn mirrors_awake() -> Vec<usize> {
    let failed = MIRROR_FAILED_AT.lock().map(|f| *f).unwrap_or([None; VIZIER_MIRRORS.len()]);
    let awake: Vec<usize> =
        failed.iter().enumerate().filter(|(_, at)| at.is_none_or(|at| at.elapsed() >= PRIMARY_REST)).map(|(k, _)| k).collect();
    if awake.is_empty() { (0..VIZIER_MIRRORS.len()).collect() } else { awake }
}

/// The candidates that pass `probe`, fastest first: every probe runs at once on its own thread,
/// and the ones that have not answered within `timeout` are left out.
pub fn elect<F>(candidates: &[usize], probe: F, timeout: Duration) -> Vec<usize>
where
    F: Fn(usize) -> bool + Send + Sync + 'static,
{
    let probe = std::sync::Arc::new(probe);
    let (tx, rx) = std::sync::mpsc::channel();
    for &k in candidates {
        let (tx, probe) = (tx.clone(), std::sync::Arc::clone(&probe));
        let _ = std::thread::Builder::new().name("astrot-probe".into()).spawn(move || {
            let _ = tx.send((k, probe(k)));
        });
    }
    drop(tx);
    let mut deadline = std::time::Instant::now() + timeout;
    let mut order = Vec::new();
    while let Ok((k, ok)) = rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
        if ok {
            // Once one works the others have a moment more: a silent one does not hold the query.
            deadline = deadline.min(std::time::Instant::now() + Duration::from_millis(700));
            order.push(k);
        }
    }
    order
}

/// How long a health check of a catalogue server may take: a server that cannot answer a tiny
/// query in this time would make every real query wait.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

/// The tiny cone of the health checks: NOMAD, one arcminute around a dense field of the Milky Way,
/// so a working server always has stars to give.
const PROBE_COLUMNS: [(&str, &str); 2] = [("RAJ2000", "ra"), ("DEJ2000", "dec")];
const PROBE_CONE: MirrorCone<'static> =
    MirrorCone { source: "I/297/out", columns: &PROBE_COLUMNS, mag_column: "Vmag", limit: None, ra: 270.9, dec: -24.4, radius_arcmin: 1.0 };

/// The order of the mirrors for this session, chosen by [`elect`] with the tiny cone of the
/// health checks, and when it was chosen: it holds for [`PRIMARY_REST`], or until every mirror
/// in it failed.
static MIRROR_ORDER: std::sync::Mutex<Option<(std::time::Instant, Vec<usize>)>> = std::sync::Mutex::new(None);

/// The mirrors to ask, best first: the order of the session while it holds, a new election
/// otherwise. Resting mirrors are left out.
fn mirror_order() -> Vec<usize> {
    let awake = mirrors_awake();
    if let Ok(held) = MIRROR_ORDER.lock()
        && let Some((at, order)) = held.as_ref()
        && at.elapsed() < PRIMARY_REST
    {
        let order: Vec<usize> = order.iter().copied().filter(|k| awake.contains(k)).collect();
        if !order.is_empty() {
            return order;
        }
    }
    let slow = SLOW_MIRRORS.swap(false, std::sync::atomic::Ordering::Relaxed);
    let wait = if slow { SLOW_PROBE_TIMEOUT } else { PROBE_TIMEOUT };
    let order = elect(
        &awake,
        move |k| fetch(&PROBE_CONE.url(VIZIER_MIRRORS[k]), wait).is_ok_and(|body| asu_to_csv(&body, &PROBE_COLUMNS).is_some()),
        wait + Duration::from_millis(500),
    );
    if let Ok(mut held) = MIRROR_ORDER.lock() {
        *held = (!order.is_empty()).then(|| (std::time::Instant::now(), order.clone()));
    }
    order
}

/// The mirror `k` answered a real query: it goes first in the order of the session.
fn mirror_first(k: usize) {
    if let Ok(mut held) = MIRROR_ORDER.lock()
        && let Some((_, order)) = held.as_mut()
    {
        order.retain(|&m| m != k);
        order.insert(0, k);
    }
}

/// How long the hosts are given to accept a connection when they race.
pub const RACE_TIMEOUT: Duration = Duration::from_secs(3);

/// The host and port of a URL.
fn host_port(url: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split('/').next()?;
    let default = if scheme.eq_ignore_ascii_case("https") { 443 } else { 80 };
    match authority.rsplit_once(':') {
        Some((h, p)) => Some((h.to_string(), p.parse().ok()?)),
        None => Some((authority.to_string(), default)),
    }
}

/// Every URL's host asked for a connection at once; the receiver gives the index of each host
/// that accepts one, the fastest first. A host that does not answer within `timeout` never comes.
pub fn race_hosts(urls: &[&str], timeout: Duration) -> std::sync::mpsc::Receiver<usize> {
    let (tx, rx) = std::sync::mpsc::channel();
    for (k, url) in urls.iter().enumerate() {
        let Some((host, port)) = host_port(url) else { continue };
        let tx = tx.clone();
        let _ = std::thread::Builder::new().name("astrot-race".into()).spawn(move || {
            if reachable(&host, port, timeout) {
                let _ = tx.send(k);
            }
        });
    }
    rx
}

/// When the server of the reference last answered a query (a health check or a real one): within
/// [`PRIMARY_REST`] of it the server is taken as working without a new check.
static PRIMARY_OK_AT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Whether the TAP server of the reference answers a real query, not only a connection: a server
/// that accepts the connection and then serves an error page, a "too busy" status or nothing at
/// all fails here in seconds instead of making the real query wait for its whole time.
fn primary_probe() -> bool {
    let Some(nomad) = table("nomad") else { return false };
    let url = cone_url(nomad, PROBE_CONE.ra, PROBE_CONE.dec, PROBE_CONE.radius_arcmin / 60.0, None, 1);
    fetch(&url, PROBE_TIMEOUT).is_ok_and(|body| parse_csv(&body).is_ok_and(|rows| !rows.is_empty()))
}

/// Whether the TAP server of the reference cannot be used now: it failed a few minutes ago, or it
/// does not answer the health check (then it rests as after a failure). A server that answered
/// within [`PRIMARY_REST`] is not checked again.
pub fn primary_unreachable() -> bool {
    if primary_resting() {
        return true;
    }
    if PRIMARY_OK_AT.lock().ok().and_then(|at| *at).is_some_and(|at| at.elapsed() < PRIMARY_REST) {
        return false;
    }
    let ok = stoppable(primary_probe);
    primary_answered(ok);
    !ok
}

/// The cone from the mirrors, as CSV, with the name of the mirror that gave it. The mirrors are
/// asked in the order of the session ([`mirror_order`]), the next one too when one is slow: a mirror that serves an error page or
/// nothing is found by the health check and not asked; one that fails a real query rests for
/// [`PRIMARY_REST`]; the one that answers goes first for the next queries.
pub fn fetch_from_mirrors(cone: &MirrorCone, timeout: Duration) -> Result<(String, &'static str), String> {
    let order = stoppable(mirror_order);
    if order.is_empty() {
        return Err("no VizieR mirror answers a test query at the moment".to_string());
    }
    let columns: Vec<(String, String)> = cone.columns.iter().map(|(c, a)| ((*c).to_string(), (*a).to_string())).collect();
    let sources = order
        .iter()
        .map(|&k| {
            let (url, columns, mirror) = (cone.url(VIZIER_MIRRORS[k]), columns.clone(), VIZIER_MIRRORS[k]);
            Source::new(mirror, move || {
                let columns: Vec<(&str, &str)> = columns.iter().map(|(c, a)| (c.as_str(), a.as_str())).collect();
                let body = fetch(&url, timeout).inspect_err(|_| mirror_answered(k, false))?;
                // A field without stars is an answer: the mirror stays in use.
                let csv = asu_to_csv(&body, &columns).ok_or_else(|| format!("{mirror} gave no rows"))?;
                mirror_answered(k, true);
                mirror_first(k);
                Ok((csv, mirror))
            })
        })
        .collect();
    first_answer(sources, HEAD_START).inspect_err(|_| {
        if let Ok(mut held) = MIRROR_ORDER.lock() {
            // every mirror of the order failed: the next query elects again
            *held = None;
        }
    })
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
    /// `VIZIER_TAP_QUERY` of `remote_catalogues.h`, the host the reference asks.
    pub const VIZIER: &str = "http://tapvizier.u-strasbg.fr/TAPVizieR/tap/sync";
    /// `SIMBAD_TAP_QUERY`.
    pub const SIMBAD: &str = "https://simbad.u-strasbg.fr/simbad/sim-tap/sync";
    /// The SIMBAD mirrors of the CfA and of IDIA (South Africa), asked when Strasbourg does not
    /// answer.
    pub const SIMBAD_MIRRORS: [&str; 2] =
        ["https://simbad.cfa.harvard.edu/simbad/sim-tap/sync", "https://simbad.idia.ac.za/simbad/sim-tap/sync"];
    /// `GAIA_DR3_QUERY` (the reference posts asynchronously; the synchronous endpoint answers
    /// the same ADQL and is used here). It carries the gaiadr3 tables but not the sampled XP
    /// spectra; the ARI Heidelberg serves gaiadr4 alone since the fourth release (December 2026).
    pub const GAIA: &str = "https://gea.esac.esa.int/tap-server/tap/sync";
    /// The copy of Gaia DR3 of the MAST archive (STScI): the same columns, in a table without the
    /// name of the release in front.
    pub const GAIA_DR3_MIRROR: &str = "https://mast.stsci.edu/vo-tap/api/v0.1/gaiadr3/sync";
    /// The mirror of the ARI Heidelberg, with the gaiadr4 tables, asked for DR4 when the ESA
    /// archive does not answer.
    pub const GAIA_DR4_MIRROR: &str = "https://gaia.ari.uni-heidelberg.de/tap/sync";
    /// The TAP service of the GAVO data center, with the sampled XP spectra of Gaia DR3
    /// (`gdr3spec.withpos`: 41 fluxes from 400 to 800 nm).
    pub const GAIA_SPECTRA: &str = "https://dc.g-vo.org/tap/sync";
    /// The same service, asked for APASS and PPMXL when VizieR does not answer.
    pub const GAVO: &str = "https://dc.g-vo.org/tap/sync";
    /// The list of variable stars of the AAVSO.
    pub const AAVSO_VSX: &str = "https://vsx.aavso.org/index.php";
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
    pub rpmag: &'static str,
    pub pmra: &'static str,
    pub pmdec: &'static str,
    pub teff: Option<&'static str>,
    pub name_col: Option<&'static str>,
}

/// The Julian dates of J2000.0, J2016.0 (Gaia DR3) and J2017.5 (Gaia DR4), the epochs of the
/// catalogue positions.
pub const J2000: f64 = 2_451_545.0;
pub const J2016: f64 = 2_457_389.0;
pub const J2017_5: f64 = 2_457_936.875;

impl Table {
    /// `catalog_epoch`: the epoch of the positions of the table. The Gaia archive (`ra`,
    /// `dec`) and the `RA_ICRS`/`DE_ICRS` columns of the VizieR Gaia tables give them at J2016.0,
    /// the `RAJ2000`/`DEJ2000` columns at J2000.0.
    pub fn epoch_jd(&self) -> f64 {
        if self.code.starts_with("gaiadr4.") {
            J2017_5
        } else if matches!(self.ra, "ra" | "RA_ICRS") {
            J2016
        } else {
            J2000
        }
    }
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
        rpmag: "phot_rp_mean_mag",
        pmra: "pmra",
        pmdec: "pmdec",
        teff: Some("teff_gspphot"),
        name_col: None,
    },
    // Gaia DR4 (December 2026) of the ESA archive: more stars and better motions, positions at
    // J2017.5. Asked for by its name; the default stays DR3, the release of the
    // reference, whose sampled XP spectra the spectrophotometric tools need.
    Table {
        name: "gaiadr4",
        code: "gaiadr4.gaia_source",
        server: server::GAIA,
        ra: "ra",
        dec: "dec",
        mag: "phot_g_mean_mag",
        bmag: "phot_bp_mean_mag",
        rpmag: "phot_rp_mean_mag",
        pmra: "pmra",
        pmdec: "pmdec",
        teff: Some("teff"),
        name_col: None,
    },
    Table {
        name: "gaiadr3",
        code: "\"I/355/gaiadr3\"",
        server: server::VIZIER,
        // The columns of the engine's `CAT_GAIADR3` (remote_catalogues.c): the positions at J2000.
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "Gmag",
        bmag: "BPmag",
        rpmag: "RPmag",
        pmra: "pmRA",
        pmdec: "pmDE",
        teff: Some("Teff"),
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
        rpmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: None,
    },
    // the Sloan r' magnitudes of the same catalogue
    Table {
        name: "apass_r",
        code: "\"II/336/apass9\"",
        server: server::VIZIER,
        ra: "RAJ2000",
        dec: "DEJ2000",
        mag: "r_mag",
        bmag: "Bmag",
        rpmag: "",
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
        rpmag: "",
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
        rpmag: "",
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
        rpmag: "",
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
        rpmag: "",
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
        rpmag: "",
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
        rpmag: "",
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
        rpmag: "",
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
        rpmag: "",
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
        rpmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: Some("PGC"),
    },
    // the magnitudes of SIMBAD, B and V, then R
    Table {
        name: "simbad_bv",
        // `Simbad.query_region` with the fluxes: every object of the region, with or without them
        code: "basic+LEFT+JOIN+allfluxes+ON+oidref=oid",
        server: server::SIMBAD,
        ra: "ra",
        dec: "dec",
        mag: "V",
        bmag: "B",
        rpmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        // the spectral type rides in the name of the row
        name_col: Some("sp_type"),
    },
    Table {
        name: "simbad_r",
        code: "basic+LEFT+JOIN+allfluxes+ON+oidref=oid",
        server: server::SIMBAD,
        ra: "ra",
        dec: "dec",
        mag: "R",
        bmag: "",
        rpmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: None,
    },
    Table {
        name: "simbad",
        code: "basic",
        server: server::SIMBAD,
        ra: "ra",
        dec: "dec",
        mag: "V",
        bmag: "B",
        rpmag: "",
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
/// optional magnitude limit. The reference asks for the whole cone: the row cap `_max` is applied
/// by [`cone_search`] to the answer.
pub fn cone_url(t: &Table, ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>, _max: usize) -> String {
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
    push(t.rpmag, "rpmag");
    push(t.pmra, "pmra");
    push(t.pmdec, "pmdec");
    if let Some(teff) = t.teff {
        push(teff, "teff");
    }
    if let Some(name) = t.name_col {
        push(name, "name");
    }
    // `catalog_conesearch_get_url`: `CONTAINS(POINT(...),CIRCLE(...))=1` with the formats
    // `%08.4f` (RA), `%+08.4f` (Dec), `%3.2f` (radius, degrees) and `+AND+(mag<=%3.1f)`. The sign
    // of the declination is escaped: a bare `+` in a query string is read as a space.
    let dec_text = format!("{:+08.4}", dec).replace('+', "%2B");
    let mut url = format!(
        "{}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=SELECT+{}+FROM+{}+WHERE+CONTAINS(POINT('ICRS',{},{}),CIRCLE('ICRS',{:08.4},{},{:3.2}))=1",
        t.server,
        columns.join(","),
        t.code,
        t.ra,
        t.dec,
        ra,
        dec_text,
        radius_deg.max(0.0)
    );
    if let Some(mag) = limit_mag.filter(|m| m.is_finite() && *m > 0.0).filter(|_| !t.mag.is_empty()) {
        url.push_str(&format!("+AND+({}<={:3.1})", t.mag, mag));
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
    pub rpmag: Option<f64>,
    pub pmra: Option<f64>,
    pub pmdec: Option<f64>,
    pub teff: Option<f64>,
}

impl Row {
    /// `catalog_project_with_WCS` with `use_proper_motion`: the position in degrees moved
    /// by the proper motion (mas/yr, `pmra` already multiplied by cos(dec)) over `years` Julian
    /// years. A motion the row does not have counts as zero, as in the reference.
    pub fn moved(&self, years: f64) -> (f64, f64) {
        // Without a time span nothing moves (and a star at a pole is not divided by cos(dec)).
        if years.abs() < f64::EPSILON {
            return (self.ra, self.dec);
        }
        let cos_dec = self.dec.to_radians().cos();
        let ra = self.ra + self.pmra.unwrap_or(0.0) / cos_dec * years * 2.77777778e-7;
        let dec = self.dec + self.pmdec.unwrap_or(0.0) * years * 2.77777778e-7;
        (ra, dec)
    }
}

/// The rows of a table at the epoch `from_jd`, moved by their proper motion to `to_jd`.
pub fn to_epoch(mut rows: Vec<Row>, from_jd: f64, to_jd: f64) -> Vec<Row> {
    let years = (to_jd - from_jd) / 365.25;
    for row in &mut rows {
        (row.ra, row.dec) = row.moved(years);
    }
    rows
}

/// The fields of a CSV line: a field in double quotes may hold commas, and two double quotes
/// inside it stand for one.
fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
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
        let owned = split_csv(line);
        let fields: Vec<&str> = owned.iter().map(|f| f.trim()).collect();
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
            rpmag: number("rpmag"),
            pmra: number("pmra"),
            pmdec: number("pmdec"),
            teff: number("teff"),
        });
    }
    Ok(rows)
}

/// Download a URL to a local file, streaming it in fixed chunks with a size cap (used by the
/// the reference ModelDownloader/AstapDownloader ports: the model archives are several hundred
/// megabytes and do not belong in memory). `progress` gets (bytes written, total or None).
pub fn download_to_file(
    url: &str,
    dest: &std::path::Path,
    timeout: Duration,
    max_bytes: u64,
    progress: impl FnMut(u64, Option<u64>) + Send + 'static,
) -> Result<u64, String> {
    // a server that goes silent in the middle of the file does not hold a stop
    let (url, dest) = (url.to_string(), dest.to_path_buf());
    stoppable(move || download_here(&url, &dest, timeout, max_bytes, progress))
}

fn download_here(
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
            .timeout_connect(timeout.min(Duration::from_secs(30)))
            // A server that sends nothing for a while is given up; a slow one has the whole time.
            .timeout_read(timeout.min(Duration::from_secs(60)))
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
        let start = std::time::Instant::now();
        loop {
            if start.elapsed() > timeout {
                return Err(format!("the download was interrupted: it took more than {} minutes", timeout.as_secs().div_ceil(60)));
            }
            let n = std::io::Read::read(&mut reader, &mut buf).map_err(|e| format!("the download was interrupted: {e}"))?;
            if n == 0 {
                break;
            }
            if nobody_waits() || astrot_core::stop::token().requested() {
                return Err("stopped".to_string());
            }
            written += n as u64;
            if written > max_bytes {
                return Err(format!("the download exceeded the {max_bytes} byte cap"));
            }
            std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| format!("cannot write {}: {e}", partial.display()))?;
            progress(written, total);
        }
        if total.is_some_and(|bytes| bytes != written) {
            return Err(format!("the download was interrupted: {written} bytes of {}", total.unwrap_or(0)));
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

/// The size a server announces for a file, without downloading it.
pub fn content_length(url: &str, timeout: Duration) -> Option<u64> {
    if std::env::var_os("ASTROT_NO_NETWORK").is_some() {
        return None;
    }
    let agent = ureq::AgentBuilder::new().timeout(timeout).user_agent(concat!("AstroT/", env!("CARGO_PKG_VERSION"))).build();
    agent.head(url).call().ok()?.header("Content-Length")?.parse().ok()
}

/// The first readable line of the body of an error answer. A web page has none: its first lines are
/// style sheets and markup, and the status code already says what happened.
fn error_excerpt(body: &str) -> String {
    if body.to_ascii_lowercase().contains("<html") {
        return String::new();
    }
    let line = body.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('<'));
    line.unwrap_or("").chars().take(200).collect()
}

/// What went wrong with a request, in words the log can show: a server that answered with an
/// error status is not a server that cannot be reached.
fn describe_error(url: &str, err: ureq::Error) -> String {
    let host = url.split("://").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or(url);
    match err {
        ureq::Error::Status(code, response) => {
            let first = error_excerpt(&response.into_string().unwrap_or_default());
            if first.is_empty() {
                format!("{host} answered with the error {code}")
            } else {
                format!("{host} answered with the error {code}: {first}")
            }
        }
        ureq::Error::Transport(t) => match t.kind() {
            ureq::ErrorKind::Dns => format!("the name of {host} cannot be resolved (no network, or the DNS does not answer)"),
            ureq::ErrorKind::ConnectionFailed => format!("{host} cannot be reached at the moment"),
            ureq::ErrorKind::Io => format!("the connection to {host} was interrupted: {t}"),
            _ => format!("the request to {host} failed: {t}"),
        },
    }
}

/// The longest answer of a catalogue, about 600,000 stars.
const LONGEST_ANSWER: u64 = 64 << 20;

/// Fetch a URL. The timeout is a connect and read timeout; the user agent names AstroT and the
/// catalogue interfaces it speaks, as the reference identifies itself.
pub fn fetch(url: &str, timeout: Duration) -> Result<String, String> {
    let url = url.to_string();
    stoppable(move || fetch_here(&url, timeout))
}

fn fetch_here(url: &str, timeout: Duration) -> Result<String, String> {
    if std::env::var_os("ASTROT_NO_NETWORK").is_some() {
        return Err("network disabled (ASTROT_NO_NETWORK is set)".to_string());
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(timeout)
        // A host that does not accept the connection fails fast, so the mirrors get their turn.
        .timeout_connect(timeout.min(Duration::from_secs(8)))
        .user_agent(concat!("AstroT/", env!("CARGO_PKG_VERSION"), " (catalog TAP client)"))
        .build();
    let response = agent.get(url).call().map_err(|err| describe_error(url, err))?;
    let mut bytes = Vec::new();
    let mut reader = response.into_reader().take(LONGEST_ANSWER + 1);
    let mut part = [0u8; 16 * 1024];
    loop {
        // Another server was quicker, or the work was stopped: the connection closes here.
        if nobody_waits() {
            return Err("another server answered first".to_string());
        }
        match reader.read(&mut part) {
            Ok(0) => break,
            Ok(n) => bytes.extend_from_slice(&part[..n]),
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(err) => return Err(format!("the answer could not be read: {err}")),
        }
    }
    let body = String::from_utf8(bytes).map_err(|err| format!("the answer could not be read: {err}"))?;
    // A table cut in the middle would pass for a whole one.
    if body.len() as u64 > LONGEST_ANSWER {
        return Err(format!("the answer is longer than {} MB: ask for a smaller field or for brighter stars", LONGEST_ANSWER >> 20));
    }
    // a table asked as CSV that comes back as a page or a VOTable is the error of the service
    // (a maintenance page, a redirection, a DALI error), not an empty table
    let csv = url.contains("FORMAT=csv") || url.contains("?format=csv");
    if csv && body.trim_start().starts_with('<') {
        let text: String = body.split(['<', '>']).skip(1).step_by(2).collect::<Vec<_>>().join(" ");
        let hint = text.split_whitespace().take(16).collect::<Vec<_>>().join(" ");
        return Err(format!("the server answered a page instead of a table ({hint})"));
    }
    // a table without stars still has the line with the names of its columns
    if csv && body.trim().is_empty() {
        return Err("the server answered a page instead of a table (empty)".to_string());
    }
    Ok(body)
}

/// Query a table around a position and parse the answer.
pub fn cone_search(t: &Table, ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>, max: usize) -> Result<Vec<Row>, String> {
    patiently(|| cone_search_with(t, ra, dec, radius_deg, limit_mag, max, false))
}

/// The cone search with the radius written in full instead of the two decimals of the engine
/// (the queries of the tools that send the radius as they compute it).
pub fn cone_search_exact(t: &Table, ra: f64, dec: f64, radius_deg: f64, max: usize) -> Result<Vec<Row>, String> {
    patiently(|| cone_search_with(t, ra, dec, radius_deg, None, max, true))
}

/// Cuts the rows to `max`, the brightest: the servers answer in no order. The rows without a
/// magnitude go first, and an answer that fits stays as it came.
fn keep_brightest(rows: &mut Vec<Row>, max: usize) {
    if rows.len() > max {
        let mag = |r: &Row| r.mag.filter(|m| m.is_finite()).unwrap_or(f64::INFINITY);
        rows.sort_by(|a, b| mag(a).total_cmp(&mag(b)));
        rows.truncate(max);
    }
}

fn cone_search_with(
    t: &Table,
    ra: f64,
    dec: f64,
    radius_deg: f64,
    limit_mag: Option<f64>,
    max: usize,
    exact: bool,
) -> Result<Vec<Row>, String> {
    if !(ra.is_finite() && dec.is_finite() && radius_deg.is_finite()) || radius_deg <= 0.0 {
        return Err("the cone search needs a finite position and a positive radius".into());
    }
    // Another catalogue, or another release, is asked only when nobody gives the one wanted.
    let mut rows = match first_answer(cone_sources(*t, ra, dec, radius_deg, limit_mag, exact), HEAD_START) {
        Ok(rows) => rows,
        Err(err) if t.server == server::VIZIER && std::env::var_os("ASTROT_NO_NETWORK").is_none() => {
            let others = stand_ins(t, ra, dec, radius_deg, limit_mag);
            if others.is_empty() {
                return Err(err);
            }
            first_answer(others, HEAD_START).map_err(|second| format!("{err}; {second}"))?
        }
        Err(err) => return Err(err),
    };
    keep_brightest(&mut rows, max.max(1));
    Ok(rows)
}

/// The same query of the Gaia archive on the mirror that holds its release.
pub fn gaia_mirror(url: &str) -> String {
    if url.contains("gaiadr4.") {
        url.replacen(server::GAIA, server::GAIA_DR4_MIRROR, 1)
    } else {
        wide_circle(&url.replacen(server::GAIA, server::GAIA_DR3_MIRROR, 1).replace("gaiadr3.gaia_source", "gaia_source"))
    }
}

/// The MAST refuses a circle of more than one degree: a wider one is asked as the box around it and
/// the distance from its centre, which give the same stars.
fn wide_circle(url: &str) -> String {
    const START: &str = "CONTAINS(POINT('ICRS',ra,dec),CIRCLE('ICRS',";
    const END: &str = "))=1";
    let parts = url.split_once(START).and_then(|(head, rest)| rest.split_once(END).map(|(circle, tail)| (head, circle, tail)));
    let Some((head, circle, tail)) = parts else { return url.to_string() };
    let numbers: Vec<f64> = circle.replace("%2B", "+").split(',').filter_map(|v| v.trim().parse().ok()).collect();
    let [ra, dec, radius] = numbers[..] else { return url.to_string() };
    if radius <= 1.0 {
        return url.to_string();
    }
    let (south, north) = (dec - radius, dec + radius);
    let mut clause = format!("(dec>={south:.6})+AND+(dec<={north:.6})");
    // A circle with a pole in it holds every right ascension.
    if south > -90.0 && north < 90.0 {
        let half = (radius.to_radians().sin() / dec.to_radians().cos()).clamp(-1.0, 1.0).asin().to_degrees();
        let (west, east) = ((ra - half).rem_euclid(360.0), (ra + half).rem_euclid(360.0));
        let joined = if west <= east { "AND" } else { "OR" };
        clause.push_str(&format!("+AND+((ra>={west:.6})+{joined}+(ra<={east:.6}))"));
    }
    clause.push_str(&format!(
        "+AND+(SIN(RADIANS(dec))*SIN(RADIANS({dec:.6}))%2BCOS(RADIANS(dec))*COS(RADIANS({dec:.6}))*COS(RADIANS(ra-({ra:.6})))>=COS(RADIANS({radius:.6})))"
    ));
    format!("{head}{clause}{tail}")
}

/// The stars of Gaia DR3 in a cone, as the CSV of a TAP answer, from the archive of the ESA or its
/// mirror: what a plate solve needs when the servers of its own catalogue are silent.
pub fn gaia_stars(ra: f64, dec: f64, radius_deg: f64, limit_mag: f64) -> Result<String, String> {
    let gaia = table("gaia").ok_or_else(|| "no Gaia table".to_string())?;
    let url = cone_url(gaia, ra, dec, radius_deg, Some(limit_mag), 0);
    let ask = |url: String| Source::new(&url.clone(), move || fetch(&url, Duration::from_secs(120)));
    let body = first_answer(vec![ask(url.clone()), ask(gaia_mirror(&url))], HEAD_START)?;
    say(INSTEAD_GAIA);
    Ok(body)
}

/// What the log says when the stars come from another catalogue.
const INSTEAD_GAIA: &str = "The catalog cannot be reached: the stars come from Gaia DR3";
const INSTEAD_APASS: &str = "The catalog cannot be reached: the stars come from APASS DR10";
const INSTEAD_VSX: &str = "The catalog cannot be reached: the stars come from the VSX of the AAVSO";

/// The tables of the GAVO data centre that stand in for those of VizieR: the same catalogue, or one
/// with the same magnitudes, and then what the log says of it.
fn gavo_table(name: &str) -> Option<(Table, Option<&'static str>)> {
    let apass = Table {
        name: "apass",
        code: "apass.dr10",
        server: server::GAVO,
        ra: "ra",
        dec: "dec",
        mag: "mag_v",
        bmag: "mag_b",
        rpmag: "",
        pmra: "",
        pmdec: "",
        teff: None,
        name_col: None,
    };
    match name {
        "apass" => Some((apass, None)),
        "apass_r" => Some((Table { mag: "mag_r", ..apass }, None)),
        "nomad" | "tycho2" => Some((apass, Some(INSTEAD_APASS))),
        // its motions are in degrees per year
        "ppmxl" => Some((
            Table {
                code: "ppmxl.main",
                ra: "raj2000",
                dec: "dej2000",
                mag: "jmag",
                bmag: "",
                pmra: "pmra*3600000",
                pmdec: "pmde*3600000",
                ..apass
            },
            None,
        )),
        _ => None,
    }
}

/// The variable stars of a cone from the AAVSO, which keeps the VSX.
fn vsx_rows(ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>) -> Result<Vec<Row>, String> {
    let mut url = format!("{}?view=api.list&format=json&ra={ra:.6}&dec={dec:.6}&radius={radius_deg:.4}", server::AAVSO_VSX);
    if let Some(mag) = limit_mag.filter(|m| m.is_finite()) {
        url.push_str(&format!("&tomag={mag:.1}"));
    }
    parse_vsx(&fetch(&url, Duration::from_secs(60))?)
}

fn parse_vsx(text: &str) -> Result<Vec<Row>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("the answer could not be read: {e}"))?;
    let objects = json.get("VSXObjects").ok_or_else(|| "the answer holds no list of stars".to_string())?;
    let list = match objects.get("VSXObject") {
        Some(serde_json::Value::Array(list)) => list.clone(),
        Some(one @ serde_json::Value::Object(_)) => vec![one.clone()],
        _ => Vec::new(),
    };
    let number = |star: &serde_json::Value, key: &str| -> Option<f64> {
        // `12.2 B`, `<15.3`, or a plain number
        let text = star.get(key)?.as_str()?.trim_start_matches(['<', '>', '(']).split([' ', ')']).next()?.to_string();
        text.parse().ok()
    };
    Ok(list
        .iter()
        .filter_map(|star| {
            Some(Row {
                name: star.get("Name").and_then(|n| n.as_str()).unwrap_or_default().to_string(),
                ra: number(star, "RA2000")?,
                dec: number(star, "Declination2000")?,
                mag: number(star, "MaxMag"),
                bmag: None,
                rpmag: None,
                pmra: None,
                pmdec: None,
                teff: None,
            })
        })
        .collect())
}

/// The servers of VizieR that hold table `t`: its own, then the mirrors.
fn vizier_sources(t: Table, url: String, ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>) -> Vec<Source<Vec<Row>>> {
    let mut sources = Vec::new();
    if !primary_resting() {
        sources.push(Source::new(server::VIZIER, move || {
            let answer = fetch(&url, Duration::from_secs(60));
            primary_answered(answer.is_ok());
            answer.and_then(|body| parse_csv(&body))
        }));
    }
    sources.push(Source { name: "VizieR".to_string(), ask: Box::new(move || mirror_rows(&t, ra, dec, radius_deg, limit_mag)) });
    sources
}

/// The servers that hold table `t` of VizieR outside VizieR.
fn stand_ins(t: &Table, ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>) -> Vec<Source<Vec<Row>>> {
    let ask = |t: Table, url: String, to: f64, note: Option<&'static str>| {
        Source::new(&url.clone(), move || {
            let rows = parse_csv(&fetch(&url, Duration::from_secs(60))?)?;
            if let Some(note) = note {
                say(note);
            }
            Ok(to_epoch(rows, t.epoch_jd(), to))
        })
    };
    if t.name == "gaiadr3"
        && let Some(gaia) = table("gaia")
    {
        let url = cone_url(gaia, ra, dec, radius_deg, limit_mag, 0);
        return vec![ask(*gaia, url.clone(), t.epoch_jd(), None), ask(*gaia, gaia_mirror(&url), t.epoch_jd(), None)];
    }
    if matches!(t.name, "vsx" | "gcvs") {
        let other = t.name == "gcvs";
        return vec![Source::new(server::AAVSO_VSX, move || {
            let rows = vsx_rows(ra, dec, radius_deg, limit_mag)?;
            if other {
                say(INSTEAD_VSX);
            }
            Ok(rows)
        })];
    }
    gavo_table(t.name)
        .map(|(twin, note)| {
            // APASS has no motions, so the epoch of its positions does not matter
            let url = format!("{}&MAXREC=1000000", cone_url(&twin, ra, dec, radius_deg, limit_mag, 0));
            ask(twin, url, twin.epoch_jd(), note)
        })
        .into_iter()
        .collect()
}

/// The servers that hold table `t`, in the order they are asked.
fn cone_sources(t: Table, ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>, exact: bool) -> Vec<Source<Vec<Row>>> {
    let mut url = cone_url(&t, ra, dec, radius_deg, limit_mag, 0);
    if exact {
        // the circle of the caller, to the last digit
        let at = url.find("CIRCLE('ICRS',").unwrap_or(url.len());
        let end = url[at..].find("))=1").map_or(url.len(), |k| at + k);
        let dec_text = format!("{dec:.12}").replace('+', "%2B");
        url.replace_range(at..end, &format!("CIRCLE('ICRS',{ra:.12},{dec_text},{radius_deg:.12}"));
    }
    let tap = |url: String| Source::new(&url.clone(), move || fetch(&url, Duration::from_secs(60)).and_then(|body| parse_csv(&body)));
    let mut sources = Vec::new();
    match t.server {
        server::VIZIER => {
            sources.extend(vizier_sources(t, url, ra, dec, radius_deg, limit_mag));
        }
        // SIMBAD: the mirrors carry the same TAP service.
        server::SIMBAD => {
            let mirrors = server::SIMBAD_MIRRORS.map(|m| url.replacen(server::SIMBAD, m, 1));
            sources.push(tap(url));
            sources.extend(mirrors.map(tap));
        }
        // Gaia DR3 of the ESA archive: the same table is at the MAST, and the same release is table
        // I/355 of VizieR, on its own TAP server and on the mirrors. DR4 is asked to the mirror of Heidelberg first. Then DR3 of
        // VizieR, whose positions are at J2000: the rows are moved to the epoch of the table asked,
        // as the callers propagate them from that epoch.
        server::GAIA => {
            let second = gaia_mirror(&url);
            sources.extend([tap(url), tap(second)]);
            if let Some(vizier) = table("gaiadr3") {
                let (from, to) = (vizier.epoch_jd(), t.epoch_jd());
                let url = cone_url(vizier, ra, dec, radius_deg, limit_mag, 0);
                sources.extend(
                    vizier_sources(*vizier, url, ra, dec, radius_deg, limit_mag)
                        .into_iter()
                        .map(|s| Source { name: s.name, ask: Box::new(move || (s.ask)().map(|rows| to_epoch(rows, from, to))) }),
                );
            }
        }
        _ => sources.push(tap(url)),
    }
    sources
}

/// The cone from the mirrors of VizieR. They carry the same tables under the same names, but for the
/// Sloan magnitudes: the TAP server writes the prime of r' as an underscore.
fn mirror_rows(t: &Table, ra: f64, dec: f64, radius_deg: f64, limit_mag: Option<f64>) -> Result<Vec<Row>, String> {
    let asu = |name: &'static str| if name == "r_mag" { "r'mag" } else { name };
    let mut columns: Vec<(&str, &str)> =
        vec![(t.ra, "ra"), (t.dec, "dec"), (asu(t.mag), "mag"), (t.bmag, "bmag"), (t.rpmag, "rpmag"), (t.pmra, "pmra"), (t.pmdec, "pmdec")];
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
        mag_column: asu(t.mag),
        limit: limit_mag.filter(|m| m.is_finite() && !t.mag.is_empty()),
        ra,
        dec,
        radius_arcmin: radius_deg * 60.0,
    };
    let (csv, _) = fetch_from_mirrors(&cone, Duration::from_secs(60))?;
    parse_csv(&csv)
}

/// The CDS name resolver the engine asks for the coordinates of an object (`CDSSESAME`).
pub const SESAME: &str = "https://cds.unistra.fr/cgi-bin/nph-sesame";

/// The name resolvers, in the order they are asked: the two of the engine (`CDSSESAME`, then
/// `VIZIERSESAME` at the CfA), then the one of `SimbadSearcher` (`cdsweb.u-strasbg.fr`) and the
/// mirror of IDIA (South Africa).
pub const SESAME_SERVERS: [&str; 4] = [
    SESAME,
    "https://vizier.cfa.harvard.edu/viz-bin/nph-sesame",
    "https://cdsweb.u-strasbg.fr/cgi-bin/nph-sesame",
    "https://vizier.idia.ac.za/viz-bin/nph-sesame",
];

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
/// astrometry dialog of the engine does.
pub fn sesame(name: &str) -> Result<(f64, f64), String> {
    let name = &astrot_core::names::object(name);
    if name.is_empty() {
        return Err("no object name".into());
    }
    patiently(|| sesame_once(name))
}

fn sesame_once(name: &str) -> Result<(f64, f64), String> {
    // A resolver that did not answer is left aside for [`PRIMARY_REST`], as the catalogue server
    // is: the next lookups go to the one that answers without waiting again.
    static FAILED_AT: std::sync::Mutex<[Option<std::time::Instant>; SESAME_SERVERS.len()]> =
        std::sync::Mutex::new([None; SESAME_SERVERS.len()]);
    let resting = |k: usize| FAILED_AT.lock().ok().and_then(|f| f[k]).is_some_and(|at| at.elapsed() < PRIMARY_REST);
    let mark = |k: usize, failed: bool| {
        if let Ok(mut f) = FAILED_AT.lock() {
            f[k] = failed.then(std::time::Instant::now);
        }
    };
    // The resolvers race for a connection: the ones that accept it within a moment of the first
    // are asked in the order of preference (the engine's, then the reference's), the others after them.
    let rx = race_hosts(&SESAME_SERVERS, RACE_TIMEOUT);
    let mut up: Vec<usize> = Vec::new();
    if let Ok(first) = rx.recv_timeout(RACE_TIMEOUT) {
        up.push(first);
        while let Ok(k) = rx.recv_timeout(Duration::from_millis(250)) {
            up.push(k);
        }
    }
    up.sort_unstable();
    let order: Vec<usize> = up
        .iter()
        .copied()
        .filter(|k| !resting(*k))
        .chain((0..SESAME_SERVERS.len()).filter(|k| !up.contains(k) && !resting(*k)))
        .chain((0..SESAME_SERVERS.len()).filter(|k| resting(*k)))
        .collect();
    let mut failures = Vec::new();
    for k in order {
        match fetch(&format!("{}/-oI/A?{}", SESAME_SERVERS[k], uri_escape(name)), Duration::from_secs(30)) {
            // A resolver that answers settles it: found, or not known to it.
            Ok(body) => {
                mark(k, false);
                return parse_sesame(&body).ok_or_else(|| format!("{name} was not found"));
            }
            Err(err) => {
                mark(k, true);
                failures.push(err);
            }
        }
    }
    Err(failures.join("; "))
}

/// Write rows as the CSV of `catquery` and the PCC cache: the catalogue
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

/// An object returned by SIMBAD (`sim-id?output.format=ASCII`).
#[derive(Debug, Clone, PartialEq)]
pub struct SimbadObject {
    pub name: String,
    pub ra: f64,
    pub dec: f64,
    pub mag: Option<f64>,
    pub bmag: Option<f64>,
    pub pmra: Option<f64>,
    pub pmdec: Option<f64>,
}

fn parse_hms_str(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() != 3 {
        return text.trim().parse::<f64>().ok();
    }
    let h = parts[0].trim().parse::<f64>().ok()?;
    let m = parts[1].trim().parse::<f64>().ok()?;
    let s = parts[2].trim().parse::<f64>().ok()?;
    Some((h + m / 60.0 + s / 3600.0) * 15.0)
}

fn parse_dms_str(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() != 3 {
        return trimmed.parse::<f64>().ok();
    }
    let sign = if trimmed.starts_with('-') { -1.0 } else { 1.0 };
    let d = parts[0].trim().trim_start_matches(['+', '-']).parse::<f64>().ok()?;
    let m = parts[1].trim().parse::<f64>().ok()?;
    let s = parts[2].trim().parse::<f64>().ok()?;
    Some(sign * (d + m / 60.0 + s / 3600.0))
}

/// Parse the ASCII response of SIMBAD `/simbad/sim-id?output.format=ASCII&Ident=...`.
pub fn parse_simbad_ascii(text: &str, query: &str) -> Result<SimbadObject, String> {
    if text.lines().count() <= 2
        || text.contains("No known catalog")
        || text.contains("incorrect id")
        || text.starts_with("!!")
        || text.contains("No astronomical object found")
    {
        let hint = text.lines().map(str::trim).filter(|l| !l.is_empty()).take(3).collect::<Vec<_>>().join("; ");
        return Err(if hint.is_empty() { format!("SIMBAD found no object for {query}") } else { hint });
    }
    let mut name: Option<String> = None;
    let mut coords: Option<(f64, f64)> = None;
    let mut vmag: Option<f64> = None;
    let mut bmag: Option<f64> = None;
    let mut pmra: Option<f64> = None;
    let mut pmdec: Option<f64> = None;

    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Object ") {
            if let Some((left, _)) = rest.split_once(" ---") {
                let id = left.trim();
                if !id.is_empty() {
                    name = Some(id.to_string());
                }
            }
        } else if l.starts_with("Coordinates(ICRS") {
            if let Some((_, rest)) = l.split_once(':') {
                let fields: Vec<&str> = rest.split_whitespace().collect();
                // HH MM SS.sss [+-]DD MM SS.sss
                if fields.len() >= 6
                    && let (Ok(h), Ok(rm), Ok(rs), Ok(d), Ok(dm), Ok(ds)) = (
                        fields[0].parse::<f64>(),
                        fields[1].parse::<f64>(),
                        fields[2].parse::<f64>(),
                        fields[3].trim_start_matches(['+', '-']).parse::<f64>(),
                        fields[4].parse::<f64>(),
                        fields[5].parse::<f64>(),
                    )
                {
                    let ra = (h + rm / 60.0 + rs / 3600.0) * 15.0;
                    let sign = if fields[3].starts_with('-') { -1.0 } else { 1.0 };
                    let dec = sign * (d + dm / 60.0 + ds / 3600.0);
                    if ra.is_finite() && dec.is_finite() {
                        coords = Some((ra, dec));
                    }
                }
            }
        } else if l.starts_with("Flux B") {
            if let Some((_, rest)) = l.split_once(':')
                && let Some(tok) = rest.split_whitespace().next()
                && !tok.starts_with('~')
                && let Ok(v) = tok.parse::<f64>()
            {
                bmag = Some(v);
            }
        } else if l.starts_with("Flux V") {
            if let Some((_, rest)) = l.split_once(':')
                && let Some(tok) = rest.split_whitespace().next()
                && !tok.starts_with('~')
                && let Ok(v) = tok.parse::<f64>()
            {
                vmag = Some(v);
            }
        } else if l.starts_with("Proper motions")
            && let Some((_, rest)) = l.split_once(':')
        {
            let fields: Vec<&str> = rest.split_whitespace().collect();
            if fields.len() >= 2
                && !fields[0].starts_with('~')
                && let (Ok(pr), Ok(pd)) = (fields[0].parse::<f64>(), fields[1].parse::<f64>())
            {
                pmra = Some(pr);
                pmdec = Some(pd);
            }
        }
    }

    let (ra, dec) = coords.ok_or_else(|| format!("SIMBAD returned no ICRS coordinates for {query}"))?;
    Ok(SimbadObject { name: name.unwrap_or_else(|| query.to_string()), ra, dec, mag: vmag, bmag, pmra, pmdec })
}

/// Query SIMBAD for a single object by identifier (the CDS, then its mirrors).
pub fn simbad_lookup(name: &str) -> Result<SimbadObject, String> {
    let query = &astrot_core::names::object(name);
    if query.is_empty() {
        return Err("empty object identifier".into());
    }
    let path = format!("/simbad/sim-id?output.format=ASCII&Ident={}", uri_escape(query));
    let servers = [server::SIMBAD, server::SIMBAD_MIRRORS[0], server::SIMBAD_MIRRORS[1]];
    let urls = servers.map(|s| s.replace("/simbad/sim-tap/sync", &path));
    let body = patiently(|| first_answer(urls.iter().map(|url| page(url, 30)).collect(), HEAD_START))?;
    parse_simbad_ascii(&body, query)
}

/// A page asked as it is.
fn page(url: &str, seconds: u64) -> Source<String> {
    let asked = url.to_string();
    Source::new(url, move || fetch(&asked, Duration::from_secs(seconds)))
}

/// Ephemeris of a Solar System object returned by IMCCE Miriade (`ephemcc.php`).
#[derive(Debug, Clone, PartialEq)]
pub struct SsoEphemeris {
    pub name: String,
    pub kind: String,
    pub ra: f64,
    pub dec: f64,
    pub mag: Option<f64>,
}

/// Parse IMCCE Miriade CSV response (`-tcoor=5 -mime=text/csv`).
pub fn parse_miriade_ephemcc(text: &str) -> Result<SsoEphemeris, String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() || !lines[0].starts_with("# Flag: 1") {
        let hint = lines.iter().take(3).copied().collect::<Vec<_>>().join("; ");
        return Err(if hint.is_empty() { "empty IMCCE Miriade response".into() } else { hint });
    }
    let header_line = lines.get(2).copied().unwrap_or("");
    let (kind, objname) = if let Some(after_hash) = header_line.strip_prefix('#') {
        let before_pipe = after_hash.split('|').next().unwrap_or(after_hash);
        if let Some((k, n)) = before_pipe.split_once(':') {
            (k.trim().to_string(), n.trim().to_string())
        } else {
            return Err(format!("Unsupported object type in response: {header_line}"));
        }
    } else {
        return Err(format!("Unsupported object type in response: {header_line}"));
    };
    let data_line = lines.get(4).copied().ok_or_else(|| "missing ephemeris row in IMCCE response".to_string())?;
    let fields: Vec<&str> = data_line.split(',').map(str::trim).collect();
    let (ra_str, dec_str, mag_str) = match fields.len() {
        16 => (fields[2], fields[3], fields[9]),
        11 => (fields[1], fields[2], fields[5]),
        _ => return Err(format!("Could not parse the server response: {data_line}")),
    };
    let ra = parse_hms_str(ra_str).filter(|v| v.is_finite()).ok_or_else(|| format!("bad RA in Miriade response: {ra_str}"))?;
    let dec = parse_dms_str(dec_str).filter(|v| v.is_finite()).ok_or_else(|| format!("bad Dec in Miriade response: {dec_str}"))?;
    let mag = mag_str.parse::<f64>().ok().filter(|v| v.is_finite());
    Ok(SsoEphemeris { name: objname, kind, ra, dec, mag })
}

/// Query IMCCE Miriade for a Solar System object ephemeris at `date_obs` (ISO `DATE-OBS`).
pub fn miriade_lookup(prefix: &str, name: &str, date_obs: &str, observer: Option<(f64, f64, f64)>) -> Result<SsoEphemeris, String> {
    let obs = match observer {
        Some((lon, lat, elev)) => format!("{lon:.6},{lat:.6},{elev:.1}"),
        None => "@500".to_string(),
    };
    let url = format!(
        "https://ssp.imcce.fr/webservices/miriade/api/ephemcc.php?-tcoor=5&-mime=text/csv&-output=--jd&-from=AstroT&-name={}:{}&-ep={}&-observer={}",
        uri_escape(prefix),
        uri_escape(name.trim()),
        uri_escape(date_obs.trim()),
        uri_escape(&obs)
    );
    let first = patiently(|| fetch(&url, Duration::from_secs(30))).and_then(|body| parse_miriade_ephemcc(&body));
    first.or_else(|err| horizons_lookup(prefix, name.trim(), date_obs, observer).map_err(|second| format!("{err}; {second}")))
}

/// The object as the Horizons service of the JPL names it: a planet or a moon by its number, an
/// asteroid or a dwarf planet by its name or number, a comet by its designation.
fn horizons_name(prefix: &str, name: &str) -> Option<String> {
    const PLANETS: [&str; 9] = ["mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune", "pluto"];
    let low = name.to_ascii_lowercase();
    match prefix {
        "p" => PLANETS.iter().position(|p| *p == low).map(|k| format!("{}99", k + 1)),
        "c" => {
            // `C/2022 E3 (ZTF)` and `1P/Halley`: the part that designates it
            let plain = name.split('(').next().unwrap_or(name).trim();
            let periodic = plain.split('/').next().filter(|n| n.len() > 1 && n.starts_with(|c: char| c.is_ascii_digit()));
            Some(format!("DES={};CAP;NOFRAG", periodic.unwrap_or(plain)))
        }
        "a" | "dp" => Some(format!("{name};")),
        _ => None,
    }
}

/// The ephemeris from the Horizons service of the JPL, when the IMCCE does not answer.
fn horizons_lookup(prefix: &str, name: &str, date_obs: &str, observer: Option<(f64, f64, f64)>) -> Result<SsoEphemeris, String> {
    let command = horizons_name(prefix, name).ok_or_else(|| format!("{name} was not found"))?;
    let when = date_obs.trim().trim_end_matches('Z').replace('T', " ");
    let mut url = format!(
        "https://ssd.jpl.nasa.gov/api/horizons.api?format=text&COMMAND={}&EPHEM_TYPE=OBSERVER&MAKE_EPHEM=YES&OBJ_DATA=NO&TLIST={}&QUANTITIES={}&CSV_FORMAT=YES&ANG_FORMAT=DEG",
        uri_escape(&format!("'{command}'")),
        uri_escape(&format!("'{when}'")),
        uri_escape("'1,9'")
    );
    url += &match observer {
        // kilometres, where the header has metres
        Some((lon, lat, elev)) => format!(
            "&CENTER={}&COORD_TYPE=GEODETIC&SITE_COORD={}",
            uri_escape("'coord@399'"),
            uri_escape(&format!("'{lon:.6},{lat:.6},{:.4}'", elev / 1000.0))
        ),
        None => format!("&CENTER={}", uri_escape("'500@399'")),
    };
    let body = patiently(|| fetch(&url, Duration::from_secs(30)))?;
    let kind = match prefix {
        "p" => "Planet",
        "c" => "Comet",
        "dp" => "Dwarf Planet",
        _ => "Asteroid",
    };
    parse_horizons(&body, name, kind)
}

/// The row of a Horizons table: the date, two empty marks, the coordinates and the magnitude.
fn parse_horizons(text: &str, name: &str, kind: &str) -> Result<SsoEphemeris, String> {
    let row = text.lines().skip_while(|l| !l.contains("$$SOE")).nth(1).filter(|l| !l.contains("$$EOE"));
    let fields: Vec<&str> = row.ok_or_else(|| format!("{name} was not found"))?.split(',').map(str::trim).collect();
    let number = |k: usize| fields.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    let (Some(ra), Some(dec)) = (number(3), number(4)) else { return Err(format!("{name} was not found")) };
    Ok(SsoEphemeris { name: name.to_string(), kind: kind.to_string(), ra, dec, mag: number(5) })
}

/// How long the NASA archive has before the other one is asked: the two lists differ, and the
/// first is the one of every other search.
const EXOPLANET_START: Duration = Duration::from_secs(30);

/// Query the NASA Exoplanet Archive TAP (`pscomppars`) in a sky cone.
pub fn exo_cone_search(ra: f64, dec: f64, radius_deg: f64, max: usize) -> Result<Vec<Row>, String> {
    let url = format!(
        "https://exoplanetarchive.ipac.caltech.edu/TAP/sync?format=csv&query=select+pl_name+as+name,ra,dec,sy_vmag+as+mag+from+pscomppars+where+contains(point('ICRS',ra,dec),circle('ICRS',{ra:.6},{dec:.6},{radius_deg:.6}))=1"
    );
    // the Encyclopaedia of exoplanetary systems, of the observatory of Paris
    let second = format!(
        "http://voparis-tap-planeto.obspm.fr/tap/sync?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=SELECT+target_name+as+name,ra,dec,mag_v+as+mag+FROM+exoplanet.epn_core+WHERE+CONTAINS(POINT('ICRS',ra,dec),CIRCLE('ICRS',{ra:.6},{},{radius_deg:.6}))=1",
        format!("{dec:.6}").replace('+', "%2B")
    );
    let body = patiently(|| first_answer(vec![page(&url, 60), page(&second, 60)], EXOPLANET_START))?;
    let mut rows = parse_csv(&body)?;
    keep_brightest(&mut rows, max.max(1));
    Ok(rows)
}

/// An asteroid, a comet or a planet of a field, as SkyBoT of the IMCCE gives it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkyObject {
    /// The number, when it has one.
    pub number: String,
    pub name: String,
    /// The family of its orbit (`MB>Middle`, `Comet`, `Planet`).
    pub class: String,
    pub ra: f64,
    pub dec: f64,
    pub mag: Option<f64>,
    /// How well the place is known, in arcseconds.
    pub error: f64,
    /// The motion along the right ascension (times cos(dec)) and the declination, arcseconds an hour.
    pub motion: (f64, f64),
    /// The distance from the Earth, in astronomical units.
    pub distance: f64,
}

/// The lines of a SkyBoT answer (`-mime=text -output=basic` or `all`).
pub fn parse_skybot(text: &str) -> Result<Vec<SkyObject>, String> {
    let flag = text.lines().find_map(|l| l.trim().strip_prefix("# Flag:")).map(str::trim);
    match flag {
        Some("0") => return Ok(Vec::new()),
        Some("1") => {}
        Some(_) => {
            let why: Vec<&str> =
                text.lines().map(|l| l.trim_start_matches('#').trim()).filter(|l| !l.is_empty() && !l.starts_with("Flag")).collect();
            return Err(format!("the service is busy, try again later {}", why.join(" ").chars().take(200).collect::<String>())
                .trim_end()
                .to_string());
        }
        None => return Err(error_excerpt(text)),
    }
    // the angles come with spaces between their parts
    let parts = |v: &str| v.split_whitespace().collect::<Vec<_>>().join(":");
    let number = |v: Option<&&str>| v.and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let cols: Vec<&str> = line.split('|').map(str::trim).collect();
        if cols.len() < 11 {
            continue;
        }
        let (Some(ra), Some(dec)) = (parse_hms_str(&parts(cols[2])), parse_dms_str(&parts(cols[3]))) else { continue };
        out.push(SkyObject {
            number: if cols[0] == "-" { String::new() } else { cols[0].to_string() },
            name: cols[1].to_string(),
            class: cols[4].to_string(),
            ra,
            dec,
            mag: number(cols.get(5)),
            error: number(cols.get(6)).unwrap_or(0.0),
            motion: (number(cols.get(8)).unwrap_or(0.0), number(cols.get(9)).unwrap_or(0.0)),
            distance: number(cols.get(10)).unwrap_or(0.0),
        });
    }
    Ok(out)
}

/// The asteroids, comets and planets within `radius_deg` of a place at `epoch` (a Julian date or an
/// ISO date), as the observatory `obscode` sees them.
pub fn skybot_cone_search(ra: f64, dec: f64, radius_deg: f64, epoch: &str, obscode: &str) -> Result<Vec<SkyObject>, String> {
    let url = format!(
        "https://ssp.imcce.fr/webservices/skybot/api/conesearch.php?-ep={}&-ra={ra:.6}&-dec={dec:.6}&-rd={:.4}&-mime=text&-output=basic&-observer={}&-filter=0&-objFilter=111&-refsys=EQJ2000&-from=AstroT",
        uri_escape(epoch.trim()),
        radius_deg.clamp(0.001, 10.0),
        uri_escape(obscode.trim())
    );
    // the service answers with an error of its own when it is busy
    patiently(|| fetch(&url, Duration::from_secs(60)).and_then(|body| parse_skybot(&body))).or_else(|err| {
        say("Asking ssd-api.jpl.nasa.gov for the asteroids, which takes up to a minute");
        jpl_cone_search(ra, dec, radius_deg, epoch, obscode).map_err(|second| format!("{err}; {second}"))
    })
}

/// The asteroids and comets of a field from the JPL, when the IMCCE does not answer: without their
/// families and distances, and without the planets.
fn jpl_cone_search(ra: f64, dec: f64, radius_deg: f64, epoch: &str, obscode: &str) -> Result<Vec<SkyObject>, String> {
    // a Julian date, or a date in whole seconds
    let when = epoch.trim().trim_end_matches('Z');
    let when = if when.contains('T') { when.split('.').next().unwrap_or(when).replace('T', "_") } else { when.to_string() };
    let radius = radius_deg.clamp(0.001, 10.0);
    // the angles in whole parts, with dashes between them and M for the minus
    let parts = |v: f64| {
        let s = (v.abs() * 3600.0).round() as i64;
        format!("{:02}-{:02}-{:02}", s / 3600, s / 60 % 60, s % 60)
    };
    let url = format!(
        "https://ssd-api.jpl.nasa.gov/sb_ident.api?mpc-code={}&obs-time={}&two-pass=true&suppress-first-pass=true&fov-ra-center={}&fov-dec-center={}{}&fov-ra-hwidth={:.4}&fov-dec-hwidth={radius:.4}",
        uri_escape(obscode.trim()),
        uri_escape(&when),
        parts(ra.rem_euclid(360.0) / 15.0),
        if dec < 0.0 { "M" } else { "" },
        parts(dec),
        (radius / dec.to_radians().cos().abs().max(0.01)).min(180.0),
    );
    let mut found = parse_sb_ident(&fetch(&url, Duration::from_secs(150))?)?;
    // the service takes a rectangle
    found.retain(|o| {
        let (d, d0) = (o.dec.to_radians(), dec.to_radians());
        let cos = d.sin() * d0.sin() + d.cos() * d0.cos() * (o.ra - ra).to_radians().cos();
        cos.clamp(-1.0, 1.0).acos().to_degrees() <= radius
    });
    Ok(found)
}

/// The answer of the small-body identification service: a list of names, places, magnitudes and
/// motions.
fn parse_sb_ident(text: &str) -> Result<Vec<SkyObject>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("the answer could not be read: {e}"))?;
    let rows = json.get("data_second_pass").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let angle = |v: &str| v.replace([' ', '\''], ":").replace('"', "");
    Ok(rows
        .iter()
        .filter_map(|row| {
            let text = |k: usize| row.get(k).and_then(|v| v.as_str()).unwrap_or_default().trim();
            let number = |k: usize| text(k).parse::<f64>().ok().filter(|v| v.is_finite());
            // `143947 (2003 YQ117)`, `1 Ceres (A801 AA)`, `(2009 UC94)`
            let whole = text(0);
            let (number_of, rest) = match whole.split_once(' ') {
                Some((n, rest)) if n.bytes().all(|b| b.is_ascii_digit()) => (n, rest.trim()),
                _ => ("", whole),
            };
            let name = match rest.split_once('(') {
                Some((before, _)) if !before.trim().is_empty() => before.trim(),
                _ => rest.trim_matches(|c| c == '(' || c == ')'),
            };
            Some(SkyObject {
                number: number_of.to_string(),
                name: name.to_string(),
                class: if whole.contains('/') { "Comet".into() } else { String::new() },
                ra: parse_hms_str(text(1))?,
                dec: parse_dms_str(&angle(text(2)))?,
                mag: number(6),
                motion: (number(7).unwrap_or(0.0), number(8).unwrap_or(0.0)),
                ..SkyObject::default()
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    /// A server that answers every request with `answer` and then does what `after` says.
    fn server(answer: Vec<u8>, after: impl Fn(&mut std::net::TcpStream) + Send + Sync + 'static) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("the address").port();
        let after = std::sync::Arc::new(after);
        std::thread::spawn(move || {
            while let Ok((mut socket, _)) = listener.accept() {
                let (answer, after) = (answer.clone(), after.clone());
                std::thread::spawn(move || {
                    let _ = std::io::Read::read(&mut socket, &mut [0u8; 4096]);
                    let _ = std::io::Write::write_all(&mut socket, &answer);
                    after(&mut socket);
                });
            }
        });
        format!("http://127.0.0.1:{port}/query?FORMAT=csv")
    }

    fn http(status: &str, length: usize, body: &str) -> Vec<u8> {
        format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}").into_bytes()
    }

    /// Whatever a server does, a table is whole or it is an error that says what happened.
    #[test]
    fn a_server_that_misbehaves_is_an_error_and_never_half_a_table() {
        let table = "ra,dec\n1,2\n3,4\n";
        let wait = Duration::from_millis(700);
        let quiet = |_: &mut std::net::TcpStream| std::thread::sleep(Duration::from_secs(5));
        assert_eq!(fetch(&server(http("200 OK", table.len(), table), |_| ()), wait).as_deref(), Ok(table));
        let bad = |answer: Vec<u8>| fetch(&server(answer, |_| ()), wait).expect_err("not a table");
        for (err, says) in [
            (bad(http("200 OK", 900, table)), "could not be read"),
            (bad(http("503 Service Unavailable", 4, "busy")), "error 503: busy"),
            (bad(http("404 Not Found", 29, "<html><style>a{}</style></html>")), "error 404"),
            (bad(http("200 OK", 27, "<html><b>Maintenance</b></html>")), "a page instead of a table"),
            (bad(http("200 OK", 0, "")), "a page instead of a table"),
            (bad(b"not http at all\r\n\r\n".to_vec()), "failed"),
            (bad(Vec::new()), ""),
            (fetch(&server(Vec::new(), quiet), wait).expect_err("silence"), ""),
            (fetch(&server(http("200 OK", 900, table), quiet), wait).expect_err("silence in the middle"), "could not be read"),
        ] {
            assert!(err.contains(says) && !err.contains("style"), "{says}: {err}");
        }
    }

    /// A download that does not end leaves the old file as it was and nothing beside it.
    #[test]
    fn a_broken_download_leaves_the_old_file() {
        let dir = std::env::temp_dir().join(format!("astrot_download_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let dest = dir.join("stars.bin");
        std::fs::write(&dest, "old").expect("the old file");
        let names = || std::fs::read_dir(&dir).expect("the folder").count();
        let wait = Duration::from_secs(5);
        for answer in [http("200 OK", 900, "short"), http("500 Error", 3, "bad"), http("200 OK", 5000, &"x".repeat(5000)), Vec::new()] {
            assert!(download_to_file(&server(answer, |_| ()), &dest, wait, 4000, |_, _| ()).is_err());
            assert_eq!((std::fs::read(&dest).expect("the file"), names()), (b"old".to_vec(), 1));
        }
        let (tx, seen) = std::sync::mpsc::channel();
        let url = server(http("200 OK", 3, "new"), |_| ());
        assert_eq!(download_to_file(&url, &dest, wait, 4000, move |n, all| tx.send((n, all)).expect("the receiver")), Ok(3));
        assert_eq!((std::fs::read(&dest).expect("the file"), names()), (b"new".to_vec(), 1));
        assert_eq!(seen.iter().last(), Some((3, Some(3))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_mirrors_are_asked_for_the_same_table() {
        let gaia = table("gaia").expect("the table");
        let url = gaia_mirror(&cone_url(gaia, 83.8, -5.4, 0.1, Some(11.0), 0));
        assert!(url.starts_with(server::GAIA_DR3_MIRROR) && url.contains("+FROM+gaia_source+"), "{url}");
        let fourth = gaia_mirror(&cone_url(table("gaiadr4").expect("the table"), 83.8, -5.4, 0.1, None, 0));
        assert!(fourth.starts_with(server::GAIA_DR4_MIRROR) && fourth.contains("gaiadr4.gaia_source"), "{fourth}");
        // the mirror refuses a circle of more than one degree
        let wide = gaia_mirror(&cone_url(gaia, 1.0, 5.4, 2.0, Some(11.0), 0));
        assert!(!wide.contains("CIRCLE") && wide.contains("+OR+") && wide.ends_with("+AND+(phot_g_mean_mag<=11.0)"), "{wide}");
        assert!(wide.contains("(dec>=3.400000)+AND+(dec<=7.400000)"), "{wide}");
        let pole = gaia_mirror(&cone_url(gaia, 1.0, 89.5, 2.0, None, 0));
        assert!(!pole.contains("(ra>="), "{pole}");
    }

    /// Every catalogue of stars has somebody else to ask when VizieR is silent.
    #[test]
    fn the_catalogues_of_vizier_have_a_stand_in() {
        for (name, count) in
            [("gaiadr3", 2), ("apass", 1), ("apass_r", 1), ("nomad", 1), ("tycho2", 1), ("ppmxl", 1), ("vsx", 1), ("gcvs", 1)]
        {
            let t = table(name).expect("the table");
            assert_eq!(stand_ins(t, 56.75, 24.1, 0.5, Some(12.0)).len(), count, "{name}");
        }
        let stars = parse_vsx(
            r#"{"VSXObjects":{"VSXObject":[{"Name":"LZ Tau","RA2000":"55.90263","Declination2000":"24.23231","MaxMag":"12.2 B"},{"Name":"X","RA2000":"1","Declination2000":"-2","MaxMag":"<15.3"}]}}"#,
        )
        .expect("the list");
        assert_eq!((stars[0].name.as_str(), stars[0].ra, stars[0].mag), ("LZ Tau", 55.90263, Some(12.2)));
        assert_eq!(stars[1].mag, Some(15.3));
        assert!(parse_vsx(r#"{"VSXObjects":[]}"#).is_ok_and(|v| v.is_empty()), "an empty field");
    }

    #[test]
    fn the_answers_of_the_jpl_are_read() {
        assert_eq!(horizons_name("p", "Jupiter").as_deref(), Some("599"));
        assert_eq!(horizons_name("c", "C/2022 E3 (ZTF)").as_deref(), Some("DES=C/2022 E3;CAP;NOFRAG"));
        assert_eq!(horizons_name("c", "1P/Halley").as_deref(), Some("DES=1P;CAP;NOFRAG"));
        let table = "head\n$$SOE\n 2023-Feb-25 00:00:00.000, , ,   191.16528,   12.93773,    7.261,  6.484,\n$$EOE\n";
        let ceres = parse_horizons(table, "Ceres", "Asteroid").expect("the row");
        assert_eq!((ceres.ra, ceres.dec, ceres.mag), (191.16528, 12.93773, Some(7.261)));
        assert!(parse_horizons("No matches found.", "x", "Asteroid").is_err());
        let found = parse_sb_ident(
            r#"{"data_second_pass":[["143947 (2003 YQ117)","05:33:52.99","-05 16'39.9\"","-1.E3","440.","1093.","18.8","4.319E+01","3.424E+01"],["1 Ceres (A801 AA)","05:33:05.61","+05 21'20.7\"","","","","21.5","2.3","1.1"]]}"#,
        )
        .expect("the list");
        assert_eq!((found[0].number.as_str(), found[0].name.as_str()), ("143947", "2003 YQ117"));
        assert!((found[0].dec + 5.277_75).abs() < 1e-4 && (found[0].ra - 83.470_79).abs() < 1e-4, "{found:?}");
        assert_eq!((found[1].name.as_str(), found[1].motion), ("Ceres", (2.3, 1.1)));
        assert!(parse_sb_ident(r#"{"summary":{}}"#).is_ok_and(|v| v.is_empty()), "an empty field");
    }

    #[test]
    fn a_busy_archive_is_asked_again() {
        let err = parse_skybot("# Flag: -1\n# Ticket: 12\n").expect_err("an error");
        assert!(temporary(&err), "{err}");
        assert!(parse_skybot("# Flag: 0\n").is_ok_and(|v| v.is_empty()));
    }

    #[test]
    fn an_error_page_does_not_put_its_style_sheet_in_the_log() {
        let page = "<!DOCTYPE html>\n<HTML><head><style>\nbody { color: black; }\n</style></head><body>Down</body></HTML>";
        assert_eq!(super::error_excerpt(page), "");
        assert_eq!(super::error_excerpt("<?xml version='1.0'?>\n  Unknown column\n"), "Unknown column");
    }

    #[test]
    fn a_long_answer_keeps_its_brightest_stars() {
        let mut rows = parse_csv("ra,dec,mag\n1,0,15.0\n2,0,\n3,0,9.0\n4,0,12.0\n").expect("the rows");
        let mut whole = rows.clone();
        keep_brightest(&mut whole, 4);
        assert_eq!(whole, rows, "an answer that fits keeps its order");
        keep_brightest(&mut rows, 2);
        assert_eq!(rows.iter().map(|r| r.ra).collect::<Vec<_>>(), [3.0, 4.0]);
    }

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
    fn the_election_keeps_the_working_candidates_fastest_first() {
        // 0 answers late, 1 fails, 2 answers at once, 3 never answers within the time, 4 answers.
        let delays = [300u64, 10, 0, 5_000, 100];
        let order = elect(
            &[0, 1, 2, 3, 4],
            move |k| {
                std::thread::sleep(Duration::from_millis(delays[k]));
                k != 1
            },
            Duration::from_millis(1_500),
        );
        assert_eq!(order, vec![2, 4, 0]);
        assert!(elect(&[], |_| true, Duration::from_millis(100)).is_empty());
    }

    #[test]
    fn proper_motions_move_the_rows_from_the_epoch_of_their_table() {
        assert_eq!(table("gaia").map(Table::epoch_jd), Some(J2016));
        assert_eq!(table("gaiadr4").map(Table::epoch_jd), Some(J2017_5));
        assert!((J2017_5 - J2000 - 17.5 * 365.25).abs() < 1e-9);
        // The VizieR rows of the Gaia fallback come at J2000 and leave at J2016: 16 years of motion.
        let row = Row {
            name: String::new(),
            ra: 10.0,
            dec: 0.0,
            mag: None,
            bmag: None,
            rpmag: None,
            pmra: Some(3600.0),
            pmdec: Some(-1800.0),
            teff: None,
        };
        let moved = to_epoch(vec![row], J2000, J2016);
        assert!((moved[0].ra - (10.0 + 16.0 / 1000.0)).abs() < 1e-9, "{}", moved[0].ra);
        assert!((moved[0].dec + 8.0 / 1000.0).abs() < 1e-9, "{}", moved[0].dec);
        assert_eq!(table("gaiadr3").map(Table::epoch_jd), Some(J2000), "RAJ2000 as the engine reads the table");
        assert_eq!(table("apass").map(Table::epoch_jd), Some(J2000));
        let row = Row {
            name: String::new(),
            ra: 10.0,
            dec: 60.0,
            mag: None,
            bmag: None,
            rpmag: None,
            pmra: Some(1000.0),
            pmdec: Some(-500.0),
            teff: None,
        };
        assert_eq!(row.moved(0.0), (10.0, 60.0));
        // 1 arcsecond a year in RA at dec 60 is 2 arcseconds of right ascension, over 10 years.
        let (ra, dec) = row.moved(10.0);
        assert!((ra - (10.0 + 20.0 / 3600.0)).abs() < 1e-9, "{ra}");
        assert!((dec - (60.0 - 5.0 / 3600.0)).abs() < 1e-9, "{dec}");
        let still = Row { pmra: None, pmdec: None, ..row };
        assert_eq!(still.moved(10.0), (10.0, 60.0));
    }

    #[test]
    fn the_gaia_query_is_the_reference_request_with_the_expected_columns() {
        let t = table("gaiadr3").expect("the Gaia table");
        let url = cone_url(t, 83.0, -5.0, 1.0, Some(20.0), 3000);
        assert!(url.starts_with(server::VIZIER), "{url}");
        assert!(url.contains("RAJ2000+as+ra"), "{url}");
        assert!(url.contains("DEJ2000+as+dec"), "{url}");
        assert!(url.contains("Gmag+as+mag"), "{url}");
        assert!(url.contains("BPmag+as+bmag"), "{url}");
        assert!(url.contains("Teff+as+teff"), "{url}");
        assert!(url.contains("FROM+\"I/355/gaiadr3\""), "{url}");
        // the request of the reference, comma between the point and the circle (ADQL)
        assert!(url.contains("CONTAINS(POINT('ICRS',RAJ2000,DEJ2000),CIRCLE('ICRS',083.0000,-05.0000,1.00))=1"), "{url}");
        assert!(url.ends_with("+AND+(Gmag<=20.0)"), "{url}");
        let north = cone_url(t, 271.52917, 24.30444, 1.2245, Some(12.94), 10);
        assert!(north.contains("CIRCLE('ICRS',271.5292,%2B24.3044,1.22))=1+AND+(Gmag<=12.9)"), "{north}");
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
        // a quoted field may hold the separator
        let rows = parse_csv("ra,dec,name,mag\n1.0,2.0,\"B0.5V,e\",7.5\n").expect("the answer");
        assert_eq!((rows[0].name.as_str(), rows[0].mag), ("B0.5V,e", Some(7.5)));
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
        let rows = vec![Row {
            name: "M 42".into(),
            ra: 83.8,
            dec: -5.4,
            mag: Some(4.0),
            bmag: None,
            rpmag: None,
            pmra: None,
            pmdec: None,
            teff: Some(5800.0),
        }];
        let csv = to_csv(table("gaia").unwrap_or(&TABLES[0]), &rows);
        assert!(csv.starts_with("# catalogue gaia\nname,ra,dec,mag,bmag,pmra,pmdec,teff\n"), "{csv}");
        assert!(csv.contains("M 42,83.800000,-5.400000,4.000,,,,"), "{csv}");
    }

    #[test]
    fn simbad_ascii_parser_extracts_id_icrs_and_magnitudes() {
        let sample = "\
C.D.S.  -  SIMBAD4 rel 1.8  -  2026
Object M 31  ---  Active Galaxy Nucleus
Coordinates(ICRS,ep=J2000,eq=2000): 00 42 44.330  +41 16 07.50
Proper motions mas/yr: ~ ~
Flux B : 4.36 [~] D ~
Flux V : 3.44 [~] D ~
";
        let obj = parse_simbad_ascii(sample, "M31").expect("simbad parsed");
        assert_eq!(obj.name, "M 31");
        assert!((obj.ra - 10.684708).abs() < 1e-4, "ra {}", obj.ra);
        assert!((obj.dec - 41.26875).abs() < 1e-4, "dec {}", obj.dec);
        assert_eq!(obj.mag, Some(3.44));
        assert_eq!(obj.bmag, Some(4.36));
        assert!(parse_simbad_ascii("!!\nNo known catalog: XX", "XX").is_err());
    }

    #[test]
    fn the_objects_of_a_field_are_read_with_their_motion() {
        let text = "# Flag: 1\n# Ticket: 1\n# Num | Name | RA(h) | DE(deg) | Class | Mv | Err(arcsec) | d(arcsec) | dRA(arcsec/h) | dDEC(arcsec/h) | Dg(ua) | Dh(ua)\n 78543 | 2002 RK119 | 03 59 53.4003 | +20 29 57.494 | MB>Middle | 17.9 | 0.000 | 92.761 | -33.7309 | -11.644 | 1.43504381718 | 2.42196817316\n - | 2016 PW204 | 23 00 00.0 | -00 30 0.0 | MB>Middle | 22.5 | 0.617 | 245.951 | -39.4759 | 2.327 | 1.91208216326 | 2.89888668585\n";
        let v = super::parse_skybot(text).expect("the objects");
        assert_eq!((v.len(), v[0].number.as_str(), v[1].number.as_str()), (2, "78543", ""));
        assert!((v[0].ra - 59.972_501).abs() < 1e-5 && (v[0].dec - 20.499_304).abs() < 1e-5, "{:?}", v[0]);
        assert!((v[1].ra - 345.0).abs() < 1e-9 && (v[1].dec + 0.5).abs() < 1e-9);
        assert_eq!((v[0].mag, v[0].motion), (Some(17.9), (-33.7309, -11.644)));
        assert!(super::parse_skybot("# Flag: 0\n# No solar system object was found\n").expect("nothing").is_empty());
        assert!(super::parse_skybot("<html>Object not found!</html>").is_err());
    }

    #[test]
    fn miriade_csv_parser_reads_geocentric_and_topocentric_rows() {
        let geo = "\
# Flag: 1
# Request: ...
# Asteroid: 1 Ceres | ephemeris
# Date,RA,DEC,Dobs,Dhelio,VMag,Phase,Elong,dRAcosD,dDEC,RV
2461042.0, 12:00:00.000, +10:30:00.00, 2.1, 2.8, 7.6, 15.0, 140.0, -0.5, 0.2, -5.0
";
        let sso = parse_miriade_ephemcc(geo).expect("miriade parsed");
        assert_eq!(sso.name, "1 Ceres");
        assert_eq!(sso.kind, "Asteroid");
        assert!((sso.ra - 180.0).abs() < 1e-6);
        assert!((sso.dec - 10.5).abs() < 1e-6);
        assert_eq!(sso.mag, Some(7.6));
        assert!(parse_miriade_ephemcc("# Flag: -1\n# Error").is_err());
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

#[cfg(test)]
mod patience_tests {
    use super::{Duration, Source, first_answer, patiently_after};

    #[test]
    fn a_silent_server_does_not_hold_the_query() {
        let slow = Source::new("http://slow/", || {
            std::thread::sleep(Duration::from_secs(20));
            Ok(1)
        });
        let broken = Source::new("http://broken/", || Err("down".to_string()));
        let good = Source::new("http://good/", || Ok(3));
        let start = std::time::Instant::now();
        assert_eq!(first_answer(vec![slow, broken, good], Duration::from_millis(100)), Ok(3));
        assert!(start.elapsed() < Duration::from_secs(5));
        let all = || vec![Source::<u8>::new("http://a/", || Err("one".into())), Source::new("http://b/", || Err("two".into()))];
        assert_eq!(first_answer(all(), Duration::from_secs(9)), Err("one; two".to_string()));
    }

    #[test]
    fn the_mirrors_are_left_when_another_server_answers() {
        let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = asked.clone();
        let mirrors = Source::new("http://mirrors/", move || {
            let mirror = |_| {
                let count = count.clone();
                Source::new("http://mirror/", move || {
                    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    std::thread::sleep(Duration::from_secs(5));
                    Ok(1)
                })
            };
            first_answer((0..9).map(mirror).collect(), Duration::from_millis(400))
        });
        let good = Source::new("http://good/", || {
            std::thread::sleep(Duration::from_millis(200));
            Ok(2)
        });
        assert_eq!(first_answer(vec![mirrors, good], Duration::from_millis(50)), Ok(2));
        // A slow computer may ask more than one mirror before the answer comes, none after it.
        std::thread::sleep(Duration::from_millis(1000));
        let before = asked.load(std::sync::atomic::Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(1200));
        assert!(before < 9, "the mirrors are not all asked");
        assert_eq!(asked.load(std::sync::atomic::Ordering::Relaxed), before, "no other mirror is asked");
    }

    /// Who waits goes away: the servers left are not asked and the pauses end.
    #[test]
    fn a_query_nobody_waits_for_ends() {
        let (awaited, over) = super::awaited();
        let start = std::time::Instant::now();
        let asked = std::thread::spawn(move || {
            super::while_awaited(over, || {
                super::patiently_after(&[Duration::from_secs(30)], || Err::<(), _>("error 503".to_string())).is_err()
            })
        });
        std::thread::sleep(Duration::from_millis(100));
        drop(awaited);
        assert!(asked.join().unwrap() && start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_stop_leaves_a_query_that_waits() {
        let start = std::time::Instant::now();
        let out = astrot_core::stop::run(|| {
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(200));
                astrot_core::stop::request();
            });
            super::stoppable(|| std::thread::sleep(Duration::from_secs(20)));
        });
        assert!(out.is_none());
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    /// The words of the errors as they come out of a request: a closed port, a busy server.
    #[test]
    fn a_server_that_is_down_or_busy_is_asked_again() {
        use std::io::{Read, Write};
        let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).expect("a free port").port();
        let closed = super::fetch(&format!("http://127.0.0.1:{port}/"), Duration::from_secs(5)).expect_err("nobody listens");
        assert!(super::temporary(&closed), "{closed}");

        let busy = std::net::TcpListener::bind("127.0.0.1:0").expect("a server");
        let url = format!("http://{}/", busy.local_addr().expect("its address"));
        let server = std::thread::spawn(move || {
            for answer in ["503 Service Unavailable", "200 OK"] {
                let (mut s, _) = busy.accept().expect("a request");
                let _ = s.read(&mut [0u8; 1024]);
                let _ = write!(s, "HTTP/1.1 {answer}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nstars");
            }
        });
        let answer = patiently_after(&[Duration::from_millis(1)], || super::fetch(&url, Duration::from_secs(5)));
        assert_eq!(answer.as_deref(), Ok("stars"));
        server.join().expect("the server ends");
    }

    #[test]
    fn a_query_is_tried_again_only_when_the_error_can_pass() {
        let pauses = [Duration::from_millis(1); 2];
        let run = |errors: &[&str]| {
            let mut asked = 0;
            let answer = patiently_after(&pauses, || {
                asked += 1;
                errors.get(asked - 1).map_or(Ok(asked), |e| Err((*e).to_string()))
            });
            (asked, answer)
        };
        let busy = "gea.esac.esa.int answered with the error 503: Service Unavailable";
        assert_eq!(run(&[]), (1, Ok(1)));
        assert_eq!(run(&[busy]), (2, Ok(2)));
        assert_eq!(run(&[busy, "vizier.cds.unistra.fr cannot be reached at the moment"]), (3, Ok(3)));
        assert_eq!(run(&[busy, busy, busy, busy]), (3, Err(busy.to_string())));
        for lasting in
            ["simbad answered with the error 400: bad query", "M 999 was not found", "the name of x cannot be resolved (no network)"]
        {
            assert_eq!(run(&[lasting]), (1, Err(lasting.to_string())));
        }
    }
}
