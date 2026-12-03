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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it. The manifests it reads name the third-party projects
// that publish the model files, each under its own license.
// -----------------------------------------------------------------------------

//! The `models` command: the store of the AI model bundles of the suite.
//!
//! The store lives outside the repository (`$ASTROT_MODELS_DIR`, else
//! `<data>/AstroT/models`), one directory per bundle, and every file is checked against the size
//! and the SHA-256 of the manifest before it is moved into place.  The command is the only way
//! the suite fetches a model, so a user always sees what was downloaded, how big it is and
//! whether the bytes are the ones the manifest pins:
//!
//! ```text
//! models                     the bundles, their size, their license and their state
//! models list                the same, explicitly
//! models get graxpert        download and verify a bundle (resumes what is on disk)
//! models verify rar          re-check the bytes of an installed bundle
//! models remove cosmic-clarity   delete a bundle and its unfinished downloads
//! models dir                 the directory the store is rooted at
//! ```

use astrot_core::{Error, Result};
use astrot_net::models::{self, Bundle, Http, Policy, Status, Store};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

fn usage() -> &'static str {
    "models [list|status|get|verify|remove|dir] [bundle]"
}

/// The sub-commands of `models`.
const ACTIONS: &[&str] = &["list", "status", "get", "verify", "remove", "dir"];

fn parse_models(args: &[String]) -> Result<Value> {
    let positionals = words::positionals(args);
    if args.iter().any(|a| a.starts_with('-')) {
        return Err(words::usage_err(usage()));
    }
    let action = positionals.first().map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "list".into());
    if !ACTIONS.contains(&action.as_str()) {
        return Err(Error::param("models", format!("unknown sub-command `{action}`; use one of {}", ACTIONS.join(", "))));
    }
    let bundle = positionals.get(1).map(|s| s.to_ascii_lowercase());
    if positionals.len() > 2 {
        return Err(words::usage_err(usage()));
    }
    if action == "dir" && (bundle.is_some() || positionals.len() > 1) {
        return Err(words::usage_err(usage()));
    }
    if bundle.is_none() && matches!(action.as_str(), "get" | "verify" | "remove") {
        return Err(Error::param("models", format!("`models {action}` needs the identifier of a bundle; `models list` shows them")));
    }
    Ok(json!({ "action": action, "bundle": bundle }))
}

/// The bundle the user named, with an error that lists the ones the suite knows.
fn named(bundle: &str) -> Result<&'static Bundle> {
    models::bundle(bundle)
        .ok_or_else(|| Error::param("models", format!("unknown bundle `{bundle}`; the suite knows {}", models::ids().join(", "))))
}

/// Whether the Cosmic Clarity models were extracted: `download_models` removes the archive of the
/// bundle once its models are out, so the store alone no longer shows them.
fn extracted(bundle: &Bundle) -> bool {
    bundle.id == "cosmic-clarity"
        && std::fs::read_dir(models::cosmic_clarity_models_dir())
            .is_ok_and(|dir| dir.flatten().any(|f| f.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("onnx"))))
}

/// One human line for the state of a bundle.
fn describe(store: &Store, bundle: &Bundle) -> String {
    let size = bundle.bytes().map(|b| format!("{:.1} MB", b as f64 / 1_048_576.0)).unwrap_or_else(|| "unknown size".into());
    let state = match models::status(store, bundle) {
        Status::Missing if extracted(bundle) => "installed (models extracted, archive removed)".to_string(),
        Status::Installed(_) => "installed and verified".to_string(),
        Status::Missing => "not installed".to_string(),
        Status::Partial(b) => format!("partially downloaded ({b} bytes ready to resume)"),
        Status::Damaged(err) => format!("damaged: {err}"),
        Status::Unpinned => "not pinned in the manifest, cannot be downloaded".to_string(),
    };
    format!("{}: {} [{}] {} - {state}", bundle.id, bundle.title, bundle.provider.label(), size)
}

fn statuses(store: &Store) -> Value {
    Value::Array(
        models::BUNDLES
            .iter()
            .map(|b| {
                json!({
                    "id": b.id,
                    "title": b.title,
                    "provider": b.provider.label(),
                    "license": b.license,
                    "homepage": b.homepage,
                    "bytes": b.bytes(),
                    "files": b.downloads.len(),
                    "state": match models::status(store, b) {
                        Status::Missing if extracted(b) => "installed",
                        Status::Installed(_) => "installed",
                        Status::Missing => "missing",
                        Status::Partial(_) => "partial",
                        Status::Damaged(_) => "damaged",
                        Status::Unpinned => "unpinned",
                    },
                })
            })
            .collect(),
    )
}

