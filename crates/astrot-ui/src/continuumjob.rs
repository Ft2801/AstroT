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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The passes of the Continuum Subtraction window on a worker thread: with Cosmic Clarity they can
//! take minutes (and install its AI runtime the first time), while the interface keeps answering.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use astrot_core::{Image, live};
use astrot_engine::Engine;
use serde_json::{Value, json};

use crate::app::AstroTApp;
use crate::session::LogLevel;

/// One narrowband frame with its continuum.
pub(crate) struct Pass {
    pub(crate) name: &'static str,
    pub(crate) starless: bool,
    pub(crate) nb: Image,
    pub(crate) cont: Image,
    /// The parameters of `continuum_pipeline`, without the file and the recipe.
    pub(crate) params: Value,
}

/// What the passes made: the images, the lines of the log and the failure that stopped them.
#[derive(Default)]
struct Made {
    images: Vec<(String, Image)>,
    log: Vec<(LogLevel, String)>,
    not_denoised: bool,
    error: Option<String>,
}

/// In place of the window, the script console: it has no window that can be closed.
pub(crate) const SCRIPT: u64 = 0;

/// What the interface does with the result of the work, once it has the engine back.
pub(crate) type Done = Box<dyn FnOnce(&mut AstroTApp, &egui::Context) + Send>;

/// The work of a tool window on the worker thread.
pub(crate) struct ContinuumJob {
    rx: Receiver<(Engine, Done)>,
    pub(crate) window: u64,
}

impl std::fmt::Debug for ContinuumJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContinuumJob").field("window", &self.window).finish()
    }
}

