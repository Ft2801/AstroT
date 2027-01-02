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

//! The questions the reference asks with `QMessageBox` before something is lost: the close of an image
//! with unsaved changes or in use by a tool (`CustomMdiSubWindow::canClose`), and the exit of the
//! application (`MainWindow::closeEvent`: "Are you sure you want to exit?", then the workspace
//! project, then every image with unsaved changes).

use egui::{Color32, RichText, Vec2};

use crate::app::AstroTApp;
use crate::state::WindowKind;

/// An answer of a message box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Save,
    Discard,
    Cancel,
    Ok,
    /// "Open WebObs" of the AAVSO export.
    OpenWebObs,
    /// "Close" of a question that can only be declined.
    Close,
    PlateSolve,
    ContinueAnyway,
    Recover,
    Later,
    /// The steps after a changed one: made again, in a copy of the image, or removed.
    RepeatSteps,
    NewImage,
    RemoveSteps,
}

impl Answer {
    fn label(self) -> &'static str {
        match self {
            Answer::Yes => "Yes",
            Answer::No => "No",
            Answer::Save => "Save",
            Answer::Discard => "Discard",
            Answer::Cancel => "Cancel",
            Answer::Ok => "OK",
            Answer::OpenWebObs => "Open WebObs",
            Answer::Close => "Close",
            Answer::PlateSolve => "Plate Solving",
            Answer::ContinueAnyway => "Continue Anyway",
            Answer::Recover => "Recover",
            Answer::Later => "Later",
            Answer::RepeatSteps => "Repeat Them",
            Answer::NewImage => "On a New Image",
            Answer::RemoveSteps => "Remove Them",
        }
    }
}

/// What the question is about, and so what its answer does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Topic {
    /// "Unsaved Changes" of the image of a window that is being closed.
    CloseImage(u64),
    /// A message that only informs ("View in use").
    Notice,
    /// "Are you sure you want to exit?"
    Exit,
    /// "Color Profile Mismatch" of a document just opened.
    ProfileMismatch(u64),
    /// "Workspace project modified" before a step of the Project menu (or the exit).
    ProjectSave(crate::workspace::ProjectStep),
    /// "Unsaved Changes" of the images still to ask about before the workspace closes.
    ProjectCloseImages(crate::workspace::ProjectStep, Vec<u64>),
    /// "Project is Empty": the project file and the step that waits for the save.
    ProjectSaveEmpty(String, Option<crate::workspace::ProjectStep>),
    /// "Select a project to delete:" with the names of the projects.
    ProjectDeletePick(Vec<String>),
    /// "Confirm Deletion" of a project (its name, the file of the project that was open).
    ProjectDelete(String, String),
    /// The project files that point to the deleted project.
    ProjectDeleteFiles(String, Vec<String>),
    /// "Missing source images" of the project being opened (its file).
    ProjectRelink(String),
    /// "Unsaved Changes" of the images still to ask about while exiting.
    ExitImages(Vec<u64>),
    /// Run the command line on a worker once the user agrees (the downloads).
    RunLine(String),
    /// The plate solution of `doc` does not fit its stars, found by the calibration of `window`.
    WrongSolution { window: u64, doc: u64 },
    /// What happens to the steps after one that has been changed in the history.
    LaterSteps,
    /// The unsaved images of a session that crashed.
    Recovery,
    /// The download of the AI runtime and of the models of Cosmic Clarity.
    CosmicDownload,
    /// The download of the AI components the setup leaves out.
    AiDownload,
    /// Open the page in the browser of the system once the user agrees.
    OpenUrl(String),
}

/// The question a download entry of the menus asks before it runs, if `command` is one.
pub fn download_question(command: &str) -> Option<&'static str> {
    match command {
        "download_astap" => Some(
            "This downloads the installer of the ASTAP D50 star database (about 870 MB) and starts it when the download ends. Do you want to continue?",
        ),
        "download_rar" => Some("This downloads the model of the Aberration Remover from the internet. Do you want to continue?"),
        _ => None,
    }
}

