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

use std::sync::mpsc::channel;

use astrot_net::update::{self, Release, Verdict};
use egui::{Color32, RichText};
use serde_json::Value;

use crate::app::{AstroTApp, Pending};
use crate::session::LogLevel;
use crate::state::WindowKind;
use crate::theme::PALETTE;

/// What the suite knows about updates at this instant.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    /// Nothing asked yet.
    #[default]
    Idle,
    /// The feed is being read.
    Checking,
    /// The running build is the latest release.
    UpToDate { latest: String },
    /// A later release exists.
    Available(Box<Release>),
    /// The check failed (no connection, an unusable answer, offline mode).
    Failed(String),
    /// The package of this platform is being downloaded.
    Downloading { done: u64, total: u64, name: String },
    /// The package is on disk and matched the checksum the release publishes.
    Ready { path: String },
    /// The package could not be downloaded or did not match its checksum.
    DownloadFailed(String),
}

/// One message the worker sends to the interface.
#[derive(Debug)]
pub enum UpdateMsg {
    /// The check finished: either the release or the reason it failed.
    Checked(Result<Release, String>),
    /// Bytes arrived.
    Progress { done: u64, total: u64 },
    /// The package is on disk and verified, or the reason it is not.
    Downloaded(Result<String, String>),
}

impl UpdateState {
    /// True while a worker is busy, so the buttons of the window are disabled.
    pub fn busy(&self) -> bool {
        matches!(self, UpdateState::Checking | UpdateState::Downloading { .. })
    }
}

/// The package of this platform, if the release has one.
fn package_of(release: &Release) -> Option<(String, u64, String)> {
    update::platform_asset(release).map(|a| (a.name.clone(), a.size, a.url.clone()))
}

/// Reads the feed once. Runs on the worker thread.
fn fetch_release() -> Result<Release, String> {
    let body = astrot_net::fetch(&update::latest_release_api(), std::time::Duration::from_secs(20))?;
    update::parse_release(&body)
}

impl AstroTApp {
    /// Starts the check in a worker thread. `manual` says whether the user asked for it, which
    /// only changes the log line: an automatic check that finds nothing does not disturb.
    pub(crate) fn start_update_check(&mut self, manual: bool) {
        if self.update_state.busy() {
            return;
        }
        if !self.session.engine.online {
            self.update_state = UpdateState::Failed(self.tr("The session is offline.").to_string());
            self.session.log(LogLevel::Warning, "Update check skipped: the session is offline.".to_string());
            return;
        }
        self.update_state = UpdateState::Checking;
        if manual {
            self.session.log(LogLevel::Info, "Checking for updates...".to_string());
        }
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        let sender = tx.clone();
        let _ = std::thread::Builder::new().name("astrot-update-check".into()).spawn(move || {
            let _ = sender.send(UpdateMsg::Checked(fetch_release()));
        });
    }

    /// Starts the download of the package of the release the window is showing.
    pub(crate) fn start_update_download(&mut self) {
        let UpdateState::Available(release) = &self.update_state else { return };
        let Some(asset) = update::platform_asset(release).cloned() else {
            self.session.log(LogLevel::Warning, format!("This release publishes no package for this platform: {}", release.page));
            return;
        };
        let release = (**release).clone();
        self.update_state = UpdateState::Downloading { done: 0, total: 0, name: asset.name.clone() };
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        let _ = std::thread::Builder::new().name("astrot-update-download".into()).spawn(move || {
            let progress = tx.clone();
            let mut last = (0u64, 0u64);
            // Only a package whose SHA-256 is the one the release publishes is kept; a release
            // without the digest is refused before the download, a mismatch is deleted.
            let result = update::download_verified(
                &release,
                &asset,
                &update::download_dir(),
                std::time::Duration::from_secs(900),
                1 << 30,
                move |done, total| {
                    let total = total.unwrap_or(0);
                    // One message per megabyte: the interface redraws, a console does not scroll.
                    if done / (1 << 20) != last.0 / (1 << 20) || total != last.1 {
                        last = (done, total);
                        let _ = progress.send(UpdateMsg::Progress { done, total });
                    }
                },
            );
            let _ = tx.send(UpdateMsg::Downloaded(result.map(|package| package.path.to_string_lossy().into_owned())));
        });
    }