fn run_passes(engine: &mut Engine, id: u64, passes: Vec<Pass>) -> Made {
    let saved = (engine.image.take(), engine.image_path.take(), engine.mask.take());
    let mut made = Made::default();
    let caught = astrot_core::catch_panic("continuum", || {
        let dir = astrot_core::scratch::views();
        std::fs::create_dir_all(&dir)?;
        let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
        let mut recipe: Option<(&'static str, Value)> = None;
        for pass in passes {
            let label = format!("{} ({})", pass.name, if pass.starless { "starless" } else { "starry" });
            live::log(&format!("Processing {label}..."));
            let path = dir.join(format!("cont{id}-{}-{}.fit", pass.name, pass.starless));
            astrot_io::save(&path, &pass.cont, &opts)?;
            let mut params = pass.params;
            params["file"] = json!(path.to_string_lossy());
            if let Some((_, r)) = recipe.as_ref().filter(|(name, _)| pass.starless && *name == pass.name) {
                params["recipe"] = r.clone();
            }
            engine.image = Some(pass.nb);
            let result = engine.exec_json("continuum_pipeline", &params);
            let _ = std::fs::remove_file(&path);
            let out = match result {
                Ok(out) => out,
                Err(astrot_core::Error::Cancelled) => {
                    made.error = Some(crate::linejobs::STOPPED.into());
                    return Ok(());
                }
                Err(e) => {
                    made.error = Some(format!("{label}: {e}"));
                    return Ok(());
                }
            };
            let data = out.data.unwrap_or_default();
            let failed = data.get("denoise_error").is_some_and(|v| !v.is_null());
            made.not_denoised |= failed;
            let level = if failed { LogLevel::Warning } else { LogLevel::Info };
            made.log.extend(out.messages.into_iter().map(|m| (level, m)));
            if !pass.starless {
                recipe = data.get("recipe").cloned().map(|r| (pass.name, r));
            }
            if let Some(img) = engine.image.take() {
                made.images.push((format!("{label}_ContSub"), img));
            }
        }
        Ok(())
    });
    if let Err(e) = caught {
        made.error = Some(e.to_string());
    }
    (engine.image, engine.image_path, engine.mask) = saved;
    made
}

impl AstroTApp {
    /// The passes of the Continuum Subtraction.
    pub(crate) fn start_continuum(&mut self, ctx: &egui::Context, window: u64, passes: Vec<Pass>) {
        continuum_status(ctx, window, "Processing...".into());
        let made = move |made: Made| -> Done { Box::new(move |app, ctx| app.continuum_done(ctx, window, made)) };
        let stopped = made(Made { error: Some(crate::linejobs::STOPPED.into()), ..Made::default() });
        self.start_window_work(ctx, window, move |engine| made(run_passes(engine, window, passes)), stopped);
    }

    /// `work` for a tool window: on the worker thread on the desktop, here otherwise. `stopped` is
    /// what follows when the user stops it.
    pub(crate) fn start_window_work(
        &mut self,
        ctx: &egui::Context,
        window: u64,
        work: impl FnOnce(&mut Engine) -> Done + Send + 'static,
        stopped: Done,
    ) {
        if window != SCRIPT {
            self.show_console_temporarily(2.0);
        }
        if !self.background_jobs {
            let done = work(&mut self.session.engine);
            done(self, ctx);
            return;
        }
        astrot_core::stop::clear();
        let mut engine = self.session.lend_engine();
        let (tx, rx) = channel();
        let repaint = ctx.clone();
        let spawned = std::thread::Builder::new().name("astrot-window".into()).spawn(move || {
            let done = astrot_core::stop::run(|| work(&mut engine)).unwrap_or(stopped);
            let _ = tx.send((engine, done));
            repaint.request_repaint();
        });
        match spawned {
            Ok(_) => self.continuum_job = Some(ContinuumJob { rx, window }),
            Err(e) => continuum_status(ctx, window, format!("The worker thread could not start: {e}")),
        }
    }

    pub(crate) fn pump_continuum(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.continuum_job else { return };
        let window = job.window;
        match job.rx.try_recv() {
            Ok((engine, done)) => {
                self.continuum_job = None;
                self.session.restore_engine(engine);
                self.live_progress = None;
                // nothing is shown of a tool whose window was closed
                if window == SCRIPT || self.state.window(window).is_some() {
                    done(self, ctx);
                }
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Err(TryRecvError::Disconnected) => {
                self.continuum_job = None;
                self.session.log(LogLevel::Error, "The tool stopped without a result.");
            }
        }
    }

    fn continuum_done(&mut self, ctx: &egui::Context, window: u64, made: Made) {
        for (level, line) in made.log {
            self.session.log(level, line);
        }
        for (title, img) in made.images {
            let doc = self.session.add_image(title.clone(), img, None);
            self.show_doc(doc);
            self.session.log(LogLevel::Info, format!("Continuum Subtraction: created '{title}'"));
        }
        let text = match made.error {
            Some(e) => {
                self.session.log(LogLevel::Error, format!("Continuum Subtraction: {e}"));
                e
            }
            None if made.not_denoised => "Done, but not denoised: see the Console.".into(),
            None => "Done.".into(),
        };
        continuum_status(ctx, window, text);
    }
}

fn continuum_status(ctx: &egui::Context, window: u64, text: String) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.slot.status", window)), text));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn the_passes_run_in_the_background_and_open_their_results() {
        let frame = || {
            let data = (0..96 * 96).map(|i| 0.1 + 0.01 * (i % 7) as f32).collect();
            Image::from_planar(96, 96, 1, data).unwrap()
        };
        let pass = |starless| Pass { name: "Ha", starless, nb: frame(), cont: frame(), params: json!({ "q": 0.8 }) };
        let mut app = AstroTApp::new();
        let _one = crate::linejobs::one_operation();
        app.background_jobs = true;
        let ctx = egui::Context::default();
        let window = app.state.add_window("tool", crate::state::WindowKind::About, [300.0, 200.0]);
        app.start_continuum(&ctx, window, vec![pass(false), pass(true)]);
        assert!(app.engine_busy(), "the engine is on the worker thread");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.engine_busy() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.pump_continuum(&ctx);
        }
        let titles: Vec<_> = app.session.docs.iter().map(|d| d.title.as_str()).collect();
        assert_eq!(titles, ["Ha (starry)_ContSub", "Ha (starless)_ContSub"]);
        assert!(app.session.log.iter().any(|l| l.text.contains("recipe of the starry pass")), "the starless pass takes the recipe");
    }
}
