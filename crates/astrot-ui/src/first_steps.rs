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

//! First Steps: a small card in a corner of the workspace that follows a new user through the
//! first image through a complete workflow, from the stack to the saved picture. It goes on when the
//! step is really done on an image, and passes over what has been done already.

use std::collections::HashMap;

use egui::{Color32, Pos2, Rect, RichText, Vec2};

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::menus::UiAction;
use crate::state::WindowKind;
use crate::theme::PALETTE;

/// An image whose median is under this has not been stretched yet.
const LINEAR_MEDIAN: f32 = 0.08;
const WIDTH: f32 = 380.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Open,
    Crop,
    Gradient,
    Solve,
    Colour,
    Green,
    Aberration,
    Sharpen,
    Denoise,
    Stretch,
    /// The image was stretched before it was opened.
    Stretched,
    Curves,
    Saturation,
    Temperature,
    Stars,
    Contrast,
    Save,
    Done,
}

/// The workflow, in order; [`Step::Stretched`] takes the place of the stretch.
const STEPS: [Step; 16] = [
    Step::Open,
    Step::Crop,
    Step::Gradient,
    Step::Solve,
    Step::Colour,
    Step::Green,
    Step::Aberration,
    Step::Sharpen,
    Step::Denoise,
    Step::Stretch,
    Step::Curves,
    Step::Saturation,
    Step::Temperature,
    Step::Stars,
    Step::Contrast,
    Step::Save,
];

/// The card on screen.
#[derive(Debug, Clone)]
pub(crate) struct FirstSteps {
    step: Step,
    /// The length of the history of each image when the card opened: only what is done after counts.
    before: HashMap<u64, usize>,
    /// The last revision whose brightness was measured, and whether it was still dark.
    linear: Option<(u64, u64, bool)>,
}

struct Text {
    title: &'static str,
    body: &'static str,
    button: &'static str,
}

impl Step {
    fn text(self) -> Text {
        let (title, body, button) = match self {
            Step::Open => (
                "Open an image",
                "A stacked image that has not been stretched yet is the best start. If you only have single frames, the scripts and the Stacking menu turn them into one.",
                "Open Image",
            ),
            Step::Crop => (
                "Crop and rotate",
                "Where the frames did not overlap, a stack has dark or noisy borders that mislead the tools that come next. Draw the box inside the clean area, turn it if you like, and press Apply. If the borders are clean, skip this step.",
                "Open Crop",
            ),
            Step::Solve => (
                "Find the place in the sky",
                "Plate solving recognizes the stars and gives every pixel its coordinates. The color calibration that comes next needs them.",
                "Open the tool",
            ),
            Step::Colour => (
                "Calibrate the color",
                "The photometric calibration compares the stars with a catalog and gives the image its true colors. It needs an internet connection.",
                "Open the tool",
            ),
            Step::Gradient => (
                "Remove the gradients",
                "The lights of the town and the Moon leave the background brighter on one side. ABE measures the background and takes it away. Draw an area around the nebula or the galaxy to keep it out of the measure.",
                "Open the tool",
            ),
            Step::Aberration => (
                "Round the stars",
                "Aberration Remover corrects the stars that the optics stretch, above all in the corners. The first time, download its model from the window.",
                "Open the tool",
            ),
            Step::Sharpen => (
                "Sharpen the details",
                "Cosmic Clarity sharpens the stars and the faint structures while the image is still linear. The first time it asks before it downloads what it needs. Keep the amounts moderate.",
                "Open the tool",
            ),
            Step::Denoise => (
                "Reduce the noise",
                "Choose Denoise in the window and set how strong it is, then press Apply. GraXpert is a free program to install apart; its path goes in the Settings.",
                "Open the tool",
            ),
            Step::Stretch => (
                "Stretch the image",
                "The stretch transforms the pixels of the image to make them really visible. Adjust the values until you like the result, then press Apply.",
                "Open Stretch",
            ),
            Step::Stretched => (
                "This image is already stretched",
                "Its brightness is already spread out, so it needs no stretch: go on with the curves.",
                "Continue",
            ),
            Step::Curves => (
                "Add contrast with the curves",
                "Raise the middle of the curve a little to bring out the faint parts, or draw a gentle S for more contrast, then press Apply.",
                "Open Curves",
            ),
            Step::Saturation => (
                "Bring out the colors",
                "The stretch makes the colors pale: raise the saturation a little at a time, and stop before the background takes a color.",
                "Open the tool",
            ),
            Step::Temperature => (
                "Adjust temperature and tint",
                "Small moves make the image warmer or colder, greener or more magenta. The background should stay a neutral gray.",
                "Open the tool",
            ),
            Step::Stars => (
                "Make the stars smaller",
                "The Stars: MTF Reduction script shrinks the stars, so that the nebula stands out. Press Run in the panel on the right. It uses StarNet, a free program to install apart; its path goes in the Settings.",
                "Open the script",
            ),
            Step::Contrast => (
                "Raise the local contrast",
                "CLAHE strengthens the contrast area by area and gives depth to the nebulae and the galaxies. A low opacity keeps the result natural.",
                "Open the tool",
            ),
            Step::Green => (
                "Remove the green noise",
                "Almost nothing in the sky is green: SCNR takes away the green cast that is left in the background.",
                "Open the tool",
            ),
            Step::Save => (
                "Save the image",
                "Save a 32-bit or 16-bit FITS, XISF or TIFF to work on it again. For a picture to share, Ctrl+E prepares a smaller copy for the web.",
                "Save Image",
            ),
            Step::Done => (
                "Your first image is ready",
                "Ctrl+Z undoes any step, and the History panel changes the settings of an earlier one. The guide explains every tool.",
                "Help & Tutorial",
            ),
        };
        Text { title, body, button }
    }

