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

use std::time::Duration;

use astrot_core::{Error, Result};
use astrot_net::update::{self, Verdict};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The running version of the suite.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// A release document is small; a feed that does not answer in this time is treated as offline.
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);

fn check_usage() -> &'static str {
    "check_updates"
}

fn parse_check(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(check_usage()));
    }
    if args.iter().any(|a| a.starts_with('-')) {
        return Err(words::usage_err(check_usage()));
    }
    Ok(json!({}))
}

/// Asks the release feed and returns the release with what it says about the running build.
fn release_report(e: &mut Engine) -> Result<(update::Release, Value, Vec<String>)> {
    e.require_online("check_updates")?;
    let body = astrot_net::fetch(&update::latest_release_api(), CHECK_TIMEOUT)
        .map_err(|err| Error::param("check_updates", format!("the release feed could not be read: {err}")))?;
    let release =
        update::parse_release(&body).map_err(|err| Error::param("check_updates", format!("the release feed is not usable: {err}")))?;
    let asset = update::platform_asset(&release);
    let mut messages = Vec::new();
    let available = match update::verdict(CURRENT, release.clone()) {
        Verdict::UpToDate => {
            messages.push(format!("AstroT {CURRENT} is up to date."));
            false
        }
        Verdict::Available(_) => {
            messages.push(format!("New version found: {} (running {CURRENT})", release.version));
            true
        }
    };
    let data = json!({
        "current": CURRENT,
        "latest": release.version,
        "tag": release.tag,
        "name": release.name,
        "notes": release.notes,
        "page": release.page,
        "available": available,
        "asset": asset.map(|a| json!({ "name": a.name, "bytes": a.size, "url": a.url })),
        "checksums": release.checksums().map(|a| a.url.clone()),
    });
    if let Some(asset) = asset {
        messages.push(format!("Package for this platform: {} ({} bytes)", asset.name, asset.size));
    } else if available {
        messages.push(format!("No package for this platform is published; open {}", release.page));
    }
    Ok((release, data, messages))
}

fn exec_check_updates(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let (_, data, messages) = release_report(e)?;
    Ok(Outcome { messages, data: Some(data) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "check_updates",
        aliases: &["update_check"],
        usage: check_usage(),
        summary: "Ask the release feed of the project whether a newer version exists and return its notes and the package of this platform",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse: parse_check,
        exec: exec_check_updates,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_parsers_accept_what_the_window_sends() {
        assert!(parse_check(&[]).is_ok());
        assert!(parse_check(&args(&["now"])).is_err());
        assert!(parse_check(&args(&["-force"])).is_err());
    }

    #[test]
    fn the_update_directory_is_outside_the_repository() {
        let dir = update::download_dir();
        assert!(dir.ends_with(std::path::Path::new("astrot").join("updates")), "{}", dir.display());
        assert!(!dir.starts_with(env!("CARGO_MANIFEST_DIR")), "{}", dir.display());
    }

    #[test]
    fn the_check_is_refused_while_the_session_is_offline() {
        let mut e = Engine::new();
        e.online = false;
        let err = exec_check_updates(&mut e, &json!({})).expect_err("offline sessions do not reach the network");
        assert!(err.to_string().contains("offline"), "{err}");
    }

    #[test]
    fn the_running_version_is_the_one_of_the_workspace() {
        assert!(CURRENT.starts_with("1."), "{CURRENT}");
        assert!(!update::is_newer(CURRENT, CURRENT));
    }
}
