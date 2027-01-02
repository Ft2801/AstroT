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

//! The work of the windows that do not use the common Apply: the conversion of camera files, the
//! alignment of several images, the layers and the channels opened as new images. All of it runs on
//! the worker thread, so the interface keeps answering and the work can be stopped.

use astrot_core::{Error, Image, Samples};
use astrot_engine::{Engine, Outcome};
use serde_json::{Value, json};

use crate::app::AstroTApp;
use crate::continuumjob::Done;
use crate::dialogs::plain_error;
use crate::session::LogLevel;
use crate::state::WindowKind;

fn status(ctx: &egui::Context, window: u64, text: String) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.slot.status", window)), text));
}

fn told(e: &Error) -> String {
    match e {
        Error::Cancelled => crate::linejobs::STOPPED.to_string(),
        e => plain_error(&e.to_string()),
    }
}

type Ran = Result<(Option<Image>, Outcome), Error>;

/// Runs `command` on `image` with its mask; the engine keeps the image it had.
fn run_on(engine: &mut Engine, image: Option<Image>, mask: Option<Samples>, command: &str, params: &Value) -> Ran {
    let saved = (engine.image.take(), engine.image_path.take(), engine.mask.take());
    (engine.image, engine.mask) = (image.clone(), mask.clone());
    let result = astrot_core::catch_panic("window", || engine.exec_json(command, params));
    let mut made = engine.image.take();
    (engine.image, engine.image_path, engine.mask) = saved;
    if astrot_engine::limited_by_mask(command, params)
        && let (Some(made), Some(before), Some(mask)) = (made.as_mut(), &image, mask.as_deref())
    {
        crate::session::blend_result(made, before, mask);
    }
    result.map(|out| (made, out))
}

impl AstroTApp {
    /// Tells that the engine is taken, when it is.
    pub(crate) fn must_wait(&mut self) -> bool {
        let busy = self.engine_busy();
        if busy {
            self.session.log(LogLevel::Warning, "Another command is running: wait for it to finish.");
        }
        busy
    }

    /// The files of the RAW Editor: several are converted at once.
    pub(crate) fn start_raw_conversion(&mut self, ctx: &egui::Context, window: u64, files: Vec<String>, params: Value) {
        status(ctx, window, "Processing...".into());
        let started = std::time::Instant::now();
        let asked = files.clone();
        let done = move |result: Result<Outcome, String>| -> Done {
            Box::new(move |app, ctx| {
                let (ok, messages): (Vec<bool>, Vec<String>) = match &result {
                    Ok(out) => {
                        let data = out.data.clone().unwrap_or_default();
                        let ok = data["ok"].as_array().into_iter().flatten().map(|v| v.as_bool().unwrap_or(false)).collect();
                        (ok, out.messages.clone())
                    }
                    Err(_) => (vec![false; asked.len()], Vec::new()),
                };
                for (k, m) in messages.into_iter().enumerate() {
                    let level = if ok.get(k) == Some(&false) { LogLevel::Error } else { LogLevel::Info };
                    app.session.log(level, m);
                }
                let text = match result {
                    Ok(_) => {
                        let secs = started.elapsed().as_secs_f64();
                        format!("Converted {} of {} files in {secs:.1} s", ok.iter().filter(|o| **o).count(), asked.len())
                    }
                    Err(e) => {
                        app.session.log(LogLevel::Error, e.clone());
                        e
                    }
                };
                if let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(window).map(|w| &mut w.kind)
                    && values.get("raw_files") == Some(&json!(asked))
                {
                    values["raw_done"] = json!(ok);
                }
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.convert.progress", window)), 1.0f32));
                status(ctx, window, text);
            })
        };
        let stopped = {
            let done: Done = Box::new(move |app, ctx| {
                app.session.log(LogLevel::Warning, crate::linejobs::STOPPED);
                status(ctx, window, crate::linejobs::STOPPED.to_string());
            });
            done
        };
        let work = move |engine: &mut Engine| {
            done(run_on(engine, None, None, "convert_raw_fits", &params).map(|(_, out)| out).map_err(|e| told(&e)))
        };
        self.start_window_work(ctx, window, work, stopped);
    }

