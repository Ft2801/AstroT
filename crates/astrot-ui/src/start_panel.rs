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

//! "What would you like to do?": the ways in of the workspace, eight framed buttons in its
//! top right corner. A right click on one puts another function in its place.

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::menus::{Action, UiAction};
use crate::theme::PALETTE;

/// The buttons of the panel: two columns and four rows.
const SLOTS: usize = 8;

/// A function the panel can offer: only the ones that work with no image open.
struct Choice {
    /// The name the settings keep.
    id: &'static str,
    label: &'static str,
    group: &'static str,
    action: Action,
}

const fn c(id: &'static str, label: &'static str, group: &'static str, action: Action) -> Choice {
    Choice { id, label, group, action }
}

const GROUPS: [&str; 4] = ["Open", "Stacking", "Utilities", "Application"];

const CHOICES: &[Choice] = &[
    c("open_image", "Open Image", "Open", Action::Ui(UiAction::OpenFile)),
    c("open_project", "Open Project", "Open", Action::Ui(UiAction::ProjectOpen)),
    c("new_project", "New Workspace Project", "Open", Action::Ui(UiAction::ProjectNew)),
    c("run_script", "Run Script", "Stacking", Action::Ui(UiAction::RunScript)),
    c("convert_raw", "Convert RAW to FITS", "Stacking", Action::Ui(UiAction::ConvertRaw)),
    c("convert", "Convert Images to Sequence", "Stacking", Action::Tool("convert")),
    c("calibration", "Calibration", "Stacking", Action::Ui(UiAction::Preprocessing)),
    c("registration", "Registration", "Stacking", Action::Ui(UiAction::Registration)),
    c("stacking", "Stacking", "Stacking", Action::Ui(UiAction::Stacking)),
    c("sort", "Sort Frames", "Stacking", Action::Ui(UiAction::SortFrames)),
    c("solar_objects", "Asteroids and Comets", "Utilities", Action::Ui(UiAction::SolarObjects)),
    c("moving_objects", "Asteroid Measurement", "Utilities", Action::Ui(UiAction::MovingObjects)),
    c("period", "Period Analysis", "Utilities", Action::Ui(UiAction::Period)),
    c("light_curve", "Light Curve", "Utilities", Action::Ui(UiAction::LightCurve)),
    c("nights", "Multi-Night Stacking", "Stacking", Action::Ui(UiAction::MultiNight)),
    c("live_stacking", "Live Stacking", "Stacking", Action::Ui(UiAction::LiveStacking)),
    c("planet_stacking", "Planet Stacking", "Stacking", Action::Ui(UiAction::PlanetStacking)),
    c("surface_mosaic", "Lunar & Solar Mosaic", "Utilities", Action::Tool("surface_mosaic")),
    c("mosaic", "WCS Mosaic Builder", "Utilities", Action::Tool("wcs_mosaic_builder")),
    c("animation", "Export Animation", "Utilities", Action::Ui(UiAction::ExportAnimation)),
    c("batch", "Batch Processing", "Utilities", Action::Ui(UiAction::BatchProcessing)),
    c("headers", "Batch Modify FITS Headers", "Utilities", Action::Tool("header_batch")),
    c("rename", "Batch Rename FITS Files", "Utilities", Action::Tool("batch_rename")),
    c("astrobin", "AstroBin Exporter", "Utilities", Action::Tool("astrobin_export")),
    c("gaia_library", "Gaia Local Library", "Utilities", Action::Tool("gaia_library")),
    c("script_console", "Script Console", "Utilities", Action::Ui(UiAction::ScriptConsole)),
    c("settings", "Settings", "Application", Action::Ui(UiAction::Settings)),
    c("help", "Help & Tutorial", "Application", Action::Ui(UiAction::Help)),
    c("commands", "All Commands", "Application", Action::Ui(UiAction::AllCommands)),
];

/// The panel of a new user, in the order of the work.
const DEFAULT: [&str; SLOTS] =
    ["open_image", "open_project", "run_script", "calibration", "registration", "stacking", "live_stacking", "planet_stacking"];