fn exec_models(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let action = p.get("action").and_then(Value::as_str).unwrap_or("list");
    let store = Store::at_default();
    match action {
        "dir" => Ok(Outcome {
            messages: vec![format!("Model store: {}", store.root().display())],
            data: Some(json!({ "dir": store.root().to_string_lossy() })),
        }),
        "list" | "status" => {
            let mut messages: Vec<String> = models::BUNDLES.iter().map(|b| describe(&store, b)).collect();
            messages.push(format!("Store: {} ({} bytes)", store.root().display(), store.size()));
            Ok(Outcome { messages, data: Some(json!({ "dir": store.root().to_string_lossy(), "bundles": statuses(&store) })) })
        }
        "get" => {
            e.require_online("models")?;
            let bundle = named(p.get("bundle").and_then(Value::as_str).unwrap_or(""))?;
            let mut messages = vec![format!("{}: {}", bundle.id, bundle.title)];
            if models::status(&store, bundle) == Status::Installed(bundle.bytes().unwrap_or(0)) {
                messages.push(format!("Already installed and verified in {}", store.dir_of(bundle).display()));
                return Ok(Outcome { messages, data: Some(json!({ "id": bundle.id, "downloaded": false })) });
            }
            let transport = Http::default();
            let policy = Policy::default();
            let mut last_report = 0u64;
            let outcomes = models::download(&store, bundle, &transport, &policy, &mut |progress| {
                // One line every 64 MB: a console is not a progress bar.
                if progress.done / (64 << 20) > last_report {
                    last_report = progress.done / (64 << 20);
                    messages.push(format!("  {} of {} bytes", progress.done, progress.total.unwrap_or(0)));
                }
            })
            .map_err(|err| Error::param("models", format!("download of {} failed: {err}", bundle.id)))?;
            for outcome in &outcomes {
                messages.push(format!(
                    "  {} ({} bytes{}) from {}",
                    outcome.path.display(),
                    outcome.bytes,
                    if outcome.resumed_from > 0 { ", resumed" } else { "" },
                    outcome.url
                ));
            }
            let bytes: u64 = outcomes.iter().map(|o| o.bytes).sum();
            messages.push(format!("{} installed in {} ({} bytes, checksums verified)", bundle.id, store.dir_of(bundle).display(), bytes));
            Ok(Outcome { messages, data: Some(json!({ "id": bundle.id, "downloaded": true, "bytes": bytes })) })
        }
        "verify" => {
            let bundle = named(p.get("bundle").and_then(Value::as_str).unwrap_or(""))?;
            store.verify(bundle).map_err(|err| Error::param("models", format!("{}: {err}", bundle.id)))?;
            Ok(Outcome {
                messages: vec![format!("{}: every file matches the manifest", bundle.id)],
                data: Some(json!({ "id": bundle.id, "verified": true, "dir": store.dir_of(bundle).to_string_lossy() })),
            })
        }
        "remove" => {
            let bundle = named(p.get("bundle").and_then(Value::as_str).unwrap_or(""))?;
            store
                .remove(bundle)
                .map_err(|err| Error::param("models", format!("{}: cannot remove {}: {err}", bundle.id, store.dir_of(bundle).display())))?;
            Ok(Outcome {
                messages: vec![format!("{} removed from {}", bundle.id, store.dir_of(bundle).display())],
                data: Some(json!({ "id": bundle.id, "removed": true })),
            })
        }
        other => Err(Error::param("models", format!("unknown sub-command `{other}`"))),
    }
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "models",
        aliases: &[],
        usage: usage(),
        summary: "AI model store: list the pinned bundles (GraXpert, aberration remover, Cosmic Clarity), download and verify one, check or delete what is installed",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse: parse_models,
        exec: exec_models,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_the_subcommands_and_rejects_the_rest() {
        assert!(parse_models(&[]).is_ok());
        assert!(parse_models(&["list".into()]).is_ok());
        assert!(parse_models(&["get".into(), "graxpert".into()]).is_ok());
        assert!(parse_models(&["get".into()]).is_err());
        assert!(parse_models(&["remove".into(), "nope".into()]).is_ok());
        assert!(parse_models(&["frobnicate".into()]).is_err());
        assert!(parse_models(&["dir".into(), "graxpert".into()]).is_err());
        assert!(parse_models(&["-x".into()]).is_err());
    }

    #[test]
    fn an_unknown_bundle_names_the_ones_of_the_manifest() {
        let err = named("definitely-not-a-bundle").expect_err("the identifier is not in the manifest");
        let text = err.to_string();
        assert!(text.contains("graxpert"), "{text}");
        assert!(text.contains("rar"), "{text}");
        assert!(text.contains("cosmic-clarity"), "{text}");
    }

    #[test]
    fn the_listing_of_a_fresh_store_says_nothing_is_installed() {
        let root = std::env::temp_dir().join(format!("astrot-models-listing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::new(&root);
        let listing = statuses(&store);
        let items = listing.as_array().expect("an array");
        assert_eq!(items.len(), models::BUNDLES.len());
        for item in items {
            assert_eq!(item.get("state").and_then(Value::as_str), Some("missing"));
            assert!(item.get("bytes").and_then(Value::as_u64).is_some());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