    /// Aligns `targets` to the reference in the file of `params`, each as one undo step.
    pub(crate) fn start_alignment(&mut self, ctx: &egui::Context, window: u64, targets: Vec<(u64, Image)>, params: Value) {
        status(ctx, window, "Processing...".into());
        let total = targets.len();
        let work = move |engine: &mut Engine| -> Done {
            let mut made = Vec::new();
            for (n, (doc, image)) in targets.into_iter().enumerate() {
                astrot_core::live::progress(&format!("Aligning image {} / {total}...", n + 1), n as f64 / total as f64);
                made.push((doc, run_on(engine, Some(image), None, "align_views", &params)));
            }
            Box::new(move |app, ctx| {
                let mut done = 0;
                for (n, (doc, result)) in made.into_iter().enumerate() {
                    let result = result.and_then(|(image, out)| {
                        let image = image.ok_or(Error::NoImage)?;
                        app.session.replace_image(doc, image, "Align Channels")?;
                        Ok(out)
                    });
                    match result {
                        Ok(out) => {
                            done += 1;
                            let text = out.messages.last().cloned().unwrap_or_default();
                            app.session.log(LogLevel::Info, format!("Image {}: {text}", n + 1));
                        }
                        Err(e) => app.session.log(LogLevel::Error, format!("Image {}: registration failed - {}", n + 1, told(&e))),
                    }
                }
                let text = if done == total {
                    format!("Completed: {done}/{total} images aligned successfully.")
                } else {
                    format!("Completed with errors: {done}/{total} images aligned.")
                };
                status(ctx, window, text);
            })
        };
        let stopped: Done = Box::new(move |app, ctx| {
            app.session.log(LogLevel::Warning, crate::linejobs::STOPPED);
            status(ctx, window, crate::linejobs::STOPPED.to_string());
        });
        self.start_window_work(ctx, window, work, stopped);
    }