    /// Whether the step needs an image in colour.
    fn colour_only(self) -> bool {
        matches!(self, Step::Colour | Step::Saturation | Step::Temperature | Step::Green)
    }

    /// The tool the button opens.
    fn tool(self) -> Option<&'static str> {
        Some(match self {
            Step::Crop => "crop_rotate",
            Step::Solve => "platesolve",
            Step::Colour => "pcc",
            Step::Gradient => "abe",
            Step::Aberration => "rar",
            Step::Sharpen => "cosmic_clarity",
            Step::Denoise => "graxpert",
            Step::Stretch => "astro_stretch",
            Step::Curves => "curves",
            Step::Saturation => "saturation",
            Step::Temperature => "temperature_tint",
            Step::Contrast => "clahe",
            Step::Green => "scnr",
            _ => return None,
        })
    }

    /// Whether the `line` of a history does this step, with the tool of the card or a like one.
    fn done_by(self, line: &str) -> bool {
        let (command, params) = line.split_once(' ').unwrap_or((line, ""));
        let params: serde_json::Value = serde_json::from_str(params).unwrap_or_default();
        let mode = params.get("mode").map(|m| m.as_i64().map_or_else(|| m.as_str().unwrap_or_default().to_string(), |n| n.to_string()));
        // sharpen, denoise, both
        let clarity = |modes: &[&str]| command == "cosmic_clarity" && mode.as_deref().is_none_or(|m| modes.contains(&m));
        let denoise = params.get("denoise").and_then(serde_json::Value::as_bool).unwrap_or(false);
        match self {
            Step::Crop => matches!(command, "crop_rotate" | "crop" | "autocrop"),
            Step::Colour => matches!(command, "pcc" | "spcc"),
            Step::Gradient => matches!(command, "abe" | "cbe" | "subsky") || (command == "graxpert" && !denoise),
            Step::Sharpen => clarity(&["0", "2", "sharpen", "both"]),
            Step::Denoise => command == "denoise" || (command == "graxpert" && denoise) || clarity(&["1", "2", "denoise", "both"]),
            Step::Stars => command == "pm",
            _ => self.tool() == Some(command),
        }
    }
}

fn is_linear(data: &[f32]) -> bool {
    let step = (data.len() / 50_000).max(1);
    let mut v: Vec<f32> = data.iter().step_by(step).copied().filter(|x| x.is_finite()).collect();
    let mid = v.len() / 2;
    v.is_empty() || *v.select_nth_unstable_by(mid, f32::total_cmp).1 < LINEAR_MEDIAN
}

impl AstroTApp {
    pub(crate) fn start_first_steps(&mut self) {
        let before = self.session.docs.iter().map(|d| (d.id, d.history.len())).collect();
        self.first_steps = Some(FirstSteps { step: Step::Open, before, linear: None });
    }

