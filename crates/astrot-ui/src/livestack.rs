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

use crate::qt::QuietScroll;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::state::WindowKind;

/// What the Live Stacking window holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveStackForm {
    /// The folder the camera writes its frames to.
    pub folder: String,
    pub dark: String,
    pub flat: String,
    /// Let the registration rotate the frames as well as shift them (`start_ls -rotate`).
    pub rotate: bool,
    /// Keep the brightest value of every pixel instead of the average (`start_ls -max`).
    pub maximum: bool,
    /// Align every frame on the stars of the first one; off is `start_ls -noreg`.
    pub align: bool,
    pub running: bool,
    pub frames: usize,
    pub rejected: usize,
    /// The file stacked last.
    pub last: String,
    /// The messages of the session, newest last.
    pub log: Vec<String>,
    /// The image window document of the stack.
    pub doc: Option<u64>,
    /// `start_ls -maxfwhm=`: frames whose stars are wider are not stacked.
    pub cull_fwhm: bool,
    pub max_fwhm: f64,
    /// `start_ls -minround=`: frames whose stars are less round are not stacked.
    pub cull_round: bool,
    pub min_round: f64,
    /// `start_ls -minstars=`: frames with fewer stars are not stacked.
    pub cull_stars: bool,
    pub min_stars: f64,
    /// `start_ls -weighted`.
    pub weighted: bool,
    /// `start_ls -filters`: one stack per filter of a mono camera, composed in colour.
    pub by_filter: bool,
    /// `start_ls -palette=`, one of [`PALETTES`].
    pub palette: String,
    /// The frames of the session and their measures.
    pub history: Vec<astrot_engine::LiveFrame>,
    /// The measure the plot shows, one of [`METRICS`].
    pub metric: usize,
}

impl Default for LiveStackForm {
    fn default() -> Self {
        Self {
            folder: String::new(),
            dark: String::new(),
            flat: String::new(),
            rotate: false,
            maximum: false,
            align: true,
            running: false,
            frames: 0,
            rejected: 0,
            last: String::new(),
            log: Vec::new(),
            doc: None,
            cull_fwhm: false,
            max_fwhm: 8.0,
            cull_round: false,
            min_round: 0.6,
            cull_stars: false,
            min_stars: 20.0,
            weighted: false,
            by_filter: false,
            palette: "natural".into(),
            history: Vec::new(),
            metric: 0,
        }
    }
}

/// The palettes of the colour composition of the filters: value and label.
pub const PALETTES: [(&str, &str); 3] = [("natural", "Natural (from the filters there are)"), ("sho", "SHO (Hubble)"), ("hoo", "HOO")];

/// The hover texts of the settings.
const TIP_COMBINE: &str = "Average lowers the noise as the frames arrive. Maximum keeps the brightest value of every pixel, so that whatever crosses the field stays: star trails, meteors, lightning. It does not lower the noise.";
const TIP_ALIGN: &str = "Every frame is moved onto the stars of the first one. Turn it off for star trails, where the stars must leave their trace. Without it the stars are not measured, and the settings of the frame quality and of the filters have no effect.";
const TIP_ROTATE: &str = "Registers each frame with a rotation as well as a shift: for an alt-azimuth mount, which turns the field during the night, and after a meridian flip.";
const TIP_FWHM: &str = "A frame whose stars are wider than this, in pixels, is not stacked: passing clouds, wind, a lost focus. The first frame is always kept.";
const TIP_ROUND: &str =
    "A frame whose stars are less round than this (1 is a perfect circle) is not stacked: trailed stars from a tracking or guiding error.";
const TIP_STARS: &str = "A frame where fewer stars than this are found is not stacked: clouds, dew on the optics, a closed dome.";
const TIP_WEIGHT: &str = "Each frame counts in the stack by the sharpness of its stars against the first frame: a frame with stars twice as wide counts a quarter.";
const TIP_FILTERS: &str = "For a mono camera with a filter wheel: the FILTER keyword of each frame chooses its stack, every stack is aligned on the first frame and the stacks are shown together in colour.";
const TIP_PALETTE: &str = "How the stacks of the filters become one colour image: Natural uses the filters there are (L, R, G, B, Ha, OIII, SII), SHO puts SII in red, Ha in green and OIII in blue, HOO puts Ha in red and OIII in green and blue.";

