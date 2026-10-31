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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::path::PathBuf;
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
/// The packages of the suite are tens of megabytes; the download cap keeps a wrong URL harmless.
const PACKAGE_MAX: u64 = 1024 * 1024 * 1024;
const PACKAGE_TIMEOUT: Duration = Duration::from_secs(900);

fn check_usage() -> &'static str {
    "check_updates"
}

fn download_usage() -> &'static str {
    "download_update [-dest=dir] [-install]"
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

fn parse_download(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(download_usage()));
    }
    let dest = words::opt(args, "dest").map(str::to_owned);
    if words::opt(args, "dest").is_some() && dest.as_deref().is_none_or(|d| d.trim().is_empty()) {
        return Err(words::usage_err(download_usage()));
    }
    Ok(json!({ "dest": dest, "install": words::flag(args, "install") }))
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

/// Hands a downloaded package to the installer of the platform, the way the Settings downloader
/// hands the star database: the system opener on Linux and macOS, the file itself on Windows.
fn launch_installer(path: &std::path::Path) -> bool {
    if cfg!(target_os = "windows") {
        return std::process::Command::new(path).spawn().is_ok();
    }
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(opener).arg(path).spawn().is_ok()
}

fn exec_download_update(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let (release, data, mut messages) = release_report(e)?;
    let available = data.get("available").and_then(Value::as_bool).unwrap_or(false);
    if !available {
        return Ok(Outcome { messages, data: Some(data) });
    }
    let asset = update::platform_asset(&release).ok_or_else(|| {
        Error::param("download_update", format!("this release publishes no package for this platform; open {}", update::releases_page()))
    })?;
    let dir = match p.get("dest").and_then(Value::as_str) {
        Some(d) => PathBuf::from(d),
        None => update::download_dir(),
    };
    messages.push(format!("Downloading {} ...", asset.name));
    // Only a package whose SHA-256 is the one the release publishes is kept and handed to an
    // installer; a release without the digest is refused before the download.
    let package = update::download_verified(&release, asset, &dir, PACKAGE_TIMEOUT, PACKAGE_MAX, |_, _| {})
        .map_err(|err| Error::param("download_update", err))?;
    let (path, bytes) = (package.path, package.bytes);
    messages.push(format!("Checksum verified against the release: {}", package.sha256));
    messages.push(format!("Downloaded {bytes} bytes to {}", path.display()));
    let mut installed = false;
    if p.get("install").and_then(Value::as_bool).unwrap_or(false) {
        installed = launch_installer(&path);
        messages.push(if installed {
            "The installer of the update was started.".into()
        } else {
            format!("The installer could not be started; run it manually: {}", path.display())
        });
    }
    let mut out = data;
    out["package"] = json!(path.to_string_lossy());
    out["bytes"] = json!(bytes);
    out["verified"] = json!(true);
    out["installer_started"] = json!(installed);
    Ok(Outcome { messages, data: Some(out) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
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
        },
        CommandSpec {
            name: "download_update",
            aliases: &["update_download"],
            usage: download_usage(),
            summary: "Download the package of the latest release, verify it against the published checksum and optionally start its installer",
            origins: &[Origin::Application],
            needs_image: false,
            records_history: false,
            parse: parse_download,
            exec: exec_download_update,
            params: &[],
        },
    ]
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
        let p = parse_download(&args(&["-dest=/tmp/u", "-install"])).expect("the parameters");
        assert_eq!(p.get("dest").and_then(Value::as_str), Some("/tmp/u"));
        assert_eq!(p.get("install").and_then(Value::as_bool), Some(true));
        assert!(parse_download(&args(&["-dest="])).is_err());
        assert!(parse_download(&args(&["nowhere"])).is_err());
    }

    #[test]
    fn the_update_directory_is_outside_the_repository() {
        let dir = update::download_dir();
        assert!(dir.ends_with(std::path::Path::new("astrot").join("updates")), "{}", dir.display());
        assert!(!dir.starts_with(env!("CARGO_MANIFEST_DIR")), "{}", dir.display());
    }

    #[test]
    fn the_check_and_the_download_are_refused_while_the_session_is_offline() {
        let mut e = Engine::new();
        e.online = false;
        let err = exec_check_updates(&mut e, &json!({})).expect_err("offline sessions do not reach the network");
        assert!(err.to_string().contains("offline"), "{err}");
        let err = exec_download_update(&mut e, &json!({})).expect_err("offline sessions do not reach the network");
        assert!(err.to_string().contains("offline"), "{err}");
    }

    #[test]
    fn the_running_version_is_the_one_of_the_workspace() {
        assert!(CURRENT.starts_with("1."), "{CURRENT}");
        assert!(!update::is_newer(CURRENT, CURRENT));
    }
}