    /// For a new user, once the welcome window is closed.
    pub(crate) fn offer_first_steps(&mut self) {
        if self.settings.first_steps_done || self.first_steps.is_some() || !(self.welcome_shown || !self.settings.show_welcome) {
            return;
        }
        if !self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Welcome)) {
            self.start_first_steps();
        }
    }

    fn end_first_steps(&mut self) {
        self.first_steps = None;
        self.settings.first_steps_done = true;
        if let Err(err) = self.settings.save() {
            self.session.log(crate::session::LogLevel::Warning, format!("the settings could not be saved: {err}"));
        }
    }

    /// Whether the active image still has to be stretched.
    fn first_steps_linear(&mut self) -> bool {
        let Some(d) = self.state.active_doc().and_then(|id| self.session.doc(id)) else { return true };
        let key = (d.id, d.revision);
        if let Some((id, revision, linear)) = self.first_steps.as_ref().and_then(|f| f.linear)
            && (id, revision) == key
        {
            return linear;
        }
        let linear = is_linear(d.image.data());
        if let Some(f) = &mut self.first_steps {
            f.linear = Some((key.0, key.1, linear));
        }
        linear
    }

    /// The steps for the active image: a mono one has no colours to work on.
    fn first_steps_list(&self) -> Vec<Step> {
        let mono = self.state.active_doc().and_then(|id| self.session.doc(id)).is_some_and(|d| d.image.channels() < 3);
        STEPS.into_iter().filter(|s| !(mono && s.colour_only())).collect()
    }

    /// Whether the user has already done `step`.
    fn first_steps_done(&mut self, step: Step) -> bool {
        let Some(f) = &self.first_steps else { return false };
        let new = |d: &crate::session::Document| f.before.get(&d.id).copied().unwrap_or(0);
        let ran = |s: Step| self.session.docs.iter().any(|d| d.history.iter().skip(new(d)).any(|line| s.done_by(line)));
        let doc = self.state.active_doc().and_then(|id| self.session.doc(id));
        match step {
            Step::Open => doc.is_some(),
            Step::Solve => ran(step) || doc.is_some_and(|d| astrot_core::wcs::Wcs::from_meta(&d.image.meta).is_some()),
            Step::Stretch => doc.is_some_and(|d| d.history.len() > new(d)) && !self.first_steps_linear(),
            Step::Save => doc.is_some_and(|d| d.path.is_some() && d.history.len() > new(d) && !self.session.is_modified(d.id)),
            Step::Stretched | Step::Done => false,
            _ => ran(step),
        }
    }

    /// Goes on when the user has done what the card asks.
    fn follow_first_steps(&mut self) {
        let Some(step) = self.first_steps.as_ref().map(|f| f.step) else { return };
        if self.first_steps_done(step) {
            self.first_steps_next(step);
        }
    }

    /// To the first step after `step` that is still to be done.
    fn first_steps_next(&mut self, step: Step) {
        let place = |s: Step| STEPS.iter().position(|x| *x == if s == Step::Stretched { Step::Stretch } else { s });
        let at = place(step).unwrap_or(STEPS.len());
        let mut to = Step::Done;
        for next in self.first_steps_list() {
            if place(next) <= Some(at) {
                continue;
            }
            let bright = next == Step::Stretch && !self.first_steps_linear();
            if bright || !self.first_steps_done(next) {
                to = if bright { Step::Stretched } else { next };
                break;
            }
        }
        if let Some(f) = &mut self.first_steps {
            f.step = to;
        }
    }

    /// Shows the script of the star reduction in the console, unless another one is written there.
    fn first_steps_script(&mut self) {
        use crate::jsconsole_data::{MTF_REDUCTION, TEMPLATES};
        let written = self.state.js_editor.trim();
        if (written.is_empty() || TEMPLATES.iter().any(|t| t.1.trim() == written))
            && let Some((_, code)) = TEMPLATES.iter().find(|t| t.0 == MTF_REDUCTION)
        {
            self.state.js_editor = (*code).to_string();
        }
        self.state.right_tab = Some(crate::state::RightTab::Script);
    }

    /// The card, in the bottom left corner of the workspace `area`.
    pub(crate) fn first_steps_ui(&mut self, ctx: &egui::Context, area: Rect) {
        self.follow_first_steps();
        let Some(step) = self.first_steps.as_ref().map(|f| f.step) else { return };
        if area.width() < WIDTH + 40.0 || area.height() < 260.0 {
            return;
        }
        let text = step.text();
        let list = self.first_steps_list();
        let shown = if step == Step::Stretched { Step::Stretch } else { step };
        let count = match list.iter().position(|s| *s == shown) {
            Some(i) => t("{n} of {total}").replace("{n}", &(i + 1).to_string()).replace("{total}", &list.len().to_string()),
            None => t("Done").to_string(),
        };
        let (mut act, mut skip, mut close) = (false, false, false);
        egui::Area::new(egui::Id::unique("astrot.first_steps"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(Pos2::new(area.min.x + 20.0, area.max.y - 20.0))
            .show(ctx, |ui| {
                crate::qt::style(ui);
                egui::Frame::NONE
                    .fill(PALETTE.menu_btn_bg)
                    .stroke(egui::Stroke::new(1.0, PALETTE.highlight))
                    .corner_radius(6)
                    .inner_margin(14)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - 28.0);
                        ui.label(RichText::new(format!("{}  {count}", t("First Steps"))).color(PALETTE.mdi_hint_text));
                        ui.label(RichText::new(t(text.title)).size(18.0).strong().color(Color32::WHITE));
                        ui.add_space(4.0);
                        ui.label(RichText::new(t(text.body)).color(PALETTE.text));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                egui::Button::new(RichText::new(t(text.button)).color(Color32::WHITE))
                                    .fill(PALETTE.highlight)
                                    .min_size(Vec2::new(110.0, 28.0)),
                            );
                            self.note_rect("first_steps.go", r.rect);
                            act = r.clicked();
                            if !matches!(step, Step::Open | Step::Stretched | Step::Done) {
                                let r = ui.add(egui::Button::new(t("Skip")).min_size(Vec2::new(70.0, 28.0)));
                                self.note_rect("first_steps.skip", r.rect);
                                skip = r.clicked();
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let r = ui.add(egui::Button::new(t("Close")).min_size(Vec2::new(70.0, 28.0)));
                                self.note_rect("first_steps.close", r.rect);
                                close = r.clicked();
                            });
                        });
                    });
            });
        if act {
            match step {
                Step::Open => self.pending.push(Pending::Ui(UiAction::OpenFile)),
                Step::Stretched => skip = true,
                Step::Stars => self.first_steps_script(),
                Step::Save => self.pending.push(Pending::Ui(UiAction::SaveFile)),
                Step::Done => {
                    self.pending.push(Pending::Ui(UiAction::Help));
                    close = true;
                }
                _ => self.pending.extend(step.tool().map(|tool| Pending::OpenTool(tool.into()))),
            }
        }
        if skip {
            self.first_steps_next(step);
        }
        if close {
            self.end_first_steps();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn step(app: &AstroTApp) -> Step {
        app.first_steps.as_ref().unwrap().step
    }

    fn push(app: &mut AstroTApp, line: &str, level: f32) {
        let doc = app.state.active_doc().unwrap();
        let d = app.session.docs.iter_mut().find(|d| d.id == doc).unwrap();
        d.history.push(line.into());
        d.revision += 1;
        d.image.data_mut().fill(level);
        app.follow_first_steps();
    }

    fn start(channels: usize, level: f32) -> AstroTApp {
        let mut app = AstroTApp::new().without_splash();
        app.start_first_steps();
        app.follow_first_steps();
        assert_eq!(step(&app), Step::Open);
        let data = vec![level; 64 * 48 * channels];
        let doc = app.session.add_image("m42", astrot_core::Image::from_planar(64, 48, channels, data).unwrap(), None);
        app.show_doc(doc);
        app.follow_first_steps();
        assert_eq!(step(&app), Step::Crop);
        app
    }

    #[test]
    fn the_card_follows_what_is_done_on_the_image() {
        let mut app = start(3, 0.01);
        // a step done early is not asked again
        push(&mut app, "rar {}", 0.01);
        assert_eq!(step(&app), Step::Crop);
        push(&mut app, "crop_rotate {}", 0.01);
        // the gradient would spoil the background the colours are measured on
        assert_eq!(step(&app), Step::Gradient);
        push(&mut app, "abe {}", 0.01);
        assert_eq!(step(&app), Step::Solve);
        push(&mut app, "platesolve {}", 0.01);
        assert_eq!(step(&app), Step::Colour);
        push(&mut app, "pcc {}", 0.01);
        assert_eq!(step(&app), Step::Green);
        push(&mut app, "scnr {}", 0.01);
        assert_eq!(step(&app), Step::Sharpen);
        push(&mut app, "cosmic_clarity {\"mode\":1}", 0.01);
        assert_eq!(step(&app), Step::Sharpen, "that was a denoise");
        push(&mut app, "cosmic_clarity {\"mode\":0}", 0.01);
        assert_eq!(step(&app), Step::Stretch);
        push(&mut app, "ghs {}", 0.2);
        for (at, line) in [
            (Step::Curves, "curves {}"),
            (Step::Saturation, "saturation {}"),
            (Step::Temperature, "temperature_tint {}"),
            (Step::Stars, "pm {}"),
            (Step::Contrast, "clahe {}"),
        ] {
            assert_eq!(step(&app), at);
            push(&mut app, line, 0.25);
        }
        assert_eq!(step(&app), Step::Save);
        let d = app.session.docs.last_mut().unwrap();
        d.path = Some("m42.fit".into());
        d.clean_revision = d.revision;
        app.follow_first_steps();
        assert_eq!(step(&app), Step::Done);
    }

    #[test]
    fn a_stretched_image_goes_to_the_curves_and_a_mono_one_has_no_colours() {
        let mut app = start(1, 0.3);
        assert_eq!(app.first_steps_list().len(), 12);
        let mut seen = Vec::new();
        while step(&app) != Step::Done {
            seen.push(step(&app));
            app.first_steps_next(step(&app));
        }
        assert!(seen.contains(&Step::Stretched) && !seen.contains(&Step::Stretch));
        assert!(!seen.iter().any(|s| s.colour_only()) && seen.len() == 11, "{seen:?}");
    }

    #[test]
    fn abe_keeps_the_colours_that_were_calibrated() {
        let mut app = start(3, 0.01);
        let level = |app: &mut AstroTApp| {
            let id = app.open_tool("abe").unwrap();
            let at = app.state.windows.iter().position(|w| w.id == id).unwrap();
            match app.state.windows.remove(at).kind {
                WindowKind::Tool { values, .. } => values["normalize"].as_bool(),
                _ => None,
            }
        };
        assert_eq!(level(&mut app), Some(true));
        push(&mut app, "pcc {}", 0.01);
        app.state.active = app.state.active_doc().and_then(|d| app.state.image_window_of(d));
        assert_eq!(level(&mut app), Some(false));
    }

    #[test]
    fn a_script_on_an_image_opens_no_second_window() {
        let mut app = start(1, 0.2);
        let doc = app.state.active_doc().unwrap();
        let windows = app.state.windows.len();
        let (tx, rx) = std::sync::mpsc::channel();
        app.js_host_call(crate::jsconsole::HostCall::Exec { id: doc as i64, cmd: "offset 0.1".into() }, tx.clone());
        assert!(matches!(rx.recv(), Ok(crate::jsconsole::HostReply::Text(_))));
        app.js_host_call(crate::jsconsole::HostCall::Refresh { id: doc as i64 }, tx);
        assert_eq!(app.state.windows.len(), windows);
        assert_eq!(app.state.active_doc(), Some(doc));
    }

    #[test]
    fn every_step_opens_a_tool_that_exists() {
        let app = AstroTApp::new().without_splash();
        for tool in STEPS.iter().filter_map(|s| s.tool()) {
            assert_eq!(app.session.engine.find(tool).map(|c| c.name), Some(tool), "the history keeps this name");
        }
    }

    #[test]
    fn the_script_of_the_stars_does_not_replace_a_written_one() {
        let mut app = AstroTApp::new().without_splash();
        app.state.js_editor.clear();
        app.first_steps_script();
        assert!(app.state.js_editor.contains("MTF Star Reduction"));
        app.state.js_editor = "my script".into();
        app.first_steps_script();
        assert_eq!(app.state.js_editor, "my script");
    }
}
