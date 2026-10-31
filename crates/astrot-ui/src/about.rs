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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use egui::{Color32, Layout, RichText};

use crate::app::{AstroTApp, Pending};
use crate::menus::UiAction;
use crate::session::LogLevel;
use crate::state::WindowKind;
use crate::theme::PALETTE;

impl AstroTApp {
    pub(crate) fn about_ui(&mut self, ui: &mut egui::Ui, _id: u64) {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(format!("AstroT {}", env!("CARGO_PKG_VERSION"))).size(22.0).strong().color(PALETTE.text));
            ui.add_space(4.0);
            ui.label(RichText::new(self.tr("Professional Astrophotography Processing Suite")).color(PALETTE.text));
            ui.label(RichText::new(self.tr("Written by Fabio Tempera (Ft2801)")).color(PALETTE.text));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.hyperlink_to(RichText::new("GitHub").color(PALETTE.about_link), "https://github.com/Ft2801");
                ui.hyperlink_to(RichText::new("AstroT").color(PALETTE.about_link), astrot_net::update::REPOSITORY);
                ui.hyperlink_to(RichText::new("Portfolio").color(PALETTE.about_link), "https://ft2801.github.io/Portfolio");
                ui.hyperlink_to(
                    RichText::new("FT-Astrophotography").color(PALETTE.about_link),
                    "https://ft2801.github.io/FT-Astrophotography",
                );
            });
            ui.add_space(4.0);
            // The legal notice is not translated: it names the holder and the licence verbatim, as the
            // licence itself requires.
            ui.label(RichText::new("Copyright (C) 2026 Fabio Tempera (Ft2801), GPL-3.0-or-later").small().color(PALETTE.text));
            ui.label(RichText::new(format!("{}: {}", self.tr("Build"), env!("ASTROT_BUILD_TIMESTAMP"))).small().color(PALETTE.text));
            ui.add_space(8.0);
            ui.label(RichText::new(self.tr("Credits")).strong().color(PALETTE.text));
        });
        egui::ScrollArea::vertical().id_salt("about.credits").max_height(96.0).show(ui, |ui| {
            for (project, author, url) in [
                ("AstroT", "Fabio Tempera (Ft2801)", "https://github.com/Ft2801/AstroT"),
                ("Siril", "Cyril Richard, Vincent Hourdin, team free-astro", "https://gitlab.com/free-astro/siril"),
                ("Seti Astro Suite Pro", "Franklin Marek (Seti Astro)", "https://github.com/setiastro/setiastrosuitepro"),
                ("RapidRAW", "Timon Kach", "https://github.com/CyberTimon/RapidRAW"),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(project).strong().color(PALETTE.text));
                    ui.label(RichText::new(author).color(PALETTE.text));
                    ui.hyperlink_to(RichText::new(url).small().color(PALETTE.about_link), url);
                });
            }
            for (project, author, url) in [
                ("GraXpert", "Frank Sackenheim, Steffen Hirtle and contributors", "https://github.com/Steffenhir/GraXpert"),
                ("Aberration remover model", "Riccardo Alberghi", "https://github.com/riccardoalberghi/aberration_models"),
                (
                    "Space Grotesk font",
                    "Florian Karsten, The Space Grotesk Project Authors",
                    "https://github.com/floriankarsten/space-grotesk",
                ),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(project).strong().color(PALETTE.text));
                    ui.label(RichText::new(author).color(PALETTE.text));
                    ui.hyperlink_to(RichText::new(url).small().color(PALETTE.about_link), url);
                });
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(self.tr("Check for updates now")).clicked() {
                self.pending.push(Pending::Ui(UiAction::CheckForUpdates));
            }
            ui.label(
                RichText::new(self.tr("AstroT is a professional astrophotography image processing application."))
                    .italics()
                    .small()
                    .color(PALETTE.text),
            );
        });
    }

    /// The panel that lists every command of the registry with a filter over the names and the
    /// summaries: because every command of the registry has a parameter table, a row opens the
    /// same tool window its menu entry would open. It is the entry point of the families that
    /// have no menu of their own.
    pub(crate) fn palette_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let rows: Vec<(String, String)> =
            self.session.engine.commands().iter().map(|c| (c.name.to_string(), c.summary.to_string())).collect();
        let mut filter = match self.state.window(id).map(|w| w.kind.clone()) {
            Some(WindowKind::Palette { filter }) => filter,
            _ => String::new(),
        };
        let mut open: Option<String> = None;
        egui::Frame::NONE.fill(PALETTE.help_bg).inner_margin(10.0).show(ui, |ui| {
            ui.label(RichText::new("All Commands").size(18.0).strong().color(PALETTE.help_h1));
            ui.horizontal(|ui| {
                ui.label("Filter");
                ui.text_edit_singleline(&mut filter);
            });
            let needle = filter.trim().to_ascii_lowercase();
            let shown: Vec<&(String, String)> =
                rows.iter().filter(|(n, s)| needle.is_empty() || n.contains(&needle) || s.to_ascii_lowercase().contains(&needle)).collect();
            ui.label(format!("{} of {} commands", shown.len(), rows.len()));
            ui.separator();
            egui::ScrollArea::vertical().id_salt(("palette.list", id)).auto_shrink([false, false]).show(ui, |ui| {
                for (name, summary) in shown {
                    if ui.selectable_label(false, format!("{name}  -  {summary}")).clicked() {
                        open = Some(name.clone());
                    }
                }
            });
        });
        if let Some(w) = self.state.window_mut(id) {
            if let WindowKind::Palette { filter: f } = &mut w.kind {
                *f = filter;
            }
        }
        if let Some(name) = open {
            if let Err(err) = self.open_tool(&name) {
                self.session.log(LogLevel::Warning, err);
            }
        }
    }

    /// The Help & Tutorial window (`HelpDialog` of the reference, 800 x 600): the manual of the
    /// program, section by section, and then the table of every registered command.
    ///
    /// Every heading and every sentence goes through `tr`, so the manual exists in the five
    /// languages of the suite and a missing translation is a missing table row, not an English
    /// sentence in the middle of an Italian window.
    pub(crate) fn help_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let cmds: Vec<(String, String, String)> =
            self.session.engine.commands().iter().map(|c| (c.name.to_string(), c.usage.to_string(), c.summary.to_string())).collect();
        let section: String = self.help_sections.get(&id).cloned().unwrap_or_default();
        let mut chosen: Option<String> = None;
        let sections: Vec<String> = [
            "Getting Started",
            "Image Pipeline",
            "Stacking",
            "Colour and Stretch",
            "AI Tools and Models",
            "Projects and History",
            "Updates",
            "Keyboard Shortcuts",
            "Commands",
        ]
        .iter()
        .map(|s| self.tr(s).to_string())
        .collect();
        egui::Frame::NONE.fill(PALETTE.help_bg).inner_margin(10.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(section.is_empty(), self.tr("Overview")).clicked() {
                    chosen = Some(String::new());
                }
                for name in &sections {
                    if ui.selectable_label(section == *name, name).clicked() {
                        chosen = Some(name.clone());
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt(("help.text", id)).max_height(ui.available_height() - 40.0).auto_shrink([false, false]).show(
                ui,
                |ui| {
                    ui.label(RichText::new(self.tr("AstroT - Astrophotography Processing")).size(22.0).strong().color(PALETTE.help_h1));
                    ui.label(
                        RichText::new(self.tr(
                            "Welcome to AstroT! This guide covers all features and tools available in the application.",
                        ))
                        .color(PALETTE.help_body),
                    );
                    ui.label(
                        RichText::new(self.tr(
                            "AstroT is a complete astrophotography suite: the interface, the engine and every tool live in one application.",
                        ))
                        .italics()
                        .color(PALETTE.help_body),
                    );
                    let all = section.is_empty();
                    let show = |label: &str| all || section == self.tr(label);
                    if show("Getting Started") {
                        ui.label(RichText::new(self.tr("Getting Started")).size(17.0).color(PALETTE.help_h2));
                        ui.label(
                            RichText::new(self.tr(
                                "AstroT reads FITS, XISF, TIFF, PNG, JPEG, SER, the major camera RAW formats and its own project files.",
                            ))
                            .color(PALETTE.help_body),
                        );
                        for (k, v) in [
                            ("Open Image:", "click Open or press Ctrl+O"),
                            ("Save Image:", "click Save or press Ctrl+S"),
                            ("Drag and Drop:", "drop a file on the workspace to open it"),
                            ("Run a Script:", "Stacking, Run Script... (the .ssf and .tss dialects)"),
                        ] {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(self.tr(k)).strong().color(PALETTE.help_body));
                                ui.label(RichText::new(self.tr(v)).color(PALETTE.help_body));
                            });
                        }
                    }
                    if show("Image Pipeline") {
                        ui.label(RichText::new(self.tr("Image Pipeline")).size(17.0).color(PALETTE.help_h2));
                        for (title, text) in [
                            (
                                "Image Calibration",
                                "Stacking, Preprocessing: master bias or a synthetic offset, master dark with optional optimisation, master flat and the cosmetic correction of the reference engine.",
                            ),
                            (
                                "Registration",
                                "Stacking, Registration: the star detector, the transform of the reference and the quality estimate of every frame.",
                            ),
                            (
                                "Plate Solving",
                                "Process, Utilities, Plate Solving: the native solver or ASTAP, and the WCS written into the header of the frame.",
                            ),
                        ] {
                            ui.label(RichText::new(self.tr(title)).color(PALETTE.help_h3));
                            ui.label(RichText::new(self.tr(text)).color(PALETTE.help_body));
                        }
                    }
                    if show("Stacking") {
                        ui.label(RichText::new(self.tr("Stacking")).size(17.0).color(PALETTE.help_h2));
                        for (title, text) in [
                            (
                                "Deep-sky stacking",
                                "Stacking, Stacking: sum, mean with the rejection algorithms, median, extremes, normalized and weighted combination, drizzle, and the quality weighting of the reference engine.",
                            ),
                            (
                                "Planetary stacking",
                                "Stacking, Planet Stacking: the frame selection, the multipoint alignment, the surface and limb registration and the de-rotation of a video or a SER sequence.",
                            ),
                        ] {
                            ui.label(RichText::new(self.tr(title)).color(PALETTE.help_h3));
                            ui.label(RichText::new(self.tr(text)).color(PALETTE.help_body));
                        }
                    }
                    if show("Colour and Stretch") {
                        ui.label(RichText::new(self.tr("Colour and Stretch")).size(17.0).color(PALETTE.help_h2));
                        for (title, text) in [
                            (
                                "Colour calibration",
                                "Process, Colour Calibration: SPCC with the bundled spectral database, PCC against a catalogue, and the manual background neutralisation.",
                            ),
                            (
                                "Stretch",
                                "Process, Stretch Tools: auto stretch, histogram transformation, GHS, arc-sinh, curves, and the display stretch that never touches the pixels.",
                            ),
                        ] {
                            ui.label(RichText::new(self.tr(title)).color(PALETTE.help_h3));
                            ui.label(RichText::new(self.tr(text)).color(PALETTE.help_body));
                        }
                    }
                    if show("AI Tools and Models") {
                        ui.label(RichText::new(self.tr("AI Tools and Models")).size(17.0).color(PALETTE.help_h2));
                        ui.label(
                            RichText::new(self.tr(
                                "The AI networks are not distributed with AstroT: the models command downloads the bundle you ask for, verifies its size and SHA-256 and installs it in the model store. Settings, Updates and Models shows the state of every bundle.",
                            ))
                            .color(PALETTE.help_body),
                        );
                    }
                    if show("Projects and History") {
                        ui.label(RichText::new(self.tr("Projects and History")).size(17.0).color(PALETTE.help_h2));
                        ui.label(
                            RichText::new(self.tr(
                                "A workspace project keeps the directory, the documents and the state of the session; every image has its own history, and any step can be selected again from the history panel.",
                            ))
                            .color(PALETTE.help_body),
                        );
                    }
                    if show("Updates") {
                        ui.label(RichText::new(self.tr("Updates")).size(17.0).color(PALETTE.help_h2));
                        ui.label(
                            RichText::new(self.tr(
                                "AstroT checks the release feed two seconds after start-up when Settings, Check for updates on startup is on, and on demand from Help, Check for Updates. The update window shows the notes and downloads the package of this platform, verified against the published checksum.",
                            ))
                            .color(PALETTE.help_body),
                        );
                    }
                    if show("Keyboard Shortcuts") {
                        ui.label(RichText::new(self.tr("Keyboard Shortcuts")).size(17.0).color(PALETTE.help_h2));
                        for (k, v) in [
                            ("Ctrl+O", "Open an image"),
                            ("Ctrl+S", "Save the active image"),
                            ("Ctrl+Z", "Undo the last step of the history"),
                            ("Ctrl+Y", "Redo"),
                            ("F1", "Help & Tutorial"),
                            ("Ctrl+M", "Open the minigame"),
                            ("Ctrl+Enter", "Run the script in the editor"),
                        ] {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(k).monospace().color(PALETTE.help_shortcut));
                                ui.label(RichText::new(self.tr(v)).color(PALETTE.help_body));
                            });
                        }
                    }
                    if show("Commands") {
                        ui.label(RichText::new(self.tr("Commands")).size(17.0).color(PALETTE.help_h2));
                        ui.label(
                            RichText::new(self.tr("Every tool is also a console and script command (the command syntax of the reference engine)."))
                                .color(PALETTE.help_body),
                        );
                        for (name, usage, summary) in &cmds {
                            ui.label(RichText::new(name).color(PALETTE.help_h3));
                            ui.label(RichText::new(usage).monospace().color(PALETTE.help_shortcut));
                            ui.label(RichText::new(summary).color(PALETTE.help_body));
                        }
                    }
                },
            );
        });
        if let Some(name) = chosen {
            self.help_sections.insert(id, name);
        }
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new(self.tr("Close")).color(Color32::WHITE))
                        .fill(PALETTE.help_close)
                        .min_size(egui::vec2(100.0, 0.0)),
                )
                .clicked()
            {
                self.pending.push(Pending::CloseWindow(id));
            }
            if ui.button(self.tr("Check for updates now")).clicked() {
                self.pending.push(Pending::Ui(UiAction::CheckForUpdates));
            }
        });
    }

    /// The bottom-anchored buttons of TStar's left sidebar (32x32, 24 px icons, hover #3d3d3d).
    pub(crate) fn sidebar_bottom_actions(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        let items: [(&str, &str, Option<UiAction>, &str); 4] = [
            ("help", "Help", Some(UiAction::Help), ""),
            // The custom script menu announced in the final notes is deliberately not
            // placed here: it opens from the sidemenu once its pages are wired.
            ("info", "About AstroT", Some(UiAction::About), ""),
            ("astrometry", "Image Annotation", Some(UiAction::Annotation), ""),
            ("color_management", "Color Profile Management", Some(UiAction::ColorProfile), ""),
        ];
        for (icon, tip, action, missing) in items {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
            self.note_rect(&format!("sidebar.{icon}"), rect);
            if resp.hovered() {
                ui.painter().rect_filled(rect, egui::CornerRadius::same(4), t.sidebar_action_hover);
            }
            if let Some(tex) = self.icons.as_ref().and_then(|i| i.get(icon)) {
                let r = egui::Rect::from_center_size(rect.center(), egui::vec2(24.0, 24.0));
                ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            }
            if resp.on_hover_text(tip).clicked() {
                match action {
                    Some(a) => self.pending.push(Pending::Ui(a)),
                    None => self.session.log(LogLevel::Warning, missing),
                }
            }
        }
    }
}