/// A `QMessageBox`: title, text, buttons (the first is the default one, taken by Enter; Escape
/// takes the last).
#[derive(Debug, Clone)]
pub struct MessageBox {
    pub title: String,
    pub text: String,
    pub buttons: Vec<Answer>,
    pub topic: Topic,
}

impl AstroTApp {
    /// The close button of a window (`animateClose`, which asks `canClose` first): an image
    /// a tool is working on cannot close, an image with unsaved changes asks before it does.
    pub fn request_close_window(&mut self, id: u64) {
        if self.message_box.is_some() {
            return;
        }
        if let Some(WindowKind::Image { doc }) = self.state.window(id).map(|w| w.kind.clone()) {
            // Only the tool in use, the front-most one, holds its image: the tools left open
            // behind it turn to the next image when this one closes.
            let tool = self.state.windows.iter().rev().find(|w| matches!(w.kind, WindowKind::Tool { .. })).and_then(|w| match &w.kind {
                WindowKind::Tool { command, target: Some(t), .. } if *t == doc => Some(crate::dialogs::tool_title(command)),
                _ => None,
            });
            if let Some(tool) = tool {
                self.message_box = Some(MessageBox {
                    title: self.tr("View in use").to_string(),
                    text: crate::l10n::t(
                        "This view is currently in use by the '%1' tool. Please close the tool or select different views before closing this image.",
                    )
                    .replace("%1", crate::l10n::t(&tool)),
                    buttons: vec![Answer::Ok],
                    topic: Topic::Notice,
                });
                return;
            }
            if self.session.is_modified(doc) {
                let title = self.state.window(id).map(|w| w.title.clone()).unwrap_or_default();
                self.message_box = Some(MessageBox {
                    title: self.tr("Unsaved Changes").to_string(),
                    text: crate::l10n::t("The image '%1' has unsaved changes. Do you want to close it?").replace("%1", &title),
                    buttons: vec![Answer::Yes, Answer::No],
                    topic: Topic::CloseImage(id),
                });
                return;
            }
        }
        self.closing.entry(id).or_insert(self.time);
    }

    /// The close of the main window (`MainWindow::closeEvent`): the questions come one after
    /// the other, and only once every one is answered does the window fade out.
    pub fn request_exit(&mut self) {
        if self.message_box.is_some() || self.exit_confirmed {
            return;
        }
        self.message_box = Some(MessageBox {
            title: self.tr("Exit AstroT").to_string(),
            // A tool, a script or a stacking still working stops with AstroT: the question says so.
            text: if self.engine_busy() {
                self.tr("An operation is still running and will be stopped. Are you sure you want to exit?").to_string()
            } else {
                self.tr("Are you sure you want to exit?").to_string()
            },
            buttons: vec![Answer::Yes, Answer::No],
            topic: Topic::Exit,
        });
    }

    /// Whether every question of the exit has been answered: the host can close the window.
    pub fn exit_confirmed(&self) -> bool {
        self.exit_confirmed
    }

    fn project_pref(&self, key: &str) -> String {
        self.session.engine.prefs.get(&format!("project.{key}")).cloned().unwrap_or_default()
    }

    /// The images still to ask about while exiting, in the order they were opened.
    pub(crate) fn exit_after_project(&mut self, left: Vec<u64>) {
        self.exit_images(left);
    }

    fn exit_images(&mut self, mut left: Vec<u64>) {
        while let Some(id) = left.first().copied() {
            left.remove(0);
            let Some(WindowKind::Image { doc }) = self.state.window(id).map(|w| w.kind.clone()) else { continue };
            if !self.session.is_modified(doc) {
                continue;
            }
            let title = self.state.window(id).map(|w| w.title.clone()).unwrap_or_default();
            self.message_box = Some(MessageBox {
                title: self.tr("Unsaved Changes").to_string(),
                text: crate::l10n::t("The image '%1' has unsaved changes. Do you want to close it?").replace("%1", &title),
                buttons: vec![Answer::Yes, Answer::No],
                topic: Topic::ExitImages(left),
            });
            return;
        }
        self.exit_confirmed = true;
        self.session.log(crate::session::LogLevel::Info, "Exiting AstroT...");
        // The update the user asked to install starts once AstroT is about to close.
        if let Some(package) = self.installer_on_exit.take().filter(|_| self.system_open_enabled) {
            match astrot_net::update::hand_over(std::path::Path::new(&package)) {
                Ok(_) => self.session.log(crate::session::LogLevel::Success, "The installer of the update was started."),
                Err(err) => self
                    .session
                    .log(crate::session::LogLevel::Warning, format!("The installer could not be started; run it manually: {err}")),
            }
        }
    }