/// The measures of the frame plot.
pub const METRICS: [&str; 5] = ["FWHM", "Roundness", "Star Count", "Background", "Weight"];

/// The plot series of a measure: `(frame number, value)` for every frame that has one, and
/// whether the frame was left out of the stack.
fn metric_series(history: &[astrot_engine::LiveFrame], metric: usize) -> (Vec<(f64, f64)>, Vec<bool>) {
    history
        .iter()
        .filter(|f| f.fwhm > 0.0 || f.stars > 0)
        .map(|f| {
            let v = match metric {
                1 => f.roundness,
                2 => f.stars as f32,
                3 => f.background,
                4 => f.weight,
                _ => f.fwhm,
            };
            ((f.number as f64, f64::from(v)), f.status != astrot_engine::LiveFrameStatus::Stacked)
        })
        .unzip()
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
    pub(crate) fn stop_now(&mut self) {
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
        self.control.as_ref().and_then(|c| c.take_image()).or_else(|| self.shared.lock().ok().and_then(|mut g| g.take()))
    }

    /// The frames of the session and their measures.
    fn history(&self) -> Vec<astrot_engine::LiveFrame> {
        self.control.as_ref().map(|c| c.history()).unwrap_or_default()
    }
}

/// The lines of the console that say what went wrong, shown in red as in the other stacking windows.
fn is_error(line: &str) -> bool {
    ["error", "Cannot start", "Choose the folder", "The stacking session ended", "The stacking worker stopped"]
        .iter()
        .any(|s| line.starts_with(s))
}

/// The size the window opens at: it grows to the height of its settings in its first frames.
const LIVE_SIZE: [f32; 2] = [980.0, 440.0];

