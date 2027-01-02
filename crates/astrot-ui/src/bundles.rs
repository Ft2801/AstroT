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

//! The Bundles and Workflows window: the reference's Function Bundles (`function_bundle.py`, named
//! sequences of commands with their settings), View Bundles (`bundles.py`, named groups of open
//! images a bundle or a command is applied to at once) and the Workflow Assistant
//! (`workflows.py`, the steps of a bundle run one at a time, with their notes). A step is a
//! command and its parameters: typed as a command line, or taken from the history of the active
//! image (what dragging a tool's shortcut onto a bundle does in the reference).

use crate::qt::QuietScroll;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::{AstroTApp, Pending};
use crate::session::LogLevel;
use crate::state::WindowKind;

/// One step: a command, its parameters, whether it runs, and the note the workflow shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub command: String,
    pub params: Value,
    pub enabled: bool,
    #[serde(default)]
    pub note: String,
}

impl Step {
    /// The step as a line of the list: the command and its parameters.
    pub fn label(&self) -> String {
        let params = match &self.params {
            Value::Object(m) if m.is_empty() => String::new(),
            Value::Null => String::new(),
            other => format!(" {other}"),
        };
        format!("{}{params}", self.command)
    }
}

/// A Function Bundle: a named sequence of steps.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FunctionBundle {
    pub name: String,
    pub steps: Vec<Step>,
}

/// A View Bundle: a named group of open images.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewBundle {
    pub name: String,
    pub docs: Vec<u64>,
}

/// What the Bundles and Workflows window holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BundlesForm {
    /// 0 Function Bundles, 1 View Bundles, 2 Workflow.
    pub tab: usize,
    pub bundles: Vec<FunctionBundle>,
    pub views: Vec<ViewBundle>,
    pub bundle: Option<usize>,
    pub step: Option<usize>,
    pub view: Option<usize>,
    /// The command line typed for a new step.
    pub line: String,
    /// The name typed for a new bundle.
    pub name: String,
    /// Apply to the active image (false) or to the selected View Bundle (true).
    pub to_views: bool,
    /// The next step of the workflow.
    pub cursor: usize,
    pub log: Vec<String>,
    pub loaded: bool,
}

/// The file the Function Bundles are kept in.
fn store_path() -> std::path::PathBuf {
    astrot_core::dirs::data_home().unwrap_or_else(std::env::temp_dir).join("AstroT").join("function_bundles.json")
}

