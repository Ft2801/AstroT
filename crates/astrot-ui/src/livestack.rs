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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The Live Stacking window: a folder is watched, every new frame that has finished writing is
//! calibrated, registered on the first one and added to the running stack by the engine's
//! `start_ls` / `livestack` commands, on a worker thread so the interface keeps answering. The
//! stack shows in its own image window and grows with every frame.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;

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

/// What the worker hands back: the engine, the frame and the result of `livestack`.
type Job = std::thread::JoinHandle<(astrot_engine::Engine, PathBuf, Result<astrot_engine::Outcome, String>)>;

/// The worker side of a Live Stacking window: the engine of the session (lent to the thread
/// while a frame is stacked), the files already handled and the sizes seen at the last scan.
#[derive(Default)]
pub(crate) struct LiveRun {
    engine: Option<astrot_engine::Engine>,
    job: Option<Job>,
    seen: HashSet<PathBuf>,
    sizes: HashMap<PathBuf, u64>,
    last_scan: Option<Instant>,
}

/// The files a camera or a capture program writes, by extension.
const FRAME_EXTENSIONS: &[&str] =
    &["fit", "fits", "fts", "fz", "xisf", "tif", "tiff", "cr2", "cr3", "nef", "arw", "dng", "raf", "orf", "rw2"];

/// The frames of `dir` with their sizes, oldest name first.
fn frames_in(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out: Vec<(PathBuf, u64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            // the files the stacking itself writes in the folder (the running stack, the
            // registered and the calibrated frames) are not new frames.
            let name = p.file_name()?.to_string_lossy().to_ascii_lowercase();
            if ["live_stack_", "r_live_stack_", "live_pp_"].iter().any(|pre| name.starts_with(pre)) {
                return None;
            }
            let ext = p.extension()?.to_string_lossy().to_ascii_lowercase();
            if !FRAME_EXTENSIONS.contains(&ext.as_str()) {
                return None;
            }
            Some((p, e.metadata().ok()?.len()))
        })
        .collect();
    out.sort();
    out
}

/// The next frame to stack: one not handled yet whose size did not change since the last scan
/// (a file the camera is still writing grows between two scans).
fn next_frame(run: &mut LiveRun, dir: &Path) -> Option<PathBuf> {
    let now = frames_in(dir);
    let mut ready = None;
    for (path, size) in &now {
        if run.seen.contains(path) {
            continue;
        }
        if ready.is_none() && *size > 0 && run.sizes.get(path) == Some(size) {
            ready = Some(path.clone());
        }
    }
    run.sizes = now.into_iter().collect();
    ready
}

impl AstroTApp {
    /// SASPro `Live Stacking...`: the window opens once.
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
            let w = (ui.available_width() - 90.0).max(80.0);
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
                qt::label(ui, &format!("Last frame: {}", f.last));
            }
            egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(6).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("live.log", id))
                    .max_height(110.0)
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in &f.log {
                            ui.label(egui::RichText::new(crate::l10n::t(line)).monospace().size(11.0).color(egui::Color32::from_gray(200)));
                        }
                    });
            });
        });
        ui.add_space(qt::SPACING);
        qt::row(ui, |ui| {
            if f.running {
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
            f.running = false;
            f.log.push("Live stacking stopped.".into());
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
    /// in the folder are stacked first, then each one that arrives.
    fn live_start(&mut self, id: u64, f: &mut LiveStackForm) {
        let dir = PathBuf::from(f.folder.trim());
        if f.folder.trim().is_empty() || !dir.is_dir() {
            f.log.push("Choose the folder the frames are written to.".into());
            return;
        }
        let mut engine = astrot_engine::Engine::new();
        engine.cwd = dir.clone();
        let mut args: Vec<String> = Vec::new();
        if !f.dark.trim().is_empty() {
            args.push(format!("-dark={}", f.dark.trim()));
        }
        if !f.flat.trim().is_empty() {
            args.push(format!("-flat={}", f.flat.trim()));
        }
        if f.rotate {
            args.push("-rotate".into());
        }
        match engine.exec_json("start_ls", &json!({ "args": args })) {
            Ok(out) => f.log.extend(out.messages),
            Err(e) => {
                f.log.push(format!("Cannot start: {e}"));
                return;
            }
        }
        f.running = true;
        (f.frames, f.rejected) = (0, 0);
        f.last.clear();
        f.log.push(format!("Watching {}", dir.display()));
        self.live_runs.insert(id, LiveRun { engine: Some(engine), ..LiveRun::default() });
    }

    /// One step of the session: a finished frame is taken back from the worker and shown, then
    /// the folder is scanned (once a second) and the next frame sent to the worker.
    fn live_tick(&mut self, id: u64, f: &mut LiveStackForm) {
        let Some(run) = self.live_runs.get_mut(&id) else { return };
        if run.job.as_ref().is_some_and(|j| j.is_finished())
            && let Some(job) = run.job.take()
        {
            match job.join() {
                Ok((engine, path, result)) => {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    match result {
                        Ok(out) => f.log.extend(out.messages.into_iter().map(|m| format!("{name}: {m}"))),
                        Err(e) => f.log.push(format!("{name}: {e}")),
                    }
                    if let Some(state) = engine.live_stack_state.as_ref() {
                        (f.frames, f.rejected) = (state.count, state.rejected);
                    }
                    f.last = name;
                    let stack = engine.image.clone();
                    run.engine = Some(engine);
                    if let Some(image) = stack {
                        self.live_show(f, image);
                    }
                }
                Err(_) => f.log.push("The stacking worker stopped unexpectedly.".into()),
            }
        }
        let keep = 200;
        if f.log.len() > keep {
            f.log.drain(..f.log.len() - keep);
        }
        let Some(run) = self.live_runs.get_mut(&id) else { return };
        if !f.running || run.job.is_some() || run.last_scan.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        run.last_scan = Some(Instant::now());
        let Some(path) = next_frame(run, Path::new(f.folder.trim())) else { return };
        let Some(mut engine) = run.engine.take() else { return };
        run.seen.insert(path.clone());
        run.job = Some(std::thread::spawn(move || {
            let result = engine.exec_json("livestack", &json!({ "args": [path.to_string_lossy()] })).map_err(|e| e.to_string());
            (engine, path, result)
        }));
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

    /// A file is stacked once its size stays the same between two scans, oldest name first, and
    /// never twice.
    #[test]
    fn a_frame_is_taken_once_it_has_finished_writing() {
        let dir = std::env::temp_dir().join(format!("astrot_live_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b.fit"), [1u8; 10]).unwrap();
        std::fs::write(dir.join("a.fit"), [1u8; 10]).unwrap();
        std::fs::write(dir.join("notes.txt"), [1u8; 10]).unwrap();
        let mut run = LiveRun::default();
        assert_eq!(next_frame(&mut run, &dir), None, "the first scan only measures the files");
        assert_eq!(next_frame(&mut run, &dir), Some(dir.join("a.fit")));
        run.seen.insert(dir.join("a.fit"));
        std::fs::write(dir.join("b.fit"), [1u8; 20]).unwrap();
        assert_eq!(next_frame(&mut run, &dir), None, "a file that grew is still being written");
        assert_eq!(next_frame(&mut run, &dir), Some(dir.join("b.fit")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