    /// The result of `command` on the image `source` as the new image `title`; the window and its
    /// image stay as they are.
    pub(crate) fn start_new_view(
        &mut self,
        ctx: &egui::Context,
        window: u64,
        source: Option<u64>,
        command: &str,
        params: Value,
        title: &str,
    ) {
        status(ctx, window, "Processing...".into());
        let (image, mask) = source.and_then(|d| self.session.doc(d)).map(|d| (d.image.clone(), d.mask.clone())).unzip();
        let (command, name) = (command.to_string(), title.to_string());
        let (title, shown) = (name.clone(), name);
        let work = move |engine: &mut Engine| -> Done {
            let result =
                run_on(engine, image, mask.flatten(), &command, &params).and_then(|(image, out)| Ok((image.ok_or(Error::NoImage)?, out)));
            Box::new(move |app, ctx| match result {
                Ok((image, out)) => {
                    for m in out.messages {
                        app.session.log(LogLevel::Info, m);
                    }
                    let doc = app.session.add_image(title.clone(), image, None);
                    if let Some(d) = app.session.docs.iter_mut().find(|d| d.id == doc) {
                        d.history.push(format!("{command} {params}"));
                    }
                    app.show_doc(doc);
                    app.session.log(LogLevel::Success, format!("{title} result created."));
                    status(ctx, window, "Done.".into());
                    // the tool goes on working on its own image
                    let own = app.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Image { doc } if Some(doc) == source));
                    if let Some(w) = own.map(|w| w.id) {
                        app.state.activate(w);
                    }
                    app.state.activate(window);
                }
                Err(e) => {
                    app.session.log(LogLevel::Error, format!("{title}: {}", told(&e)));
                    status(ctx, window, told(&e));
                }
            })
        };
        let stopped: Done = Box::new(move |app, ctx| {
            app.session.log(LogLevel::Warning, format!("{shown}: {}", crate::linejobs::STOPPED));
            status(ctx, window, crate::linejobs::STOPPED.to_string());
        });
        self.start_window_work(ctx, window, work, stopped);
    }

    /// A tool that needs no image, run without one; the image it may make opens as `new_title`.
    pub(crate) fn run_without_image(
        &mut self,
        window: u64,
        command: String,
        title: String,
        params: Value,
        new_title: String,
        background: bool,
    ) -> Result<(), String> {
        if !background {
            let ran = run_on(&mut self.session.engine, None, None, &command, &params);
            return self.ran_without_image(window, &command, &title, &params, new_title, ran);
        }
        if self.must_wait() {
            return Ok(());
        }
        let ctx = self.repaint.clone().unwrap_or_default();
        self.session.log(LogLevel::Info, format!("Processing {title}..."));
        let name = title.clone();
        let stopped: Done = Box::new(move |app, _| app.session.log(LogLevel::Warning, format!("{name}: {}", crate::linejobs::STOPPED)));
        let work = move |engine: &mut Engine| -> Done {
            let ran = run_on(engine, None, None, &command, &params);
            Box::new(move |app, _| {
                // a failure is told in the console
                let _ = app.ran_without_image(window, &command, &title, &params, new_title, ran);
            })
        };
        self.start_window_work(&ctx, window, work, stopped);
        Ok(())
    }

    fn ran_without_image(
        &mut self,
        window: u64,
        command: &str,
        title: &str,
        params: &Value,
        new_title: String,
        ran: Ran,
    ) -> Result<(), String> {
        let (image, out) = match ran {
            Ok(made) => made,
            Err(e) => {
                self.session.log(LogLevel::Error, format!("{title}: {}", told(&e)));
                return Err(e.to_string());
            }
        };
        for m in out.messages {
            self.session.log(LogLevel::Info, m);
        }
        self.session.log(LogLevel::Success, format!("{title} completed"));
        self.show_console_temporarily(2.0);
        if let Some(image) = image {
            let doc = self.session.add_image(new_title, image, None);
            if let Some(d) = self.session.docs.iter_mut().find(|d| d.id == doc) {
                d.history.push(format!("{command} {params}"));
            }
            self.show_doc(doc);
        }
        if command == "open_project" {
            // the stacking window opens once the project has loaded
            let _ = self.ui_action(crate::menus::UiAction::Stacking);
        }
        self.close_window(window);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn wait(app: &mut AstroTApp, ctx: &egui::Context) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.engine_busy() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.pump_continuum(ctx);
        }
        assert!(!app.engine_busy());
    }

    #[test]
    fn the_files_are_converted_in_the_background_and_told_one_by_one() {
        let dir = std::env::temp_dir().join(format!("astrot_raw_window_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("a.fit");
        astrot_io::save(&good, &Image::filled(8, 8, 1, 0.25).unwrap(), &astrot_io::SaveOptions::default()).unwrap();
        let files: Vec<String> = [good, dir.join("missing.fit")].iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let _one = crate::linejobs::one_operation();
        let mut app = AstroTApp::new();
        app.background_jobs = true;
        let ctx = egui::Context::default();
        let kind =
            WindowKind::Tool { command: "convert_raw_fits".into(), target: None, values: json!({ "raw_files": files }), preview: false };
        let window = app.state.add_window("RAW", kind, [300.0, 200.0]);
        let params = json!({ "files": files.join("\n"), "outdir": dir.join("out").to_string_lossy(), "format": "tiff", "bits": 16 });
        app.start_raw_conversion(&ctx, window, files, params);
        assert!(app.engine_busy(), "the interface does not wait for it");
        wait(&mut app, &ctx);
        let Some(WindowKind::Tool { values, .. }) = app.state.window(window).map(|w| w.kind.clone()) else { panic!("no window") };
        assert_eq!(values["raw_done"], json!([true, false]));
        assert!(dir.join("out").join("a.tif").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_layer_opens_as_a_new_image_and_the_source_stays() {
        let _one = crate::linejobs::one_operation();
        let mut app = AstroTApp::new();
        app.background_jobs = true;
        let ctx = egui::Context::default();
        let data: Vec<f32> = (0..64 * 64).map(|i| 0.2 + 0.01 * (i % 9) as f32).collect();
        let doc = app.session.add_image("M 42", Image::from_planar(64, 64, 1, data.clone()).unwrap(), None);
        let window = app.state.add_window("tool", WindowKind::About, [300.0, 200.0]);
        app.start_new_view(&ctx, window, Some(doc), "freqsep", json!({ "output": "lf" }), "LF");
        wait(&mut app, &ctx);
        assert_eq!(app.session.docs.len(), 2, "{:?}", app.session.log.iter().map(|l| &l.text).collect::<Vec<_>>());
        assert_eq!(app.session.docs[1].title, "LF");
        assert!(app.session.doc(doc).unwrap().image.data() == data && app.session.docs[1].image.data() != data);
    }

    #[test]
    fn the_aligned_images_take_one_undo_step() {
        let _one = crate::linejobs::one_operation();
        let mut app = AstroTApp::new();
        app.background_jobs = true;
        let ctx = egui::Context::default();
        let blank = app.session.add_image("blank", Image::filled(64, 64, 1, 0.1).unwrap(), None);
        let image = app.session.doc(blank).unwrap().image.clone();
        let window = app.state.add_window("tool", WindowKind::About, [300.0, 200.0]);
        app.start_alignment(&ctx, window, vec![(blank, image)], json!({ "file": "no such file.fit" }));
        wait(&mut app, &ctx);
        assert!(app.session.doc(blank).unwrap().undo.is_empty(), "an image that fails stays as it was");
        assert!(app.session.log.iter().any(|l| l.text.starts_with("Image 1: registration failed")));
    }

    #[test]
    fn a_tool_without_an_image_runs_in_the_background_and_opens_what_it_makes() {
        let _one = crate::linejobs::one_operation();
        let mut app = AstroTApp::new();
        app.background_jobs = true;
        let window = app.state.add_window("tool", WindowKind::About, [300.0, 200.0]);
        let dir = std::env::temp_dir().join(format!("astrot_no_image_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        astrot_io::save(dir.join("a.fit"), &Image::filled(8, 8, 1, 0.5).unwrap(), &astrot_io::SaveOptions::default()).unwrap();
        app.session.engine.cwd = dir.clone();
        let (_, params) = app.session.engine.parse_words("pm", &["$a$ * 0.5".to_string()]).unwrap();
        app.run_without_image(window, "pm".into(), "Pixel Math".into(), params, "Pixel Math".into(), true).unwrap();
        assert!(app.engine_busy());
        wait(&mut app, &egui::Context::default());
        let log: Vec<_> = app.session.log.iter().map(|l| &l.text).collect();
        assert!(app.session.docs.len() == 1 && app.session.docs[0].title == "Pixel Math", "{log:?}");
        assert!((app.session.docs[0].image.data()[0] - 0.25).abs() < 1e-6);
        assert!(app.state.window(window).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