    fn answered(&mut self, topic: Topic, answer: Answer) {
        match (topic, answer) {
            (Topic::RunLine(line), Answer::Yes) => {
                self.pending.push(crate::app::Pending::ExecLine(line));
            }
            (Topic::OpenUrl(url), Answer::OpenWebObs) => {
                // webbrowser.open: the browser of the system
                #[cfg(windows)]
                let opened = std::process::Command::new("explorer").arg(&url).spawn();
                #[cfg(target_os = "macos")]
                let opened = std::process::Command::new("open").arg(&url).spawn();
                #[cfg(all(unix, not(target_os = "macos")))]
                let opened = std::process::Command::new("xdg-open").arg(&url).spawn();
                if let Err(e) = opened {
                    self.session.log(crate::session::LogLevel::Warning, format!("Could not open {url}: {e}"));
                }
            }
            (Topic::WrongSolution { doc, .. }, Answer::PlateSolve) => {
                if let Some(window) = self.state.image_window_of(doc) {
                    self.state.activate(window);
                }
                self.pending.push(crate::app::Pending::OpenTool("platesolve".into()));
            }
            (Topic::WrongSolution { window, .. }, Answer::ContinueAnyway) => {
                if let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(window).map(|w| &mut w.kind) {
                    values["nocheck"] = serde_json::json!(true);
                    self.pending.push(crate::app::Pending::ApplyTool(window));
                }
            }
            (Topic::CloseImage(id), Answer::Yes) => {
                self.closing.entry(id).or_insert(self.time);
            }
            (Topic::Exit, Answer::Yes) => {
                // `maybeSaveWorkspaceProject`: only an open project with changes asks.
                self.project_menu(crate::workspace::ProjectStep::Exit);
            }
            (Topic::ProjectSave(step), answer) => self.project_save_answered(step, answer),
            (Topic::ProjectCloseImages(step, left), Answer::Yes) => self.project_close_all(step, left),
            (Topic::ProjectSaveEmpty(file, after), answer) => self.project_save_empty_answered(file, after, answer),
            (Topic::ProjectDeletePick(names), Answer::Ok) => {
                if let Some(name) = names.get(self.project_pick).cloned() {
                    self.project_delete_picked(name);
                }
            }
            (Topic::ProjectDelete(name, file), Answer::Yes) => self.project_delete_confirmed(name, file),
            (Topic::ProjectDeleteFiles(name, files), answer) => self.project_delete_files_answered(name, files, answer),
            (Topic::ProjectRelink(file), answer) => self.project_relink_answered(file, answer),
            (Topic::ExitImages(left), Answer::Yes) => self.exit_images(left),
            // Staying in AstroT also leaves the update for later.
            (Topic::Exit | Topic::ExitImages(_), Answer::No | Answer::Cancel) => self.installer_on_exit = None,
            (Topic::CosmicDownload, answer) => self.cosmic_download_answered(answer),
            (Topic::AiDownload, answer) => self.ai_download_answered(answer),
            (Topic::LaterSteps, answer) => self.later_steps_answered(answer),
            (Topic::Recovery, answer) => self.recovery_answered(answer),
            (Topic::ProfileMismatch(doc), Answer::Yes) => self.convert_to_workspace(doc),
            _ => {}
        }
    }

