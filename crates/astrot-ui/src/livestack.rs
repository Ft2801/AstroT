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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The Live Stacking window: a folder is watched, every new frame that has finished writing is
//! calibrated, registered on the first one and added to the running stack by the engine's
//! `start_ls -watch_files` session, on a worker thread so the interface keeps answering. The
//! window never scans the folder itself: it runs `Engine::run_live_session` (the polling loop
//! built on `poll_live_stack`, the one the CLI runs too) and follows it through the
//! `LiveStackControl` of the engine, publishing the running stack as the frames arrive. The
//! stack shows in its own image window and grows with every frame.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::state::WindowKind;

/// What the Live Stacking window holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveStackForm {
    /// The folder the camera writes its frames to.
    pub folder: String,
    pub dark: String,
    pub flat: String,
    /// Let the registration rotate the frames as well as shift them (`start_ls -rotate`).
    pub rotate: bool,
    pub running: bool,
    pub frames: usize,
    pub rejected: usize,
    /// The file stacked last.
    pub last: String,
    /// The messages of the session, newest last.
    pub log: Vec<String>,
    /// The image window document of the stack.
    pub doc: Option<u64>,
}

/// The image the loop published on the last tick (the stack it is building).
type SharedImage = Arc<Mutex<Option<astrot_core::Image>>>;

/// What the worker hands back: the engine of the session (with the running stack as its
/// image), the image it shares while it runs and the result of the session.
type Job = std::thread::JoinHandle<(astrot_engine::Engine, SharedImage, Result<(astrot_core::Image, Vec<String>), String>)>;

/// The worker side of a Live Stacking window: the background loop of the engine.
#[derive(Default)]
pub(crate) struct LiveRun {
    /// The stop/progress handle of the session (the same `Arc` the engine owns).
    control: Option<Arc<astrot_engine::LiveStackControl>>,
    job: Option<Job>,
    /// The stack as the loop last published it, taken by the window on its next tick.
    shared: SharedImage,
}

impl LiveRun {
    /// Stop the session now: the loop closes the engine and the poll is taken back on the
    /// next tick (the window keeps answering while a frame is processed).
    fn stop_now(&mut self) {
        if let Some(c) = &self.control {
            c.request_stop();
        }
    }

    /// The frames, refused frames and last error of the session, from its control.
    fn progress(&self) -> (usize, usize, Option<String>) {
        match &self.control {
            Some(c) => (c.frames(), c.rejected(), c.error()),
            None => (0, 0, None),
        }
    }

    /// The stack published by the loop since the last tick, if it changed.
    fn current_stack(&self) -> Option<astrot_core::Image> {
        self.shared.lock().ok().and_then(|mut g| g.take())
    }
}