    /// Reads the messages of the worker and updates the state; called once per frame.
    pub(crate) fn pump_updates(&mut self) {
        let mut messages = Vec::new();
        if let Some(rx) = &self.update_rx {
            while let Ok(msg) = rx.try_recv() {
                messages.push(msg);
            }
        }
        for msg in messages {
            match msg {
                UpdateMsg::Checked(Ok(release)) => {
                    let current = env!("CARGO_PKG_VERSION");
                    match update::verdict(current, release.clone()) {
                        Verdict::UpToDate => {
                            self.update_state = UpdateState::UpToDate { latest: release.version.clone() };
                            self.session.log(LogLevel::Info, format!("AstroT {current} is up to date."));
                        }
                        Verdict::Available(_) => {
                            self.session.log(LogLevel::Success, format!("New version found: {}", release.version));
                            self.update_state = UpdateState::Available(Box::new(release));
                            if !self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Update)) {
                                self.state.add_window("Update Available", WindowKind::Update, [520.0, 430.0]);
                            }
                        }
                    }
                    self.update_rx = None;
                }
                UpdateMsg::Checked(Err(err)) => {
                    self.session.log(LogLevel::Warning, format!("Update check failed: {err}"));
                    self.update_state = UpdateState::Failed(err);
                    self.update_rx = None;
                }
                UpdateMsg::Progress { done, total } => {
                    if let UpdateState::Downloading { done: d, total: t, .. } = &mut self.update_state {
                        *d = done;
                        *t = total;
                    }
                }
                UpdateMsg::Downloaded(Ok(path)) => {
                    self.session.log(LogLevel::Success, format!("Update downloaded to {path} (checksum verified)"));
                    self.update_state = UpdateState::Ready { path };
                    self.update_rx = None;
                }
                UpdateMsg::Downloaded(Err(err)) => {
                    self.session.log(LogLevel::Warning, format!("Update download failed: {err}"));
                    self.update_state = UpdateState::DownloadFailed(err);
                    self.update_rx = None;
                }
            }
        }
    }

    /// The startup behaviour of TStar section 4.26: the welcome window, then the update check,
    /// each two seconds after the interface comes up, each governed by its own preference.
    pub(crate) fn startup_dialogs(&mut self, ctx: &egui::Context) {
        if !self.startup_dialogs_enabled || self.time < 2.0 {
            return;
        }
        if !self.welcome_shown && self.settings.show_welcome {
            self.welcome_shown = true;
            self.state.add_window("Welcome to AstroT", WindowKind::Welcome, [700.0, 520.0]);
            ctx.request_repaint();
        }
        if !self.update_started && self.settings.check_updates {
            self.update_started = true;
            self.start_update_check(false);
            ctx.request_repaint();
        }
        self.check_catalogue_server(ctx);
    }

    /// At startup, once: the server of the star catalogues is tried for a few seconds on a worker
    /// thread. Only a server that does not answer is reported.
    fn check_catalogue_server(&mut self, ctx: &egui::Context) {
        if !self.catalogue_ping_started {
            self.catalogue_ping_started = true;
            if self.session.engine.online {
                let (tx, rx) = channel();
                self.catalogue_ping = Some(rx);
                let repaint = ctx.clone();
                let _ = std::thread::Builder::new().name("astrot-catalogue-ping".into()).spawn(move || {
                    let answered = astrot_net::reachable(astrot_net::CATALOGUE_HOST, 443, astrot_net::CATALOGUE_PING_TIMEOUT);
                    let _ = tx.send(answered);
                    repaint.request_repaint();
                });
            }
        }
        let answer = self.catalogue_ping.as_ref().map(|rx| rx.try_recv());
        match answer {
            Some(Ok(true)) | Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => self.catalogue_ping = None,
            Some(Ok(false)) => {
                self.catalogue_ping = None;
                self.session.log(
                    LogLevel::Error,
                    format!(
                        "The star catalogue server ({}) does not answer: plate solving and the other tools that download catalogues may fail until it is back.",
                        astrot_net::CATALOGUE_HOST
                    ),
                );
            }
            _ => {}
        }
    }

    /// The welcome window (`WelcomeDialog`): the setup steps, the quick start and the switch that
    /// keeps it away.
    pub(crate) fn welcome_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let mut close = false;
        egui::Frame::NONE.fill(PALETTE.help_bg).inner_margin(12.0).show(ui, |ui| {
            // The scroll area leaves the room of the Close row below it.
            let room = (ui.available_height() - 40.0).max(60.0);
            egui::ScrollArea::vertical().id_salt(("welcome", id)).max_height(room).auto_shrink([false, false]).show(ui, |ui| {
                ui.label(RichText::new(self.tr("Welcome to AstroT")).size(22.0).strong().color(PALETTE.help_h1));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("AstroT {} - {}", env!("CARGO_PKG_VERSION"), self.tr("Astrophotography Processing Suite")))
                        .color(PALETTE.help_body),
                );
                ui.add_space(10.0);
                ui.label(
                    RichText::new(self.tr(
                        "AstroT is a complete astrophotography suite: the interface, the engine and every tool live in one application.",
                    ))
                    .italics()
                    .color(PALETTE.help_body),
                );
                ui.add_space(10.0);
                ui.label(RichText::new(self.tr("Preliminary Setup")).size(17.0).color(PALETTE.help_h2));
                for (title, text) in [
                    (
                        self.tr("AI models:"),
                        self.tr("open Settings, Models, and download the GraXpert and Cosmic Clarity bundles with the Update and Models buttons."),
                    ),
                    (
                        self.tr("Star catalog:"),
                        self.tr("download the ASTAP star database from Settings to enable plate solving and photometric calibration."),
                    ),
                    (
                        self.tr("External tools:"),
                        self.tr("set the execution paths of the AI tools in Settings so the AI dialogs can launch them."),
                    ),
                ] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(title).strong().color(PALETTE.help_h3));
                        ui.label(RichText::new(text).color(PALETTE.help_body));
                    });
                }
                ui.add_space(10.0);
                ui.label(RichText::new(self.tr("Quick Start Guide")).size(17.0).color(PALETTE.help_h2));
                for step in [
                    self.tr("Open a stacked image (FITS, XISF or TIFF) from Project, Open, or drop it on the workspace."),
                    self.tr("Solve the field (Process, Utilities, Plate Solving) to attach the sky coordinates."),
                    self.tr("Remove the light pollution gradient (Process, Background Extraction)."),
                    self.tr("Balance the colour (Process, Colour Calibration, SPCC or PCC)."),
                    self.tr("Stretch the image (Process, Stretch Tools, Histogram or GHS) and refine it with Curves."),
                    self.tr("Open Help & Tutorial from the sidebar for every tool and every command."),
                ] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("-").color(PALETTE.help_body));
                        ui.label(RichText::new(step).color(PALETTE.help_body));
                    });
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(self.tr("Help & Tutorial")).clicked() {
                        self.pending.push(Pending::Ui(crate::menus::UiAction::Help));
                    }
                    if ui.button(self.tr("Check for updates now")).clicked() {
                        self.start_update_check(true);
                    }
                });
                ui.add_space(6.0);
                let mut show = self.settings.show_welcome;
                if ui.checkbox(&mut show, self.tr("Do not show this welcome screen again")).changed() {
                    self.settings.show_welcome = !show;
                    if let Err(err) = self.settings.save() {
                        self.session.log(LogLevel::Warning, format!("the settings could not be saved: {err}"));
                    }
                }
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new(self.tr("Close")).color(Color32::WHITE))
                        .fill(PALETTE.help_close)
                        .min_size(egui::vec2(100.0, 0.0)),
                )
                .clicked()
            {
                close = true;
            }
        });
        if close {
            self.pending.push(Pending::CloseWindow(id));
        }
    }

    /// The update window (`UpdateDialog`): version, notes, package, and one button.
    pub(crate) fn update_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let mut close = false;
        egui::Frame::NONE.fill(PALETTE.help_bg).inner_margin(12.0).show(ui, |ui| {
            let state = self.update_state.clone();
            let current = env!("CARGO_PKG_VERSION");
            match state {
                UpdateState::Idle => {
                    ui.label(RichText::new(self.tr("Check for updates")).size(20.0).strong().color(PALETTE.help_h1));
                    ui.label(RichText::new(format!("{} {current}", self.tr("Running version:"))).color(PALETTE.help_body));
                    if ui.button(self.tr("Check for updates now")).clicked() {
                        self.start_update_check(true);
                    }
                }
                UpdateState::Checking => {
                    ui.label(RichText::new(self.tr("Checking for updates...")).size(18.0).color(PALETTE.help_h2));
                    ui.add(egui::Spinner::new());
                }
                UpdateState::UpToDate { latest } => {
                    ui.label(RichText::new(self.tr("AstroT is up to date")).size(20.0).strong().color(PALETTE.help_h1));
                    ui.label(RichText::new(format!("{} {current} ({latest})", self.tr("Running version:"))).color(PALETTE.help_body));
                    if ui.button(self.tr("Check again")).clicked() {
                        self.start_update_check(true);
                    }
                }
                UpdateState::Failed(err) => {
                    ui.label(RichText::new(self.tr("Update check failed")).size(20.0).strong().color(PALETTE.log_error));
                    ui.label(RichText::new(err).color(PALETTE.help_body));
                    if ui.button(self.tr("Check again")).clicked() {
                        self.start_update_check(true);
                    }
                }
                UpdateState::Available(release) => {
                    ui.label(
                        RichText::new(format!("{}: {}", self.tr("Update Available"), release.version))
                            .size(20.0)
                            .strong()
                            .color(PALETTE.help_h1),
                    );
                    ui.label(RichText::new(format!("{} {current}", self.tr("Running version:"))).color(PALETTE.help_body));
                    ui.label(RichText::new(self.tr("What's New:")).strong().color(PALETTE.help_h2));
                    egui::ScrollArea::vertical().id_salt(("update.notes", id)).max_height(190.0).show(ui, |ui| {
                        let notes = if release.notes.trim().is_empty() {
                            self.tr("The release has no notes.").to_string()
                        } else {
                            release.notes.clone()
                        };
                        ui.label(RichText::new(notes).monospace().color(PALETTE.help_body));
                    });
                    match package_of(&release) {
                        Some((name, size, _)) => {
                            ui.label(
                                RichText::new(format!("{} {} ({:.1} MB)", self.tr("Package:"), name, size as f64 / 1_048_576.0))
                                    .color(PALETTE.help_body),
                            );
                        }
                        None => {
                            ui.label(
                                RichText::new(self.tr("No package is published for this platform; open the release page."))
                                    .color(PALETTE.log_error),
                            );
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(self.tr("Update Now")).clicked() {
                            self.start_update_download();
                        }
                        if ui.button(self.tr("Release page")).clicked() {
                            let url = release.page.clone();
                            let _ = open_in_browser(&url);
                        }
                    });
                }
                UpdateState::Downloading { done, total, name } => {
                    ui.label(RichText::new(self.tr("Downloading update...")).size(18.0).color(PALETTE.help_h2));
                    let fraction = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                    ui.add(egui::ProgressBar::new(fraction).text(format!("{} / {} bytes", done, total)));
                    ui.label(RichText::new(name).monospace().color(PALETTE.help_body));
                }
                UpdateState::Ready { path } => {
                    ui.label(RichText::new(self.tr("Ready to Install")).size(20.0).strong().color(PALETTE.help_h1));
                    ui.label(RichText::new(path.clone()).monospace().color(PALETTE.help_body));
                    ui.label(
                        RichText::new(self.tr("The checksum of the package matches the one the release publishes."))
                            .color(PALETTE.help_body),
                    );
                    ui.label(
                        RichText::new(
                            self.tr("Close AstroT, then start the installer. The downloaded file stays in the folder shown above."),
                        )
                        .color(PALETTE.help_body),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(self.tr("Run the installer")).clicked() {
                            let launched = open_installer(std::path::Path::new(&path));
                            self.session.log(
                                if launched { LogLevel::Success } else { LogLevel::Warning },
                                if launched {
                                    "The installer of the update was started.".to_string()
                                } else {
                                    format!("The installer could not be started; run it manually: {path}")
                                },
                            );
                        }
                        if ui.button(self.tr("Open the folder")).clicked() {
                            let dir = std::path::Path::new(&path).parent().map(|p| p.to_path_buf());
                            if let Some(dir) = dir {
                                let _ = open_in_browser(&dir.to_string_lossy());
                            }
                        }
                    });
                }
                UpdateState::DownloadFailed(err) => {
                    ui.label(RichText::new(self.tr("Update download failed")).size(20.0).strong().color(PALETTE.log_error));
                    ui.label(RichText::new(err).color(PALETTE.help_body));
                    if ui.button(self.tr("Try again")).clicked() {
                        self.start_update_check(true);
                    }
                }
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new(self.tr("Close")).color(Color32::WHITE))
                        .fill(PALETTE.help_close)
                        .min_size(egui::vec2(100.0, 0.0)),
                )
                .clicked()
            {
                close = true;
            }
        });
        if close {
            self.pending.push(Pending::CloseWindow(id));
        }
    }
}

