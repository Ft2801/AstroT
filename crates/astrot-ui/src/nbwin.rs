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

//! The steps of the Narrowband Extraction window, on the worker thread: the Gaia spectra of the
//! field, the mixing matrix fitted on them, and the two lines opened as new views.

use astrot_core::{Error, Image};
use astrot_engine::{Engine, Outcome};
use serde_json::{Value, json};

use crate::app::AstroTApp;
use crate::continuumjob::Done;
use crate::session::LogLevel;
use crate::state::WindowKind;

type Ran = Result<(Outcome, Vec<(String, Image)>), String>;

/// Runs `command` on a copy of the image: the engine keeps its own.
fn run_on(engine: &mut Engine, image: Image, command: &str, params: &Value) -> Ran {
    let saved = (engine.image.take(), engine.image_path.take(), engine.mask.take());
    engine.image = Some(image);
    let result = astrot_core::catch_panic("nbextract", || engine.exec_json(command, params));
    (engine.image, engine.image_path, engine.mask) = saved;
    let out = result.map_err(|e| match e {
        Error::Cancelled => crate::linejobs::STOPPED.to_string(),
        e => crate::dialogs::plain_error(&e.to_string()),
    })?;
    let data = out.data.clone().unwrap_or_default();
    let mut images = Vec::new();
    for (k, file) in data["files"].as_array().into_iter().flatten().filter_map(Value::as_str).enumerate() {
        let image = astrot_io::load(std::path::Path::new(file)).map_err(|e| e.to_string());
        let _ = std::fs::remove_file(file);
        images.push((format!("{} (NBExtract)", data["lines"][k].as_str().unwrap_or_default()), image?));
    }
    Ok((out, images))
}

impl AstroTApp {
    /// One step of the window: `nb_spectra`, `nb_calibrate` or `nb_extract`.
    pub(crate) fn nbextract_step(&mut self, id: u64, step: &'static str) {
        let ctx = self.repaint.clone().unwrap_or_default();
        let say = |text: String| ctx.data_mut(|d| d.insert_temp(crate::tstar_dialogs::nbextract_result_id(id), text));
        let Some(WindowKind::Tool { target, values, .. }) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let Some(image) = target.and_then(|d| self.session.doc(d)).map(|d| d.image.clone()) else {
            say(crate::l10n::t("No image").to_string());
            return;
        };
        let mut params = values;
        let mut command = "nbextract";
        match step {
            "nb_spectra" => {
                command = "gaia_library";
                params = json!({ "action": "download", "stars": false, "mag": 17.0, "max": 1000.0 });
            }
            "nb_calibrate" => {
                params["matrix"] = json!("");
                params["calibrate"] = json!(true);
                (params["q1"], params["q2"]) = (Value::Null, Value::Null);
            }
            _ => {
                let dir = astrot_core::scratch::views();
                let _ = std::fs::create_dir_all(&dir);
                params["out"] = json!(dir.join(format!("nbextract{id}")).to_string_lossy());
                if params["matrix"].as_str().unwrap_or_default().trim().is_empty() {
                    if !params["fallback"].as_bool().unwrap_or(false) {
                        let text = crate::l10n::t("Please run Step 2: Calibrate Mixing Matrix first.").to_string();
                        self.session.log(LogLevel::Warning, text.clone());
                        say(text);
                        return;
                    }
                    // the weights of the calibration the run makes itself
                    (params["q1"], params["q2"]) = (Value::Null, Value::Null);
                }
            }
        }
        say(crate::l10n::t("Processing...").to_string());
        let done = move |ran: Ran| -> Done { Box::new(move |app, ctx| app.nbextract_done(ctx, id, step, ran)) };
        let stopped = done(Err(crate::linejobs::STOPPED.to_string()));
        self.start_window_work(&ctx, id, move |engine| done(run_on(engine, image, command, &params)), stopped);
    }

    fn nbextract_done(&mut self, ctx: &egui::Context, id: u64, step: &str, ran: Ran) {
        let say = |text: String| ctx.data_mut(|d| d.insert_temp(crate::tstar_dialogs::nbextract_result_id(id), text));
        let (out, images) = match ran {
            Ok(done) => done,
            Err(e) => {
                let text = crate::l10n::t_dyn(&e).to_string();
                self.session.log(LogLevel::Error, text.clone());
                say(text);
                return;
            }
        };
        for m in &out.messages {
            self.session.log(LogLevel::Info, m.clone());
        }
        let data = out.data.unwrap_or_default();
        if step == "nb_calibrate"
            && let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(id).map(|w| &mut w.kind)
        {
            let matrix: Vec<String> =
                data["matrix"].as_array().into_iter().flatten().filter_map(Value::as_f64).map(|v| format!("{v:e}")).collect();
            values["matrix"] = json!(matrix.join(","));
            for (k, key) in ["q1", "q2"].into_iter().enumerate() {
                values[key] = data["auto_q"][k].clone();
            }
        }
        let text: Vec<String> = out.messages.iter().map(|m| crate::l10n::t_dyn(m).to_string()).collect();
        say(text.join("\n"));
        for (title, image) in images {
            let doc = self.session.add_image(title, image, None);
            self.show_doc(doc);
        }
    }
}