    /// `MainWindow::checkAndHandleColorProfile` on an image just opened: when its embedded
    /// profile describes another colour space than the workspace one, "Always" converts it,
    /// "Ask" asks, "Never" leaves it. The spaces are compared on their colorimetry (the reference compared
    /// the profiles and missed equal spaces written differently, or different ones with the same
    /// name).
    pub fn check_color_profile(&mut self, doc: u64) {
        let mode = self.settings.auto_conversion.clone();
        if mode == "Never" {
            return;
        }
        let Some(bytes) = self.session.doc(doc).and_then(|d| d.image.meta.icc_profile.clone()) else { return };
        if self.session.doc(doc).is_some_and(|d| d.image.channels() != 3) {
            return;
        }
        let Some(image_profile) = astrot_color::icc::from_bytes(&bytes) else {
            self.session
                .log(crate::session::LogLevel::Warning, "The embedded color profile could not be read; the image is shown as it is.");
            return;
        };
        let workspace = self.workspace_profile_name();
        let Some(target) = astrot_color::icc::builtin(&workspace) else { return };
        if astrot_color::icc::same_space(&image_profile, &target) {
            return;
        }
        let name = astrot_color::icc::description(&image_profile).unwrap_or_else(|| self.tr("Unknown").to_string());
        let title = self.session.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
        if mode == "Always" {
            self.convert_to_workspace(doc);
            self.session.log(
                crate::session::LogLevel::Success,
                crate::l10n::t("Auto-converted image '%1' to workspace profile.").replace("%1", &title),
            );
            self.show_console_temporarily(2.0);
            return;
        }
        // one question at a time: the next image asks when this one has its answer
        if self.message_box.is_some() {
            self.profile_questions.push_back(doc);
            return;
        }
        self.message_box = Some(MessageBox {
            title: self.tr("Color Profile Mismatch").to_string(),
            text: crate::l10n::t(
                "The image '%1' has a color profile (%2) that differs from the workspace profile (%3). Would you like to convert it to the workspace profile?",
            )
            .replace("%1", &title)
            .replace("%2", &name)
            .replace("%3", &workspace),
            buttons: vec![Answer::Yes, Answer::No],
            topic: Topic::ProfileMismatch(doc),
        });
    }

    /// The name the engine knows the workspace profile under ("sRGB", "AdobeRGB", "ProPhotoRGB",
    /// "LinearRGB" is linear sRGB).
    pub(crate) fn workspace_profile_name(&self) -> String {
        match self.settings.workspace_profile.as_str() {
            "LinearRGB" => "sRGBLinear".to_string(),
            other => other.replace(' ', ""),
        }
    }

    fn convert_to_workspace(&mut self, doc: u64) {
        let profile = self.workspace_profile_name();
        let title = self.session.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
        match self.session.apply(doc, "icc_convert_to", &serde_json::json!({"profile": profile, "intent": null})) {
            Ok(_) => {
                self.session.log(
                    crate::session::LogLevel::Success,
                    crate::l10n::t("Converted image '%1' to workspace profile.").replace("%1", &title),
                );
                self.show_console_temporarily(2.0);
            }
            Err(e) => {
                self.session.log(crate::session::LogLevel::Error, format!("{title}: {}", crate::dialogs::plain_error(&e.to_string())))
            }
        }
    }

    /// The images, their histories and the windows of the workspace as one number.
    pub(crate) fn project_layout(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for d in &self.session.docs {
            (d.id, d.revision, d.history.len()).hash(&mut h);
        }
        for w in &self.state.windows {
            w.id.hash(&mut h);
            for v in w.rect {
                v.to_bits().hash(&mut h);
            }
            (w.shaded, w.maximized).hash(&mut h);
        }
        h.finish()
    }

    /// `markWorkspaceProjectDirty`: while a workspace project is open, a change of an image,
    /// of its history or of the layout of the windows marks the project as modified; the save,
    /// the open and the new project of the engine mark it clean again.
    pub(crate) fn track_project_changes(&mut self) {
        if self.project_pref("active") != "1" {
            self.project_baseline = None;
            return;
        }
        if self.project_job.is_some() {
            return;
        }
        let sig = self.project_layout();
        let clean = self.project_pref("dirty") != "1";
        match self.project_baseline {
            None => self.project_baseline = Some((sig, false)),
            // The engine wrote the project (or opened another one): this is the new baseline.
            Some((_, true)) if clean => self.project_baseline = Some((sig, false)),
            Some((base, false)) if sig != base => {
                self.session.engine.prefs.insert("project.dirty".into(), "1".into());
                self.project_baseline = Some((base, true));
            }
            _ => {}
        }
    }