impl AstroTApp {
    /// The reference `Live Stacking...`: the window opens once.
    pub(crate) fn open_live_stacking(&mut self) {
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::LiveStack(_))).map(|w| w.id) {
            self.state.activate(existing);
            return;
        }
        self.state.add_window("Live Stacking", WindowKind::LiveStack(Box::default()), LIVE_SIZE);
    }

    /// A path row of the window: the text and its Browse button (`key` of the picker).
    fn live_path_row(&mut self, ui: &mut egui::Ui, id: u64, label: &str, value: &mut String, key: &str) {
        use crate::qt;
        qt::row(ui, |ui| {
            ui.add_sized([96.0, qt::ROW_H], egui::Label::new(crate::l10n::t(label)));
            let w = (ui.available_width() - qt::button_room(ui, "Browse...") - 4.0).max(80.0);
            ui.add_sized(
                [w, qt::ROW_H],
                egui::TextEdit::singleline(value)
                    .hint_text(crate::examples::shown(match key {
                        "live_dark" => "master_dark.fit",
                        "live_flat" => "master_flat.fit",
                        _ => crate::examples::FOLDER,
                    }))
                    .margin(egui::Margin::symmetric(4, 3)),
            );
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
        // The settings on the left, what the session does on the right.
        // The console takes the height the rows around it leave, so that "Frames" rests on the bottom.
        let (foot_key, rest_key) = (egui::Id::unique(("live.foot", id)), egui::Id::unique(("live.rest", id)));
        let column_h = ui.available_height() - crate::seqtools::measured(ui, foot_key, 60.0);
        let log_h = (column_h - crate::seqtools::measured(ui, rest_key, 1000.0)).max(80.0);
        let top = ui.cursor().min.y;
        ui.columns(2, |cols| {
            cols[0].with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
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
                    qt::group(ui, crate::l10n::t("Stacking"), |ui| {
                        qt::row(ui, |ui| {
                            qt::label(ui, "Combination:");
                            let options = [("average", "Average"), ("maximum", "Maximum (star trails, meteors)")]
                                .map(|(v, l)| (v.to_string(), crate::l10n::t(l).to_string()));
                            let mut current = if f.maximum { "maximum" } else { "average" }.to_string();
                            let (changed, r) = qt::combo_with_response(ui, ("live_combine", id), &mut current, &options, 260.0);
                            r.on_hover_text(crate::l10n::t(TIP_COMBINE));
                            if changed {
                                f.maximum = current == "maximum";
                            }
                        });
                        let r = qt::check(ui, &mut f.align, "Align the frames on the stars").on_hover_text(crate::l10n::t(TIP_ALIGN));
                        self.note_rect(&format!("window.{id}.align"), r.rect);
                        ui.add_enabled_ui(f.align, |ui| {
                            qt::check(ui, &mut f.rotate, "Allow rotation (field rotation, meridian flip)")
                                .on_hover_text(crate::l10n::t(TIP_ROTATE));
                        });
                    });
                    let (align, maximum) = (f.align, f.maximum);
                    ui.add_enabled_ui(align, |ui| {
                        qt::group(ui, crate::l10n::t("Frame Quality"), |ui| {
                            let limit = |ui: &mut egui::Ui,
                                         on: &mut bool,
                                         value: &mut f64,
                                         text: &str,
                                         range: (f64, f64, usize, f64),
                                         tip: &str| {
                                qt::row(ui, |ui| {
                                    qt::check(ui, on, text).on_hover_text(crate::l10n::t(tip));
                                    ui.add_enabled_ui(*on, |ui| qt::spin_suffix(ui, value, range, 90.0, ""))
                                        .response
                                        .on_hover_text(crate::l10n::t(tip));
                                });
                            };
                            limit(
                                ui,
                                &mut f.cull_fwhm,
                                &mut f.max_fwhm,
                                "Leave out frames with a FWHM (px) over",
                                (1.0, 50.0, 1, 0.5),
                                TIP_FWHM,
                            );
                            limit(
                                ui,
                                &mut f.cull_round,
                                &mut f.min_round,
                                "Leave out frames with a roundness under",
                                (0.05, 1.0, 2, 0.05),
                                TIP_ROUND,
                            );
                            limit(
                                ui,
                                &mut f.cull_stars,
                                &mut f.min_stars,
                                "Leave out frames with fewer stars than",
                                (1.0, 200.0, 0, 1.0),
                                TIP_STARS,
                            );
                            ui.add_enabled_ui(!maximum, |ui| {
                                qt::check(ui, &mut f.weighted, "Weight frames by the sharpness of their stars")
                                    .on_hover_text(crate::l10n::t(TIP_WEIGHT));
                            });
                        })
                    });
                    ui.add_enabled_ui(align, |ui| {
                        qt::group(ui, crate::l10n::t("Filters"), |ui| {
                            qt::check(ui, &mut f.by_filter, "One stack per filter (mono camera), shown in colour")
                                .on_hover_text(crate::l10n::t(TIP_FILTERS));
                            ui.add_enabled_ui(f.by_filter, |ui| {
                                qt::row(ui, |ui| {
                                    qt::label(ui, "Palette:");
                                    let options: Vec<(String, String)> =
                                        PALETTES.iter().map(|(v, l)| ((*v).to_string(), crate::l10n::t(l).to_string())).collect();
                                    qt::combo_with_response(ui, ("live_palette", id), &mut f.palette, &options, 260.0)
                                        .1
                                        .on_hover_text(crate::l10n::t(TIP_PALETTE));
                                });
                            });
                        })
                    });
                });
            });
            cols[1].with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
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
                            .max_height(log_h)
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .aside(ui, |ui| {
                                let color =
                                    |l: &str| if is_error(l) { crate::theme::PALETTE.log_error } else { egui::Color32::from_gray(200) };
                                let runs: Vec<_> = f.log.iter().map(|l| (format!("{}\n", crate::l10n::t_dyn(l)), color(l))).collect();
                                let font = egui::FontId::monospace(crate::theme::TEXT);
                                qt::log_text(ui, egui::Id::unique(("live.text", id)), &runs, font);
                            });
                    });
                });
                qt::group(ui, crate::l10n::t("Frames"), |ui| {
                    qt::row(ui, |ui| {
                        qt::label(ui, "Measure:");
                        let options: Vec<(String, String)> =
                            METRICS.iter().enumerate().map(|(i, m)| (i.to_string(), crate::l10n::t(m).to_string())).collect();
                        let mut current = f.metric.to_string();
                        if qt::combo(ui, ("live_metric", id), &mut current, &options, 160.0) {
                            f.metric = current.parse().unwrap_or(0);
                        }
                        let left_out = f.history.iter().filter(|h| h.status != astrot_engine::LiveFrameStatus::Stacked).count();
                        if left_out > 0 {
                            ui.add_space(12.0);
                            qt::label(ui, &format!("{} {left_out}", crate::l10n::t("Left out (red):")));
                        }
                    });
                    let (series, out) = metric_series(&f.history, f.metric);
                    if series.is_empty() {
                        qt::label(
                            ui,
                            if f.align {
                                "The measures of the frames appear from the second frame."
                            } else {
                                "Without the alignment the frames are not measured."
                            },
                        );
                    } else {
                        let mut pick = None;
                        crate::seqtools::draw_series_plot(ui, &series, &out, &mut pick);
                        if let Some(i) = pick
                            && let Some(fr) = f.history.iter().filter(|h| h.fwhm > 0.0 || h.stars > 0).nth(i)
                        {
                            let mut text = format!(
                                "#{} {}  FWHM {:.2}  {} {:.2}  {} {}  {} {:.2}",
                                fr.number,
                                fr.file,
                                fr.fwhm,
                                crate::l10n::t("Roundness"),
                                fr.roundness,
                                crate::l10n::t("Star Count"),
                                fr.stars,
                                crate::l10n::t("Weight"),
                                fr.weight
                            );
                            if !fr.reason.is_empty() {
                                text.push_str(&format!("  ({})", fr.reason));
                            }
                            f.last = text;
                        }
                    }
                });
                let rest = ui.min_rect().max.y - top - log_h;
                crate::seqtools::measure(ui, rest_key, rest);
            });
        });
        let foot_top = ui.cursor().min.y;
        ui.add_space(qt::SPACING);
        qt::row(ui, |ui| {
            let (key, button) = if f.running {
                // Stop answers while the session runs: the settings above are what `busy` locks
                ("stop", qt::button(ui, "Stop", false))
            } else {
                ("start", qt::button(ui, "Start", false))
            };
            (start, stop) = (key == "start" && button.clicked(), key == "stop" && button.clicked());
            self.note_rect(&format!("window.{id}.{key}"), button.rect);
            ui.add_enabled_ui(f.doc.is_some_and(|d| self.session.doc(d).is_some()), |ui| {
                save = qt::button(ui, "Save Stack...", false).clicked();
            });
            qt::right(ui, |ui| close = qt::button(ui, "Close", false).clicked());
        });
        let foot = ui.cursor().min.y - foot_top;
        crate::seqtools::measure(ui, foot_key, foot);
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
        let mut args: Vec<String> = vec!["start_ls".into(), "-watch_files".into()];
        if !f.dark.trim().is_empty() {
            args.push(format!("-dark={}", f.dark.trim()));
        }
        if !f.flat.trim().is_empty() {
            args.push(format!("-flat={}", f.flat.trim()));
        }
        if f.maximum {
            args.push("-max".into());
        }
        if !f.align {
            args.push("-noreg".into());
        }
        if f.align && f.rotate {
            args.push("-rotate".into());
        }
        if f.align && f.cull_fwhm {
            args.push(format!("-maxfwhm={}", f.max_fwhm));
        }
        if f.align && f.cull_round {
            args.push(format!("-minround={}", f.min_round));
        }
        if f.align && f.cull_stars {
            args.push(format!("-minstars={}", f.min_stars.round()));
        }
        if f.align && !f.maximum && f.weighted {
            args.push("-weighted".into());
        }
        if f.align && f.by_filter {
            args.push("-filters".into());
            args.push(format!("-palette={}", f.palette));
        }
        let mut engine = astrot_engine::Engine::new();
        engine.cwd = dir.clone();
        let out = match engine.exec_line(&astrot_engine::words::join(&args)) {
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
        f.history.clear();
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
        let (progress, stack, finished, job, history) = {
            let Some(run) = self.live_runs.get_mut(&id) else { return };
            let stack = run.current_stack();
            let finished = run.job.as_ref().is_some_and(std::thread::JoinHandle::is_finished);
            let job = finished.then(|| run.job.take()).flatten();
            (run.progress(), stack, finished, job, run.history())
        };
        if f.running && history.len() != f.history.len() {
            f.history = history;
        }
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
                    f.history = state.history.clone();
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