impl AstroTApp {
    /// The reference `Live Stacking...`: the window opens once.
    pub(crate) fn open_live_stacking(&mut self) {
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::LiveStack(_))).map(|w| w.id) {
            self.state.activate(existing);
            return;
        }
        self.state.add_window("Live Stacking", WindowKind::LiveStack(Box::default()), [560.0, 476.0]);
    }

    /// A path row of the window: the text and its Browse button (`key` of the picker).
    fn live_path_row(&mut self, ui: &mut egui::Ui, id: u64, label: &str, value: &mut String, key: &str) {
        use crate::qt;
        qt::row(ui, |ui| {
            ui.add_sized([96.0, qt::ROW_H], egui::Label::new(crate::l10n::t(label)));
            let w = (ui.available_width() - qt::button_room(ui, "Browse...") - 4.0).max(80.0);
            ui.add_sized([w, qt::ROW_H], egui::TextEdit::singleline(value).margin(egui::Margin::symmetric(4, 3)));
            if qt::button(ui, "Browse...", false).clicked() {
                self.pending.push(Pending::PickToolFile { window: id, key: key.to_string() });
            }
        });
    }

    pub(crate) fn live_stacking_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        use crate::qt;
        let Some(WindowKind::LiveStack(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        qt::style(ui);
        let busy = f.running;
        let (mut start, mut stop, mut save, mut close) = (false, false, false, false);
        ui.add_enabled_ui(!busy, |ui| {
            qt::group(ui, crate::l10n::t("Watch Folder"), |ui| {
                let mut folder = f.folder.clone();
                self.live_path_row(ui, id, "Folder:", &mut folder, "live_folder_dir");
                f.folder = folder;
            });
            qt::group(ui, crate::l10n::t("Calibration"), |ui| {
                let (mut dark, mut flat) = (f.dark.clone(), f.flat.clone());
                self.live_path_row(ui, id, "Master dark:", &mut dark, "live_dark");
                self.live_path_row(ui, id, "Master flat:", &mut flat, "live_flat");
                (f.dark, f.flat) = (dark, flat);
            });
            qt::group(ui, crate::l10n::t("Registration"), |ui| {
                qt::check(ui, &mut f.rotate, "Allow rotation (field rotation, meridian flip)");
            });
        });
        qt::group(ui, crate::l10n::t("Status"), |ui| {
            qt::row(ui, |ui| {
                qt::label(ui, &format!("{} {}", crate::l10n::t("Frames stacked:"), f.frames));
                ui.add_space(24.0);
                qt::label(ui, &format!("{} {}", crate::l10n::t("Rejected:"), f.rejected));
                ui.add_space(24.0);
                let state = if f.running { "Watching..." } else { "Stopped" };
                ui.label(egui::RichText::new(crate::l10n::t(state)).color(if f.running {
                    qt::HIGHLIGHT
                } else {
                    egui::Color32::from_gray(150)
                }));
            });
            if !f.last.is_empty() {
                qt::name_label(ui, &crate::l10n::t_dyn(&format!("Last frame: {}", f.last)));
            }
            egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(6).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("live.log", id))
                    .max_height(110.0)
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in &f.log {
                            ui.label(
                                egui::RichText::new(crate::l10n::t(line))
                                    .monospace()
                                    .size(crate::theme::TEXT)
                                    .color(egui::Color32::from_gray(200)),
                            );
                        }
                    });
            });
        });
        ui.add_space(qt::SPACING);
        qt::row(ui, |ui| {
            if f.running {
                // Stop answers while the session runs: the settings above are what `busy` locks
                stop = qt::button(ui, "Stop", false).clicked();
            } else {
                start = qt::button(ui, "Start", false).clicked();
            }
            ui.add_enabled_ui(f.doc.is_some_and(|d| self.session.doc(d).is_some()), |ui| {
                save = qt::button(ui, "Save Stack...", false).clicked();
            });
            qt::right(ui, |ui| close = qt::button(ui, "Close", false).clicked());
        });
        if start {
            self.live_start(id, &mut f);
        }
        if stop {
            if let Some(run) = self.live_runs.get_mut(&id) {
                run.stop_now();
            }
            f.log.push("Stopping live stacking...".into());
        }
        if save && let Some(doc) = f.doc {
            if let Some(win) = self.state.image_window_of(doc) {
                self.state.activate(win);
            }
            self.pending.push(Pending::Ui(crate::menus::UiAction::SaveFile));
        }
        self.live_tick(id, &mut f);
        if f.running {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        if close {
            self.live_runs.remove(&id);
            self.pending.push(Pending::CloseWindow(id));
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::LiveStack(f);
        }
    }

    /// Start: a new session with the masters and the rotation of the window; the frames already
    /// in the folder are stacked first, then each one that arrives. The engine's polling loop
    /// (`start_ls -watch_files` + `run_live_session`) runs on a worker thread with a copy of the
    /// engine; its `LiveStackControl` carries the progress and the stop request.
    fn live_start(&mut self, id: u64, f: &mut LiveStackForm) {
        let dir = PathBuf::from(f.folder.trim());
        if f.folder.trim().is_empty() || !dir.is_dir() {
            f.log.push("Choose the folder the frames are written to.".into());
            return;
        }
        let mut args: Vec<String> = vec!["-watch_files".into()];
        if !f.dark.trim().is_empty() {
            args.push(format!("-dark={}", f.dark.trim()));
        }
        if !f.flat.trim().is_empty() {
            args.push(format!("-flat={}", f.flat.trim()));
        }
        if f.rotate {
            args.push("-rotate".into());
        }
        let mut engine = astrot_engine::Engine::new();
        engine.cwd = dir.clone();
        let out = match engine.exec_line(&format!("start_ls {}", args.join(" "))) {
            Ok(out) => out,
            Err(e) => {
                f.log.push(format!("Cannot start: {e}"));
                return;
            }
        };
        if astrot_engine::live_watch_request(&out).is_none() {
            f.log.push("Cannot start: the session is not watching the folder.".into());
            return;
        }
        f.log.extend(out.messages);
        f.running = true;
        (f.frames, f.rejected) = (0, 0);
        f.last.clear();
        f.log.push(format!("Watching {}", dir.display()));
        let control = engine.live_control.clone();
        let shared: SharedImage = Arc::new(Mutex::new(None));
        let worker_shared = shared.clone();
        let worker = std::thread::Builder::new().name("astrot-live-stack".into()).spawn(move || {
            // The line of the session is parsed again after the loop: an empty rest
            // means "no command after start_ls".
            let mut messages = Vec::new();
            let result = engine.run_live_session("", |m| messages.push(m.to_string())).map_err(|e| e.to_string());
            let finished = match result {
                Ok(out) => {
                    messages.extend(out.messages.iter().cloned());
                    match engine.image.clone() {
                        Some(image) => Ok((image, messages)),
                        None => Err("the live stacking session did not produce a stack".to_string()),
                    }
                }
                Err(e) => Err(e),
            };
            (engine, worker_shared, finished)
        });
        match worker {
            Ok(job) => {
                self.live_runs.insert(id, LiveRun { control: Some(control), job: Some(job), shared });
            }
            Err(e) => {
                f.log.push(format!("Cannot start the stacking worker: {e}"));
                f.running = false;
            }
        }
    }

    /// One step of the session: the stack the loop published is shown, the counters of the
    /// control are copied in the window and, when the worker ends (a stop, an error), its engine
    /// and log lines are taken back.
    fn live_tick(&mut self, id: u64, f: &mut LiveStackForm) {
        // The state of the worker is read in a short scope: showing the stack borrows the
        // session, and a stack shown while a frame is processed must not wait for the worker.
        let (progress, stack, finished, job) = {
            let Some(run) = self.live_runs.get_mut(&id) else { return };
            let stack = run.current_stack();
            let finished = run.job.as_ref().is_some_and(std::thread::JoinHandle::is_finished);
            let job = finished.then(|| run.job.take()).flatten();
            (run.progress(), stack, finished, job)
        };
        // The engine loop publishes its progress on every poll: the window follows it as the
        // frames are stacked, without waiting for a frame to finish.
        let (frames, rejected, error) = progress;
        if f.running {
            (f.frames, f.rejected) = (frames, rejected);
            if let Some(text) = error
                && text != f.last
            {
                f.last = text;
            }
        }
        if let Some(image) = stack {
            self.live_show(f, image);
        }
        if !finished {
            let keep = 200;
            if f.log.len() > keep {
                f.log.drain(..f.log.len() - keep);
            }
            return;
        }
        let Some(job) = job else { return };
        match job.join() {
            Ok((engine, shared, result)) => {
                if let Some(state) = engine.live_stack_state.as_ref() {
                    (f.frames, f.rejected) = (state.count, state.rejected);
                }
                match result {
                    Ok((image, messages)) => {
                        f.log.extend(messages);
                        // The stack of the session as it was left on disk.
                        if let Some(doc) = f.doc
                            && let Some(d) = self.session.docs.iter_mut().find(|d| d.id == doc)
                        {
                            d.image = image;
                            d.revision = d.revision.wrapping_add(1);
                        } else {
                            self.live_show(f, image);
                        }
                    }
                    Err(e) => f.log.push(format!("The stacking session ended: {e}")),
                }
                // The loop publishes the last stack when it stops; nothing is lost if the
                // window takes it here before the shared image is dropped.
                if let Some(image) = shared.lock().ok().and_then(|mut g| g.take()) {
                    self.live_show(f, image);
                }
            }
            Err(_) => f.log.push("The stacking worker stopped unexpectedly.".into()),
        }
        f.running = false;
        let keep = 200;
        if f.log.len() > keep {
            f.log.drain(..f.log.len() - keep);
        }
    }

    /// The stack in its image window: created with the first frame, refreshed in place after
    /// (no undo step per frame).
    fn live_show(&mut self, f: &mut LiveStackForm, image: astrot_core::Image) {
        if let Some(doc) = f.doc
            && let Some(d) = self.session.docs.iter_mut().find(|d| d.id == doc)
        {
            d.image = image;
            d.revision = d.revision.wrapping_add(1);
            return;
        }
        let doc = self.session.add_image("Live Stack", image, None);
        self.show_doc(doc);
        f.doc = Some(doc);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A failed session reports its error through the control, and a stop request reaches the
    /// loop: the window reads both without owning the engine.
    #[test]
    fn the_control_carries_the_progress_and_the_stop_of_the_worker() {
        let run = LiveRun { control: Some(Arc::new(astrot_engine::LiveStackControl::default())), ..LiveRun::default() };
        assert_eq!(run.progress(), (0, 0, None));
        let mut run = run;
        run.stop_now();
        assert!(run.control.as_ref().unwrap().stop_requested(), "Stop reaches the loop");
        // No image was published yet: nothing to show.
        assert!(run.current_stack().is_none());
        *run.shared.lock().unwrap() = Some(astrot_core::Image::from_planar(2, 2, 1, vec![0.0; 4]).unwrap());
        assert!(run.current_stack().is_some(), "the published stack is taken once");
        assert!(run.current_stack().is_none(), "and not shown twice");
    }
}
