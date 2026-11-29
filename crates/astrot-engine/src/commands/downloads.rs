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
use serde_json::{Value, json};

use super::settings::pref_value;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};
use astrot_net::models;

/// TStar sentinel file that verifies the model installation.
const MODELS_SENTINEL: &str = "deep_sharp_stellar_AI4.pth";
/// SourceForge directory of the ASTAP star database installers.
const ASTAP_BASE: &str = "https://downloads.sourceforge.net/project/astap-program/star_databases";
/// Cap of the ASTAP installer: the star database is hundreds of megabytes.
const ASTAP_MAX: u64 = 1024 * 1024 * 1024;
const NET_TIMEOUT: Duration = Duration::from_secs(600);

/// Fetches a bundle of the manifest through the store and returns the path of its only file.
///
/// Every model of the suite arrives the same way: the manifest pins the size and the checksum,
/// the store resumes a partial download and verifies the bytes, and a mismatch is an error the
/// caller reports instead of a model that would be run.
fn verified_bundle_file(e: &mut Engine, bundle_id: &str, messages: &mut Vec<String>) -> Result<PathBuf> {
    let _ = e;
    let bundle = models::bundle(bundle_id)
        .ok_or_else(|| Error::param("download_models", format!("the manifest does not know the bundle `{bundle_id}`")))?;
    let store = models::Store::at_default();
    if store.is_installed(bundle) {
        messages.push(format!("{bundle_id}: the verified copy in {} is used", store.dir_of(bundle).display()));
    } else {
        let transport = models::Http::new(crate::limits::transfer_limit(std::time::Duration::from_secs(30)));
        let policy = models::Policy::default();
        models::download(&store, bundle, &transport, &policy, &mut |_| {})
            .map_err(|err| Error::param("download_models", format!("Failed to download {bundle_id}: {err}")))?;
        messages.push(format!("{bundle_id}: downloaded and verified in {}", store.dir_of(bundle).display()));
    }
    let download = bundle.downloads.first().ok_or_else(|| Error::param("download_models", format!("the bundle `{bundle_id}` is empty")))?;
    Ok(store.path_of(bundle, download))
}

/// The directory of the Cosmic Clarity models: `core.cosmic_models_dir`, `ASTROT_COSMIC_MODELS`,
/// else the directory of their own in the store. `download_models` writes there and
/// `cosmic_clarity` reads there, so a download is found without any setting.
pub(crate) fn cosmic_models_dir(e: &Engine) -> PathBuf {
    pref_value(e, "core.cosmic_models_dir")
        .or_else(|| std::env::var("ASTROT_COSMIC_MODELS").ok())
        .filter(|v| !v.trim().is_empty())
        .map_or_else(models::cosmic_clarity_models_dir, PathBuf::from)
}

fn models_dir(e: &Engine) -> Result<PathBuf> {
    let d = cosmic_models_dir(e);
    if !d.is_dir() {
        std::fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
    }
    Ok(d)
}

// ----------------------------------------------------------------- download_models

pub(crate) fn download_models_usage() -> &'static str {
    "download_models [-dest=dir]"
}

fn parse_download_models(args: &[String]) -> Result<Value> {
    let dest = words::opt(args, "dest").map(str::to_owned);
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(download_models_usage()));
    }
    Ok(json!({ "dest": dest }))
}

fn install_models_zip(zip_path: &std::path::Path, dest: &std::path::Path) -> Result<usize> {
    let name = dest.file_name().and_then(|s| s.to_str()).unwrap_or("models");
    let stage = dest.with_file_name(format!(".{name}.staging-{}", std::process::id()));
    let backup = dest.with_file_name(format!(".{name}.backup-{}", std::process::id()));
    if stage.exists() || backup.exists() {
        return Err(Error::param("download_models", "staging or backup directory already exists; inspect it before retrying"));
    }
    std::fs::create_dir(&stage).map_err(|e| Error::io(&stage, e))?;
    let staged = (|| {
        let count = astrot_io::zipread::extract_zip_file_bounded(zip_path, &stage, 3_000_000_000, 256)?;
        if !stage.join(MODELS_SENTINEL).is_file() {
            return Err(Error::param("download_models", format!("the sentinel model {MODELS_SENTINEL} is missing")));
        }
        Ok(count)
    })();
    let count = match staged {
        Ok(count) => count,
        Err(err) => {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(err);
        }
    };
    let had_previous = dest.exists();
    if had_previous {
        if let Err(err) = std::fs::rename(dest, &backup) {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(Error::io(dest, err));
        }
    }
    if let Err(err) = std::fs::rename(&stage, dest) {
        if had_previous {
            let _ = std::fs::rename(&backup, dest);
        }
        let _ = std::fs::remove_dir_all(&stage);
        return Err(Error::io(dest, err));
    }
    if had_previous {
        let _ = std::fs::remove_dir_all(&backup);
    }
    Ok(count)
}