/// Opens a URL (or a folder) with the handler of the platform.
pub(crate) fn open_in_browser(target: &str) -> bool {
    #[cfg(target_os = "windows")]
    let spawned = std::process::Command::new("cmd").args(["/c", "start", "", target]).spawn();
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open").arg(target).spawn();
    spawned.is_ok()
}

/// Hands an installer to the system: the file itself on Windows, the opener elsewhere.
fn open_installer(path: &std::path::Path) -> bool {
    if cfg!(target_os = "windows") {
        return std::process::Command::new(path).spawn().is_ok();
    }
    open_in_browser(&path.to_string_lossy())
}

/// A short text for the status bar: the version and whether an update is waiting.
pub fn update_banner(state: &UpdateState) -> Option<String> {
    match state {
        UpdateState::Available(release) => Some(format!("AstroT {} available", release.version)),
        UpdateState::Ready { .. } => Some("Update ready to install".to_string()),
        _ => None,
    }
}

/// Reads a JSON document that the worker produced, for the headless control channel: the window
/// and the console expose the same fields.
pub fn state_json(state: &UpdateState) -> Value {
    match state {
        UpdateState::Idle => serde_json::json!({ "state": "idle" }),
        UpdateState::Checking => serde_json::json!({ "state": "checking" }),
        UpdateState::UpToDate { latest } => serde_json::json!({ "state": "up-to-date", "latest": latest }),
        UpdateState::Available(release) => serde_json::json!({
            "state": "available",
            "latest": release.version,
            "tag": release.tag,
            "page": release.page,
            "package": package_of(release).map(|(name, size, url)| serde_json::json!({ "name": name, "bytes": size, "url": url })),
        }),
        UpdateState::Failed(err) => serde_json::json!({ "state": "failed", "error": err }),
        UpdateState::Downloading { done, total, name } => {
            serde_json::json!({ "state": "downloading", "done": done, "total": total, "name": name })
        }
        UpdateState::Ready { path } => serde_json::json!({ "state": "ready", "path": path, "verified": true }),
        UpdateState::DownloadFailed(err) => serde_json::json!({ "state": "download-failed", "error": err }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Release {
        update::parse_release(
            r#"{"tag_name":"v9.9.9","name":"later","body":"notes","html_url":"https://example.invalid/r",
                "assets":[{"name":"AstroT-v9.9.9-x86_64-unknown-linux-gnu.tar.gz","size":7,"browser_download_url":"https://example.invalid/p"},
                          {"name":"SHA256SUMS.txt","size":9,"browser_download_url":"https://example.invalid/s"}]}"#,
        )
        .expect("a release")
    }

    #[test]
    fn the_busy_states_are_the_two_that_hold_a_worker() {
        assert!(UpdateState::Checking.busy());
        assert!(UpdateState::Downloading { done: 1, total: 2, name: "x".into() }.busy());
        assert!(!UpdateState::Idle.busy());
        assert!(!UpdateState::Available(Box::new(release())).busy());
        assert!(!UpdateState::Ready { path: "x".into() }.busy());
    }

    #[test]
    fn the_waiting_states_produce_a_banner() {
        assert!(update_banner(&UpdateState::Available(Box::new(release()))).is_some());
        assert!(update_banner(&UpdateState::Ready { path: "x".into() }).is_some());
        assert!(update_banner(&UpdateState::Idle).is_none());
    }

    #[test]
    fn the_state_of_the_window_reads_as_json_for_the_control_channel() {
        let available = state_json(&UpdateState::Available(Box::new(release())));
        assert_eq!(available.get("state").and_then(Value::as_str), Some("available"));
        assert_eq!(available.get("latest").and_then(Value::as_str), Some("9.9.9"));
        assert!(available.get("package").is_some());
        assert_eq!(state_json(&UpdateState::Idle).get("state").and_then(Value::as_str), Some("idle"));
    }

    #[test]
    fn the_update_folder_is_outside_the_repository() {
        let dir = update::download_dir();
        assert!(!dir.starts_with(env!("CARGO_MANIFEST_DIR")), "{}", dir.display());
    }
}