    /// The "Save Mask" input: a name keeps the mask for Apply Mask, no name or Cancel only
    /// leaves it on its image.
    pub(crate) fn mask_name_ui(&mut self, ctx: &egui::Context) {
        let Some((doc, mut name)) = self.mask_name.take() else { return };
        let mut done: Option<bool> = None;
        let modal = crate::qt::modal(ctx, "astrot.mask_name").show(ctx, |ui| {
            ui.set_width(420.0);
            crate::qt::style(ui);
            ui.label(RichText::new(crate::l10n::t("Save Mask")).strong().color(Color32::WHITE));
            ui.add_space(8.0);
            ui.label(RichText::new(crate::l10n::t("Enter a name to save this mask:")).color(Color32::WHITE));
            ui.add_space(4.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut name).hint_text(crate::examples::shown("stars")).desired_width(ui.available_width() - 8.0),
            );
            self.note_rect("maskname.name", r.rect);
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            ui.add_space(12.0);
            crate::qt::row(ui, |ui| {
                crate::qt::right(ui, |ui| {
                    for (label, key, answer) in [("Cancel", "maskname.cancel", false), ("OK", "maskname.ok", true)] {
                        let text = RichText::new(crate::l10n::t(label)).color(Color32::WHITE);
                        let r = ui.add(egui::Button::new(text).min_size(Vec2::new(75.0, 24.0)));
                        self.note_rect(key, r.rect);
                        if r.clicked() {
                            done = Some(answer);
                        }
                    }
                });
            });
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                done = Some(true);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                done = Some(false);
            }
        });
        match done.or_else(|| modal.should_close().then_some(false)) {
            Some(true) => self.pending.push(crate::app::Pending::SaveMaskName { doc, name: name.trim().to_string() }),
            Some(false) => {}
            None => self.mask_name = Some((doc, name)),
        }
    }

    /// The open message box, modal over the whole window.
    pub(crate) fn message_box_ui(&mut self, ctx: &egui::Context) {
        self.poll_cosmic_plan(ctx);
        self.poll_ai_download(ctx);
        let Some(mb) = self.message_box.clone() else { return };
        let mut chosen: Option<Answer> = None;
        let modal = crate::qt::modal(ctx, "astrot.message_box").show(ctx, |ui| {
            ui.set_width(420.0);
            crate::qt::style(ui);
            ui.label(RichText::new(&mb.title).strong().color(Color32::WHITE));
            ui.add_space(8.0);
            ui.label(RichText::new(&mb.text).color(Color32::WHITE));
            // `QInputDialog::getItem`: the list of the projects.
            if let Topic::ProjectDeletePick(names) = &mb.topic {
                ui.add_space(6.0);
                let shown = names.get(self.project_pick).cloned().unwrap_or_default();
                let shown = crate::qt::elide(ui, &shown, ui.available_width() - 40.0);
                egui::ComboBox::from_id_salt("astrot.project_pick").width(ui.available_width()).selected_text(shown).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        crate::qt::menu_pick(ui, &mut self.project_pick, i, n);
                    }
                });
            }
            ui.add_space(12.0);
            let buttons = |ui: &mut egui::Ui| {
                for answer in mb.buttons.iter().rev() {
                    let r = ui.add(
                        egui::Button::new(RichText::new(crate::l10n::t(answer.label())).color(Color32::WHITE))
                            .min_size(Vec2::new(75.0, 24.0)),
                    );
                    self.note_rect(&format!("msgbox.{}", answer.label().to_ascii_lowercase()), r.rect);
                    if r.clicked() {
                        chosen = Some(*answer);
                    }
                }
            };
            crate::qt::row(ui, |ui| crate::qt::right(ui, buttons));
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                chosen = mb.buttons.first().copied();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                chosen = mb.buttons.last().copied();
            }
        });
        if modal.should_close() && chosen.is_none() {
            chosen = mb.buttons.last().copied();
        }
        if let Some(answer) = chosen {
            self.message_box = None;
            self.answered(mb.topic, answer);
            while self.message_box.is_none() {
                let Some(doc) = self.profile_questions.pop_front() else { break };
                self.check_color_profile(doc);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn app_with_image() -> (AstroTApp, u64, u64) {
        let mut app = AstroTApp::new().without_splash();
        let img = astrot_core::Image::from_planar(16, 12, 1, vec![0.2; 16 * 12]).unwrap();
        // An image opened from its file: unchanged until a tool changes it.
        let doc = app.session.add_image("m42", img, Some(std::path::PathBuf::from("m42.fit")));
        let win = app.show_doc(doc);
        (app, doc, win)
    }

    /// An image a tool created, with no file behind it, asks before it closes.
    #[test]
    fn a_new_image_without_a_file_asks_before_it_closes() {
        let mut app = AstroTApp::new().without_splash();
        let img = astrot_core::Image::from_planar(16, 12, 1, vec![0.2; 16 * 12]).unwrap();
        let doc = app.session.add_image("m42_recomposed", img, None);
        let win = app.show_doc(doc);
        app.request_close_window(win);
        assert!(app.message_box.is_some(), "the new image asks to be kept");
    }

    #[test]
    fn an_unchanged_image_closes_without_a_question() {
        let (mut app, _, win) = app_with_image();
        app.request_close_window(win);
        assert!(app.message_box.is_none());
        assert!(app.closing.contains_key(&win));
    }

    #[test]
    fn an_image_with_unsaved_changes_asks_before_it_closes() {
        let (mut app, doc, win) = app_with_image();
        app.session
            .apply(doc, "asinh", &serde_json::json!({"beta": 10.0, "offset": 0.0, "human_luminance": false, "clip_mode": "RgbBlend"}))
            .unwrap();
        assert!(app.session.is_modified(doc));
        app.request_close_window(win);
        let mb = app.message_box.take().unwrap();
        assert_eq!(mb.topic, Topic::CloseImage(win));
        assert!(!app.closing.contains_key(&win));
        app.answered(mb.topic, Answer::No);
        assert!(!app.closing.contains_key(&win), "No keeps the image");
        app.request_close_window(win);
        let mb = app.message_box.take().unwrap();
        app.answered(mb.topic, Answer::Yes);
        assert!(app.closing.contains_key(&win));
    }

    #[test]
    fn the_exit_asks_once_and_then_for_every_unsaved_image() {
        let (mut app, doc, _) = app_with_image();
        app.request_exit();
        let mb = app.message_box.take().unwrap();
        assert_eq!(mb.topic, Topic::Exit);
        app.answered(Topic::Exit, Answer::No);
        assert!(!app.exit_confirmed());
        app.session
            .apply(doc, "asinh", &serde_json::json!({"beta": 10.0, "offset": 0.0, "human_luminance": false, "clip_mode": "RgbBlend"}))
            .unwrap();
        app.request_exit();
        let mb = app.message_box.take().unwrap();
        app.answered(mb.topic, Answer::Yes);
        let mb = app.message_box.take().unwrap();
        assert!(matches!(mb.topic, Topic::ExitImages(_)), "{:?}", mb.topic);
        app.answered(mb.topic, Answer::Yes);
        assert!(app.exit_confirmed());
    }

    #[test]
    fn saving_makes_the_image_clean_again() {
        let (mut app, doc, _) = app_with_image();
        app.session
            .apply(doc, "asinh", &serde_json::json!({"beta": 10.0, "offset": 0.0, "human_luminance": false, "clip_mode": "RgbBlend"}))
            .unwrap();
        let dir = std::env::temp_dir().join(format!("astrot_msgbox_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        app.session.save(doc, &dir.join("m42.fit")).unwrap();
        assert!(!app.session.is_modified(doc));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