fn exec_download_models(e: &mut Engine, p: &Value) -> Result<Outcome> {
    e.require_online("download_models")?;
    let dest = match p.get("dest").and_then(Value::as_str) {
        Some(d) => {
            let d = PathBuf::from(d);
            if !d.is_dir() {
                std::fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
            }
            d
        }
        None => models_dir(e)?,
    };
    let mut messages: Vec<String> = Vec::new();
    messages.push(format!("Downloading Cosmic Clarity AI4 models to {} ...", dest.display()));
    let zip_path = verified_bundle_file(e, "cosmic-clarity", &mut messages)?;
    let bytes = std::fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0);
    messages.push(format!("Fetched the verified archive ({bytes} bytes). Extracting models..."));

    messages.push("Installing models from verified ZIP (streaming, with staging)...".into());
    let written = install_models_zip(&zip_path, &dest)?;
    messages.push(format!("Models downloaded and installed successfully ({written} files)."));
    let mut data = json!({ "dir": dest.to_string_lossy(), "files": written, "bytes": bytes });
    if !e.prefs.contains_key("core.cosmic_models_dir") {
        // Keep the engine preference pointing at the fresh directory (the Settings row stays
        // empty meaning "default", exactly like TStar behaviour of downloading to the
        // standard data location).
        data["hint"] = json!("models are in the default data directory; core.cosmic_models_dir stays unset");
    }
    Ok(Outcome { messages, data: Some(data) })
}

// ----------------------------------------------------------------- download_astap

fn astap_installer_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "d50_star_database.exe"
    } else if cfg!(target_os = "macos") {
        "d50_star_database.pkg"
    } else {
        "d50_star_database.deb"
    }
}

fn parse_download_astap(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("download_astap"));
    }
    Ok(json!({}))
}

fn exec_download_astap(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    e.require_online("download_astap")?;
    let file_name = astap_installer_name();
    let url = format!("{ASTAP_BASE}/{file_name}");
    let dest = std::env::temp_dir().join(file_name);
    let mut messages: Vec<String> = vec![
        format!("Downloading the ASTAP D50 star database ({url}) ..."),
        "This is a large download and may take several minutes.".into(),
    ];
    let bytes = astrot_net::download_to_file(&url, &dest, crate::limits::transfer_limit(NET_TIMEOUT), ASTAP_MAX, |_, _| {})
        .map_err(|err| Error::param("download_astap", format!("Failed to download ASTAP D50 Database: {err}")))?;
    messages.push(format!("Downloaded the installer ({bytes} bytes) to {}", dest.display()));

    // TStar launches the platform installer the moment the download completes.
    let launched = if cfg!(target_os = "windows") {
        std::process::Command::new(&dest).spawn().is_ok()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(&dest).spawn().is_ok()
    } else {
        // The .deb wants root: hand it to the graphical installer when one exists, like the
        // reference does with `QDesktopServices`; without one the path is printed.
        std::process::Command::new("xdg-open").arg(&dest).spawn().is_ok()
    };
    messages.push(if launched {
        "Installer successfully launched. Please follow its instructions.".into()
    } else {
        format!("Download succeeded; run the installer manually: {}", dest.display())
    });
    Ok(Outcome { messages, data: Some(json!({ "installer": dest.to_string_lossy(), "bytes": bytes })) })
}

// ----------------------------------------------------------------- download_rar

fn parse_download_rar(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("download_rar"));
    }
    Ok(json!({}))
}

fn exec_download_rar(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    e.require_online("download_rar")?;
    let mut messages: Vec<String> = vec!["Checking the pinned aberration model...".into()];
    let dest = verified_bundle_file(e, "rar", &mut messages)?;
    let bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    e.prefs.insert("core.rar_model".into(), dest.to_string_lossy().into_owned());
    messages.push(format!("Download Complete. The model path was stored as core.rar_model: {}", dest.display()));
    Ok(Outcome { messages, data: Some(json!({ "model": dest.to_string_lossy(), "downloaded": true, "bytes": bytes })) })
}

// ----------------------------------------------------------------- registration

pub(crate) fn specs() -> Vec<CommandSpec> {
    fn s(
        name: &'static str,
        usage: &'static str,
        summary: &'static str,
        parse: fn(&[String]) -> Result<Value>,
        exec: fn(&mut Engine, &Value) -> Result<Outcome>,
    ) -> CommandSpec {
        CommandSpec {
            name,
            aliases: &[],
            usage,
            summary,
            origins: &[Origin::Application],
            needs_image: false,
            records_history: false,
            parse,
            exec,
            params: &[],
        }
    }
    vec![
        s(
            "download_models",
            "download_models [-dest=dir]",
            "AstroT Settings downloader: download and install the Cosmic Clarity AI4 model archive into the models directory",
            parse_download_models,
            exec_download_models,
        ),
        s(
            "download_astap",
            "download_astap",
            "AstroT Settings downloader: download the ASTAP D50 star database installer for this platform and launch it",
            parse_download_astap,
            exec_download_astap,
        ),
        s(
            "download_rar",
            "download_rar",
            "AstroT RAR dialog downloader: download the latest abberation_models ONNX from GitHub and store its path in core.rar_model",
            parse_download_rar,
            exec_download_rar,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rejects_positionals() {
        assert!(parse_download_models(&["nowhere".into()]).is_err());
        assert!(parse_download_models(&["-dest=/tmp/m".into()]).is_ok());
        assert!(parse_download_rar(&["x".into()]).is_err());
    }
}