pub(crate) fn load_bundles() -> Vec<FunctionBundle> {
    std::fs::read_to_string(store_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_bundles(bundles: &[FunctionBundle]) -> Result<(), String> {
    let path = store_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // a list that cannot be read is kept aside, not written over
    if std::fs::read(&path).is_ok_and(|old| !old.is_empty() && serde_json::from_slice::<Vec<FunctionBundle>>(&old).is_err()) {
        std::fs::rename(&path, path.with_extension("unreadable.json")).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(bundles).map_err(|e| e.to_string())?;
    astrot_core::atomic::save(&path, text).map_err(|e| e.to_string())
}

/// A history entry of a document (`"command {params}"`) as a step.
pub(crate) fn step_of_history(entry: &str) -> Option<Step> {
    let (command, params) = match entry.split_once(' ') {
        Some((c, p)) => (c, serde_json::from_str(p.trim()).ok()?),
        None => (entry, Value::Object(Default::default())),
    };
    (!command.trim().is_empty()).then(|| Step { command: command.trim().to_string(), params, enabled: true, note: String::new() })
}

impl AstroTApp {
    /// The reference `Function Bundles...` / `View Bundles...` / `Workflow Assistant...`: one window.
    pub(crate) fn open_bundles(&mut self) {
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Bundles(_))).map(|w| w.id) {
            self.state.activate(existing);
            return;
        }
        self.state.add_window("Bundles and Workflows", WindowKind::Bundles(Box::default()), [760.0, 520.0]);
    }

    /// A step from a command line, parsed by the engine as the console parses it.
    fn step_of_line(&self, line: &str) -> Result<Step, String> {
        let words = astrot_engine::words::split(line).map_err(|e| e.to_string())?;
        let (name, args) = words.split_first().ok_or("Type a command")?;
        let (command, params) = self.session.engine.parse_words(name, args).map_err(|e| e.to_string())?;
        Ok(Step { command, params, enabled: true, note: String::new() })
    }

    /// Run `steps` on every target image, logging each result.
    fn run_steps(&mut self, f: &mut BundlesForm, steps: &[Step]) {
        let targets: Vec<u64> = if f.to_views {
            f.view.and_then(|i| f.views.get(i)).map(|v| v.docs.clone()).unwrap_or_default()
        } else {
            self.state.active_doc().into_iter().collect()
        };
        let targets: Vec<u64> = targets.into_iter().filter(|d| self.session.doc(*d).is_some()).collect();
        if targets.is_empty() {
            f.log.push(if f.to_views { "The View Bundle has no open image.".into() } else { "No image: open one first.".into() });
            return;
        }
        for doc in targets {
            let title = self.session.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
            for step in steps.iter().filter(|s| s.enabled) {
                match self.session.apply(doc, &step.command, &step.params) {
                    Ok(_) => f.log.push(format!("{title}: {} done", step.command)),
                    Err(e) => {
                        f.log.push(format!("{title}: {} failed: {e}", step.command));
                        self.session.log(LogLevel::Error, format!("{}: {e}", step.command));
                        break;
                    }
                }
            }
        }
    }

    pub(crate) fn bundles_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        use crate::qt;
        let Some(WindowKind::Bundles(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        qt::style(ui);
        if !f.loaded {
            f.bundles = load_bundles();
            f.loaded = true;
        }
        let before = f.bundles.clone();
        qt::row(ui, |ui| {
            for (i, name) in ["Function Bundles", "View Bundles", "Workflow"].iter().enumerate() {
                let r = ui.add(egui::Button::new(crate::l10n::t(name)).selected(f.tab == i).min_size(egui::vec2(130.0, qt::ROW_H)));
                if r.clicked() {
                    f.tab = i;
                }
            }
        });
        ui.add_space(qt::SPACING);
        // The page fills what the window has left above the Apply To box, the log and the Close
        // button, as measured in the frame before: the button row ends on the bottom edge.
        let fill = egui::Id::unique(("bundles.fill", id));
        let room = crate::qt::fill_height(ui, fill, 150.0, 80.0);
        match f.tab {
            0 => self.function_bundles_tab(ui, id, &mut f, room),
            1 => self.view_bundles_tab(ui, id, &mut f, room),
            _ => self.workflow_tab(ui, &mut f, room),
        }
        // Where the bundles run and what they did.
        qt::group(ui, crate::l10n::t("Apply To"), |ui| {
            qt::row(ui, |ui| {
                ui.radio_value(&mut f.to_views, false, crate::l10n::t("Active image"));
                let names: Vec<String> = crate::parx::map_collect(&f.views[..], |v| v.name.clone());
                ui.add_enabled_ui(!names.is_empty(), |ui| {
                    ui.radio_value(&mut f.to_views, true, crate::l10n::t("View Bundle:"));
                    let options: Vec<(String, String)> = names.iter().enumerate().map(|(i, n)| (i.to_string(), n.clone())).collect();
                    let mut cur = f.view.map(|v| v.to_string()).unwrap_or_default();
                    if qt::combo(ui, ("bundles.target", id), &mut cur, &options, 180.0) {
                        f.view = cur.parse().ok();
                    }
                });
            });
        });
        egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(6).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("bundles.log", id))
                .max_height(60.0)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for line in f.log.iter().rev().take(50).rev() {
                        ui.label(
                            egui::RichText::new(crate::l10n::t(line))
                                .monospace()
                                .size(crate::theme::TEXT)
                                .color(egui::Color32::from_gray(200)),
                        );
                    }
                });
        });
        let mut close = false;
        qt::row(ui, |ui| qt::right(ui, |ui| close = qt::button(ui, "Close", false).clicked()));
        crate::qt::fill_end(ui, fill);
        if f.bundles != before
            && let Err(e) = save_bundles(&f.bundles)
        {
            f.log.push(format!("The bundles could not be saved: {e}"));
        }
        if close {
            self.pending.push(Pending::CloseWindow(id));
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Bundles(f);
        }
    }

    /// A list of names with its selection; returns the index clicked.
    fn name_list(ui: &mut egui::Ui, salt: (&str, u64), names: &[String], selected: Option<usize>, height: f32) -> Option<usize> {
        let mut clicked = None;
        egui::Frame::NONE.fill(crate::qt::BASE).corner_radius(4).inner_margin(4).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(salt).max_height(height).auto_shrink([false, false]).aside(ui, |ui| {
                if names.is_empty() {
                    ui.label(egui::RichText::new(crate::l10n::t("(none)")).color(egui::Color32::from_gray(140)));
                }
                for (i, n) in names.iter().enumerate() {
                    if crate::qt::list_row(ui, selected == Some(i), crate::l10n::t(n)).clicked() {
                        clicked = Some(i);
                    }
                }
            });
        });
        clicked
    }

    fn function_bundles_tab(&mut self, ui: &mut egui::Ui, id: u64, f: &mut BundlesForm, room: f32) {
        use crate::qt;
        let width = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(width * 0.32, room), egui::Layout::top_down(egui::Align::Min), |ui| {
                qt::group(ui, crate::l10n::t("Bundles"), |ui| {
                    let names: Vec<String> = crate::parx::map_collect(&f.bundles[..], |b| format!("{} ({})", b.name, b.steps.len()));
                    if let Some(i) = Self::name_list(ui, ("bundles.list", id), &names, f.bundle, (room - 110.0).max(32.0)) {
                        f.bundle = Some(i);
                        f.step = None;
                        f.cursor = 0;
                    }
                    qt::row(ui, |ui| {
                        ui.add_sized(
                            [ui.available_width() - qt::button_width(ui, crate::l10n::t("Add")), qt::ROW_H],
                            egui::TextEdit::singleline(&mut f.name).hint_text(crate::l10n::t("New bundle name")),
                        );
                        if ui.button(crate::l10n::t("Add")).clicked() && !f.name.trim().is_empty() {
                            f.bundles.push(FunctionBundle { name: f.name.trim().to_string(), steps: Vec::new() });
                            f.bundle = Some(f.bundles.len() - 1);
                            f.name.clear();
                        }
                    });
                    qt::row(ui, |ui| {
                        if ui.add_enabled(f.bundle.is_some(), egui::Button::new(crate::l10n::t("Delete"))).clicked()
                            && let Some(i) = f.bundle.take()
                        {
                            f.bundles.remove(i);
                        }
                        if ui.add_enabled(f.bundle.is_some(), egui::Button::new(crate::l10n::t("Duplicate"))).clicked()
                            && let Some(b) = f.bundle.and_then(|i| f.bundles.get(i)).cloned()
                        {
                            f.bundles.push(FunctionBundle { name: format!("{} copy", b.name), steps: b.steps });
                        }
                    });
                });
            });
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), room), egui::Layout::top_down(egui::Align::Min), |ui| {
                qt::group(ui, crate::l10n::t("Steps"), |ui| {
                    let Some(bi) = f.bundle.filter(|i| *i < f.bundles.len()) else {
                        ui.label(crate::l10n::t("Choose or add a bundle."));
                        return;
                    };
                    let mut remove = None;
                    let mut swap = None;
                    egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(4).show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("bundles.steps", id))
                            .max_height((room - 140.0).max(32.0))
                            .auto_shrink([false, false])
                            .aside(ui, |ui| {
                                let n = f.bundles[bi].steps.len();
                                for si in 0..n {
                                    ui.horizontal(|ui| {
                                        let step = &mut f.bundles[bi].steps[si];
                                        qt::check(ui, &mut step.enabled, "");
                                        let label = step.label();
                                        let label = egui::RichText::new(label).monospace().size(crate::theme::TEXT);
                                        if crate::qt::list_row(ui, f.step == Some(si), label).clicked() {
                                            f.step = Some(si);
                                        }
                                    });
                                }
                            });
                    });
                    qt::row(ui, |ui| {
                        let sel = f.step.filter(|s| *s < f.bundles[bi].steps.len());
                        if ui.add_enabled(sel.is_some_and(|s| s > 0), egui::Button::new(crate::l10n::t("Up"))).clicked() {
                            swap = sel.map(|s| (s, s - 1));
                        }
                        if ui
                            .add_enabled(sel.is_some_and(|s| s + 1 < f.bundles[bi].steps.len()), egui::Button::new(crate::l10n::t("Down")))
                            .clicked()
                        {
                            swap = sel.map(|s| (s, s + 1));
                        }
                        if ui.add_enabled(sel.is_some(), egui::Button::new(crate::l10n::t("Remove"))).clicked() {
                            remove = sel;
                        }
                        if ui.add_enabled(!f.bundles[bi].steps.is_empty(), egui::Button::new(crate::l10n::t("Run Bundle"))).clicked() {
                            let steps = f.bundles[bi].steps.clone();
                            self.run_steps(f, &steps);
                        }
                    });
                    if let Some((a, b)) = swap {
                        f.bundles[bi].steps.swap(a, b);
                        f.step = Some(b);
                    }
                    if let Some(s) = remove {
                        f.bundles[bi].steps.remove(s);
                        f.step = None;
                    }
                    if let Some(s) = f.step.filter(|s| *s < f.bundles[bi].steps.len()) {
                        qt::row(ui, |ui| {
                            qt::label(ui, "Note:");
                            ui.add_sized(
                                [ui.available_width(), qt::ROW_H],
                                egui::TextEdit::singleline(&mut f.bundles[bi].steps[s].note)
                                    .hint_text(crate::l10n::t("What this step is for")),
                            );
                        });
                    }
                    qt::row(ui, |ui| {
                        let w = (ui.available_width() - qt::button_room(ui, "Add Step")).max(80.0);
                        ui.add_sized(
                            [w, qt::ROW_H],
                            egui::TextEdit::singleline(&mut f.line).hint_text(crate::l10n::t("Command line, e.g. asinh -beta=10")),
                        );
                        if ui.button(crate::l10n::t("Add Step")).clicked() {
                            match self.step_of_line(f.line.trim()) {
                                Ok(step) => {
                                    f.bundles[bi].steps.push(step);
                                    f.line.clear();
                                }
                                Err(e) => f.log.push(e),
                            }
                        }
                    });
                    // The steps already applied to the active image, the settings they ran with.
                    let history: Vec<String> =
                        self.state.active_doc().and_then(|d| self.session.doc(d)).map(|d| d.history.clone()).unwrap_or_default();
                    qt::row(ui, |ui| {
                        let options: Vec<(String, String)> = history
                            .iter()
                            .enumerate()
                            .rev()
                            .filter_map(|(i, h)| step_of_history(h).map(|s| (i.to_string(), s.label())))
                            .collect();
                        let mut cur = String::new();
                        ui.add_enabled_ui(!options.is_empty(), |ui| {
                            let w = ui.available_width() - 8.0;
                            ui.scope(|ui| {
                                egui::ComboBox::from_id_salt(("bundles.history", id))
                                    .width(w)
                                    .selected_text(crate::l10n::t("Add a step from the history of the active image"))
                                    .show_ui(ui, |ui| {
                                        for (v, l) in &options {
                                            if crate::qt::menu_item(ui, false, crate::l10n::t(l)).clicked() {
                                                cur = v.clone();
                                            }
                                        }
                                    });
                            });
                        });
                        if let Some(step) = cur.parse::<usize>().ok().and_then(|i| history.get(i)).and_then(|h| step_of_history(h)) {
                            f.bundles[bi].steps.push(step);
                        }
                    });
                });
            });
        });
    }

    fn view_bundles_tab(&mut self, ui: &mut egui::Ui, id: u64, f: &mut BundlesForm, room: f32) {
        use crate::qt;
        let width = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(width * 0.32, room), egui::Layout::top_down(egui::Align::Min), |ui| {
                qt::group(ui, crate::l10n::t("View Bundles"), |ui| {
                    let names: Vec<String> = crate::parx::map_collect(&f.views[..], |v| format!("{} ({})", v.name, v.docs.len()));
                    if let Some(i) = Self::name_list(ui, ("views.list", id), &names, f.view, (room - 110.0).max(32.0)) {
                        f.view = Some(i);
                    }
                    qt::row(ui, |ui| {
                        ui.add_sized(
                            [ui.available_width() - qt::button_width(ui, crate::l10n::t("Add")), qt::ROW_H],
                            egui::TextEdit::singleline(&mut f.name).hint_text(crate::l10n::t("New View Bundle")),
                        );
                        if ui.button(crate::l10n::t("Add")).clicked() && !f.name.trim().is_empty() {
                            f.views.push(ViewBundle { name: f.name.trim().to_string(), docs: Vec::new() });
                            f.view = Some(f.views.len() - 1);
                            f.name.clear();
                        }
                    });
                    if ui.add_enabled(f.view.is_some(), egui::Button::new(crate::l10n::t("Delete"))).clicked()
                        && let Some(i) = f.view.take()
                    {
                        f.views.remove(i);
                        f.to_views = false;
                    }
                });
            });
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), room), egui::Layout::top_down(egui::Align::Min), |ui| {
                qt::group(ui, crate::l10n::t("Images of the Bundle"), |ui| {
                    let Some(vi) = f.view.filter(|i| *i < f.views.len()) else {
                        ui.label(crate::l10n::t("Choose or add a View Bundle."));
                        return;
                    };
                    // Every open image, ticked when it belongs to the bundle.
                    let docs: Vec<(u64, String)> = crate::parx::map_collect(&self.session.docs[..], |d| (d.id, d.title.clone()));
                    egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(4).show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("views.docs", id))
                            .max_height((room - 60.0).max(32.0))
                            .auto_shrink([false, false])
                            .aside(ui, |ui| {
                                if docs.is_empty() {
                                    ui.label(crate::l10n::t("No open image."));
                                }
                                for (doc, title) in &docs {
                                    let mut member = f.views[vi].docs.contains(doc);
                                    if qt::check(ui, &mut member, title).changed() {
                                        if member {
                                            f.views[vi].docs.push(*doc);
                                        } else {
                                            f.views[vi].docs.retain(|d| d != doc);
                                        }
                                    }
                                }
                            });
                    });
                    qt::row(ui, |ui| {
                        if ui.button(crate::l10n::t("Add All Open Images")).clicked() {
                            f.views[vi].docs = crate::parx::map_collect(&docs[..], |(d, _)| *d);
                        }
                        if ui.button(crate::l10n::t("Clear")).clicked() {
                            f.views[vi].docs.clear();
                        }
                    });
                });
            });
        });
    }

    fn workflow_tab(&mut self, ui: &mut egui::Ui, f: &mut BundlesForm, room: f32) {
        use crate::qt;
        qt::group(ui, crate::l10n::t("Workflow"), |ui| {
            let names: Vec<(String, String)> = f.bundles.iter().enumerate().map(|(i, b)| (i.to_string(), b.name.clone())).collect();
            qt::row(ui, |ui| {
                qt::label(ui, "Bundle:");
                let mut cur = f.bundle.map(|b| b.to_string()).unwrap_or_default();
                if qt::combo(ui, "bundles.workflow", &mut cur, &names, 240.0) {
                    f.bundle = cur.parse().ok();
                    f.cursor = 0;
                }
            });
            let Some(bi) = f.bundle.filter(|i| *i < f.bundles.len()) else {
                ui.label(crate::l10n::t("Choose a bundle: its steps are the steps of the workflow."));
                return;
            };
            let steps = f.bundles[bi].steps.clone();
            egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(6).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("bundles.workflow.steps")
                    .max_height((room - 90.0).max(32.0))
                    .auto_shrink([false, false])
                    .aside(ui, |ui| {
                        for (i, s) in steps.iter().enumerate() {
                            let mark = if i < f.cursor {
                                "done"
                            } else if i == f.cursor {
                                "next"
                            } else {
                                ""
                            };
                            let color = if i == f.cursor {
                                qt::HIGHLIGHT
                            } else if i < f.cursor {
                                egui::Color32::from_gray(130)
                            } else {
                                egui::Color32::WHITE
                            };
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [40.0, 18.0],
                                    egui::Label::new(egui::RichText::new(crate::l10n::t(mark)).color(color).size(crate::theme::TEXT)),
                                );
                                ui.label(egui::RichText::new(format!("{}. {}", i + 1, s.label())).color(if s.enabled {
                                    color
                                } else {
                                    egui::Color32::from_gray(90)
                                }));
                            });
                            if !s.note.is_empty() {
                                ui.label(
                                    egui::RichText::new(format!("        {}", s.note))
                                        .italics()
                                        .size(crate::theme::TEXT)
                                        .color(egui::Color32::from_gray(180)),
                                );
                            }
                        }
                    });
            });
            qt::row(ui, |ui| {
                let left = f.cursor < steps.len();
                if ui.add_enabled(left, egui::Button::new(crate::l10n::t("Run Next Step"))).clicked()
                    && let Some(step) = steps.get(f.cursor).cloned()
                {
                    self.run_steps(f, std::slice::from_ref(&step));
                    f.cursor += 1;
                }
                if ui.add_enabled(left, egui::Button::new(crate::l10n::t("Skip Step"))).clicked() {
                    f.cursor += 1;
                }
                if ui.add_enabled(left, egui::Button::new(crate::l10n::t("Run to the End"))).clicked() {
                    let rest = steps[f.cursor..].to_vec();
                    self.run_steps(f, &rest);
                    f.cursor = steps.len();
                }
                if ui.button(crate::l10n::t("Restart")).clicked() {
                    f.cursor = 0;
                }
            });
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A history entry becomes the step that applies the same command with the same settings.
    #[test]
    fn a_history_entry_becomes_a_step() {
        let s = step_of_history("asinh {\"beta\":10.0}").unwrap();
        assert_eq!(s.command, "asinh");
        assert_eq!(s.params["beta"], 10.0);
        assert!(s.enabled);
        assert_eq!(step_of_history("invert_mask").unwrap().command, "invert_mask");
        assert!(step_of_history("asinh not-json").is_none());
    }

    /// A bundle typed as command lines runs its enabled steps on the active image.
    #[test]
    fn a_bundle_runs_its_enabled_steps_on_the_active_image() {
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("b.fit", astrot_core::Image::filled(4, 4, 1, 0.5).unwrap(), None);
        let win = app.show_doc(doc);
        app.state.activate(win);
        let on = app.step_of_line("neg").unwrap();
        let mut off = on.clone();
        off.enabled = false;
        let mut f = BundlesForm::default();
        app.run_steps(&mut f, &[on, off]);
        assert!(f.log.iter().any(|l| l.contains("neg done")), "{:?}", f.log);
        assert_eq!(app.session.doc(doc).unwrap().history.len(), 1, "the disabled step does not run");
        assert!(app.step_of_line("no_such_command").is_err());
    }
}
