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
//! first image: open it, crop the edges of the stack, stretch it, add contrast. It goes on when
//! the step is really done on an image, not at the press of a Next button.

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
    Stretch,
    /// The image was stretched before it was opened.
    Stretched,
    Curves,
    Done,
}

/// The card on screen.
#[derive(Debug, Clone)]
pub(crate) struct FirstSteps {
    step: Step,
    /// The length of the history of each image when the step began: only what is done after counts.
    before: HashMap<u64, usize>,
    /// The last revision whose brightness was measured, and whether it was still dark.
    linear: Option<(u64, u64, bool)>,
}

struct Text {
    count: &'static str,
    title: &'static str,
    body: &'static str,
    button: &'static str,
}

impl Step {
    fn text(self) -> Text {
        let (count, title, body, button) = match self {
            Step::Open => (
                "1 of 4",
                "Open an image",
                "A stacked image that has not been stretched yet is the best start. If you only have single frames, the scripts and the Stacking menu turn them into one.",
                "Open Image",
            ),
            Step::Crop => (
                "2 of 4",
                "Crop off the stacking edges",
                "Where the frames did not overlap, a stack has dark or noisy borders that mislead the tools that come next. Draw the box inside the clean area and press Apply. If the borders are clean, skip this step.",
                "Open Crop",
            ),
            Step::Stretch => (
                "3 of 4",
                "Stretch the image",
                "The data of a stack are almost all near black. The display of the toolbar only brightens the view: the stretch changes the image itself. Press Apply when it looks right.",
                "Open Stretch",
            ),
            Step::Stretched => (
                "3 of 4",
                "This image is already stretched",
                "Its brightness is already spread out, so it needs no stretch: go on with the curves.",
                "Continue",
            ),
            Step::Curves => (
                "4 of 4",
                "Add contrast with the curves",
                "Raise the middle of the curve a little to bring out the faint parts, or draw a gentle S for more contrast, then press Apply.",
                "Open Curves",
            ),
            Step::Done => (
                "Done",
                "Your first image is ready",
                "Ctrl+Z undoes any step. A complete workflow also removes the gradients and calibrates the colour before the stretch: the guide explains how.",
                "Help & Tutorial",
            ),
        };
        Text { count, title, body, button }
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
        self.first_steps = Some(FirstSteps { step: Step::Open, before: HashMap::new(), linear: None });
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

    fn first_steps_go(&mut self, step: Step) {
        let before = self.session.docs.iter().map(|d| (d.id, d.history.len())).collect();
        if let Some(f) = &mut self.first_steps {
            f.step = step;
            f.before = before;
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

    /// Goes on when the user has done what the card asks.
    fn follow_first_steps(&mut self) {
        let Some(f) = &self.first_steps else { return };
        let step = f.step;
        // The commands run on the images since the step began.
        let done: Vec<&str> = self
            .session
            .docs
            .iter()
            .flat_map(|d| d.history.iter().skip(f.before.get(&d.id).copied().unwrap_or(0)))
            .filter_map(|h| h.split_whitespace().next())
            .collect();
        let ran = |names: &[&str]| done.iter().any(|c| names.contains(c));
        let next = match step {
            Step::Open => self.state.active_doc().is_some(),
            Step::Crop => ran(&["crop_rotate", "crop", "autocrop"]),
            Step::Stretch => {
                let any = !done.is_empty();
                any && !self.first_steps_linear()
            }
            Step::Curves => ran(&["curves"]),
            Step::Stretched | Step::Done => false,
        };
        if next {
            self.first_steps_next(step);
        }
    }

    fn first_steps_next(&mut self, step: Step) {
        let to = match step {
            Step::Open => Step::Crop,
            Step::Crop if self.first_steps_linear() => Step::Stretch,
            Step::Crop => Step::Stretched,
            Step::Stretch | Step::Stretched => Step::Curves,
            Step::Curves | Step::Done => Step::Done,
        };
        self.first_steps_go(to);
    }

    /// The card, in the bottom left corner of the workspace `area`.
    pub(crate) fn first_steps_ui(&mut self, ctx: &egui::Context, area: Rect) {
        self.follow_first_steps();
        let Some(step) = self.first_steps.as_ref().map(|f| f.step) else { return };
        if area.width() < WIDTH + 40.0 || area.height() < 260.0 {
            return;
        }
        let text = step.text();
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
                        ui.label(RichText::new(format!("{}  {}", t("First Steps"), t(text.count))).color(PALETTE.mdi_hint_text));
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
                            if step == Step::Crop {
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
                Step::Crop => self.pending.push(Pending::OpenTool("crop_rotate".into())),
                Step::Stretch => self.pending.push(Pending::OpenTool("stat_stretch".into())),
                Step::Stretched => skip = true,
                Step::Curves => self.pending.push(Pending::OpenTool("curves".into())),
                Step::Done => {
                    self.pending.push(Pending::Ui(UiAction::Help));
                    close = true;
                }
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

    #[test]
    fn the_card_follows_what_is_done_on_the_image() {
        let mut app = AstroTApp::new().without_splash();
        let step = |app: &AstroTApp| app.first_steps.as_ref().map(|f| f.step);
        app.start_first_steps();
        app.follow_first_steps();
        assert_eq!(step(&app), Some(Step::Open));
        let data = (0..64 * 48).map(|i| 0.01 + 0.0001 * (i % 40) as f32).collect();
        let doc = app.session.add_image("m42", astrot_core::Image::from_planar(64, 48, 1, data).unwrap(), None);
        app.show_doc(doc);
        app.follow_first_steps();
        assert_eq!(step(&app), Some(Step::Crop));
        // Another tool does not end the step.
        let push = |app: &mut AstroTApp, line: &str, level: f32| {
            let d = app.session.docs.iter_mut().find(|d| d.id == doc).unwrap();
            d.history.push(line.into());
            d.revision += 1;
            d.image.data_mut().fill(level);
        };
        push(&mut app, "abe {}", 0.01);
        app.follow_first_steps();
        assert_eq!(step(&app), Some(Step::Crop));
        push(&mut app, "crop_rotate {}", 0.01);
        app.follow_first_steps();
        assert_eq!(step(&app), Some(Step::Stretch));
        push(&mut app, "ghs {}", 0.2);
        app.follow_first_steps();
        assert_eq!(step(&app), Some(Step::Curves));
        push(&mut app, "curves {}", 0.25);
        app.follow_first_steps();
        assert_eq!(step(&app), Some(Step::Done));
    }

    #[test]
    fn a_stretched_image_goes_to_the_curves() {
        let mut app = AstroTApp::new().without_splash();
        app.start_first_steps();
        let doc = app.session.add_image("m42", astrot_core::Image::from_planar(32, 32, 1, vec![0.3; 1024]).unwrap(), None);
        app.show_doc(doc);
        app.follow_first_steps();
        app.first_steps_next(Step::Crop);
        assert_eq!(app.first_steps.as_ref().map(|f| f.step), Some(Step::Stretched));
    }
}