fn choice(id: &str) -> Option<&'static Choice> {
    CHOICES.iter().find(|c| c.id == id)
}

/// The functions on the panel: the saved ones, or the default where a saved name is unknown or
/// repeated.
fn panel(saved: &[String]) -> [&'static str; SLOTS] {
    let mut out: [Option<&'static str>; SLOTS] = [None; SLOTS];
    for (slot, id) in saved.iter().take(SLOTS).enumerate() {
        let id = choice(id).map(|c| c.id);
        if id.is_some() && !out.contains(&id) {
            out[slot] = id;
        }
    }
    for slot in 0..SLOTS {
        if out[slot].is_none() {
            let free = |id: &&str| !out.contains(&Some(*id));
            out[slot] = Some(DEFAULT[slot]).filter(free).or_else(|| DEFAULT.into_iter().find(free));
        }
    }
    out.map(|id| id.unwrap_or(DEFAULT[0]))
}

/// Puts `id` in `slot`; when it is already on the panel the two change place.
fn put(ids: &mut [&'static str; SLOTS], slot: usize, id: &'static str) {
    if let Some(other) = ids.iter().position(|x| *x == id) {
        ids.swap(slot, other);
    } else {
        ids[slot] = id;
    }
}

impl AstroTApp {
    /// The panel, in the workspace `r`; all the buttons are as wide as the widest. It stays
    /// under the windows, as the shortcuts do.
    pub(crate) fn start_panel(&mut self, ui: &mut egui::Ui, r: Rect) {
        if !self.settings.show_start_panel {
            return;
        }
        const PAD_X: f32 = 20.0;
        const HEIGHT: f32 = 36.0;
        const GAP: f32 = 8.0;
        let p = ui.painter_at(r);
        let font = FontId::proportional(16.0);
        let ids = panel(&self.settings.start_panel);
        let shown: Vec<&'static Choice> = ids.iter().filter_map(|id| choice(id)).collect();
        let width =
            shown.iter().map(|c| p.layout_no_wrap(t(c.label).to_string(), font.clone(), PALETTE.text).size().x).fold(0.0f32, f32::max)
                + 2.0 * PAD_X;
        let right = r.max.x - 25.0;
        let title = t("What would you like to do?");
        p.text(Pos2::new(right, r.min.y + 21.0), Align2::RIGHT_TOP, title, FontId::proportional(19.0), PALETTE.mdi_hint_text);
        let top = r.min.y + 21.0 + 34.0;
        let left = right - 2.0 * width - GAP;
        let mut changed = None;
        for (i, choice) in shown.iter().enumerate() {
            let (row, col) = ((i / 2) as f32, (i % 2) as f32);
            let rect = Rect::from_min_size(Pos2::new(left + col * (width + GAP), top + row * (HEIGHT + GAP)), Vec2::new(width, HEIGHT));
            if rect.max.y > r.max.y - 70.0 || rect.min.x < r.min.x + 25.0 {
                break;
            }
            let resp = ui.interact(rect, egui::Id::unique(("start_panel", i)), Sense::click());
            let (fill, border) = if resp.hovered() || resp.context_menu_opened() {
                (PALETTE.menu_btn_hover, PALETTE.tool_btn_hover_border)
            } else {
                (PALETTE.menu_btn_bg, PALETTE.tool_btn_border)
            };
            p.rect(rect, CornerRadius::same(4), fill, Stroke::new(1.0, border), egui::StrokeKind::Inside);
            p.text(rect.center(), Align2::CENTER_CENTER, t(choice.label), font.clone(), PALETTE.text);
            self.note_rect(&format!("start.{i}"), rect);
            resp.context_menu(|ui| {
                if let Some(ids) = self.start_panel_menu(ui, ids, i) {
                    changed = Some(ids);
                    ui.close();
                }
            });
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Right click to put another function here"));
            if resp.clicked() {
                self.pending.push(match choice.action {
                    Action::Ui(a) => Pending::Ui(a),
                    Action::Tool(name) | Action::Run(name) => Pending::OpenTool(name.to_string()),
                });
            }
        }
        if let Some(ids) = changed {
            self.settings.start_panel = if ids == DEFAULT { Vec::new() } else { ids.iter().map(|s| (*s).to_string()).collect() };
            if let Err(err) = self.settings.save() {
                self.session.log(crate::session::LogLevel::Warning, format!("the settings could not be saved: {err}"));
            }
        }
    }

    /// The menu of the button `slot`: the functions by group, and the return to the defaults.
    /// The new panel, once something is chosen.
    fn start_panel_menu(&mut self, ui: &mut egui::Ui, ids: [&'static str; SLOTS], slot: usize) -> Option<[&'static str; SLOTS]> {
        let mut out = None;
        let reset = t("Reset to Defaults");
        let groups: Vec<&str> = GROUPS.iter().map(|g| t(g)).collect();
        let mut texts = groups.clone();
        texts.push(reset);
        Self::menu_width(ui, &texts, 30.0);
        // The names of the groups start where the text of a row does.
        Self::submenu_style(ui);
        for (group, name) in GROUPS.iter().zip(groups) {
            let list: Vec<&Choice> = CHOICES.iter().filter(|c| c.group == *group).collect();
            let r = ui.menu_button(name, |ui| {
                let texts: Vec<&str> = list.iter().map(|c| t(c.label)).collect();
                Self::menu_width(ui, &texts, 0.0);
                for (c, text) in list.iter().zip(texts) {
                    // The function already in this place is not a choice.
                    let r = Self::menu_row(ui, text, c.id != ids[slot]);
                    self.note_rect(&format!("start.menu.{}", c.id), r.rect);
                    if r.clicked() && c.id != ids[slot] {
                        let mut new = ids;
                        put(&mut new, slot, c.id);
                        out = Some(new);
                    }
                }
            });
            self.note_rect(&format!("start.group.{group}"), r.response.rect);
        }
        ui.separator();
        let r = Self::menu_row(ui, reset, ids != DEFAULT);
        self.note_rect("start.menu.reset", r.rect);
        if r.clicked() && ids != DEFAULT {
            out = Some(DEFAULT);
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::l10n::Lang;

    #[test]
    fn the_saved_panel_is_completed_with_the_defaults() {
        assert_eq!(panel(&[]), DEFAULT);
        let saved: Vec<String> = ["help", "gone", "help", "stacking"].map(String::from).to_vec();
        let ids = panel(&saved);
        assert_eq!((ids[0], ids[3]), ("help", "stacking"));
        let mut one = ids.to_vec();
        one.sort_unstable();
        one.dedup();
        assert_eq!(one.len(), SLOTS, "{ids:?}");
    }

    #[test]
    fn a_function_already_shown_changes_place() {
        let mut ids = DEFAULT;
        put(&mut ids, 0, "stacking");
        assert_eq!((ids[0], ids[5]), ("stacking", "open_image"));
        put(&mut ids, 0, "help");
        assert_eq!(ids[0], "help");
        assert!(!ids.contains(&"stacking"));
    }

    #[test]
    fn every_tool_of_the_panel_opens_without_an_image() {
        assert!(CHOICES.iter().all(|c| GROUPS.contains(&c.group)) && DEFAULT.iter().all(|id| choice(id).is_some()));
        for text in CHOICES.iter().map(|c| c.label).chain(GROUPS) {
            // Some words are the same in a language: a translated one differs in another.
            let translated = [Lang::It, Lang::Es, Lang::Fr, Lang::De].iter().any(|l| crate::l10n::tr(*l, text) != text);
            assert!(translated, "{text} has no translation");
        }
        for c in CHOICES {
            if let Action::Tool(name) = c.action {
                let mut app = AstroTApp::new().without_splash();
                assert!(app.open_tool(name).is_ok(), "{name}");
            }
        }
    }
}
