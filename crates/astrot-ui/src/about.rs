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

use crate::qt::QuietScroll;
use egui::{Color32, Layout, RichText};

use crate::app::{AstroTApp, Pending};
use crate::menus::UiAction;
use crate::session::LogLevel;
use crate::state::WindowKind;
use crate::theme::PALETTE;

impl AstroTApp {
    /// `AboutDialog` (`DialogBase`, 450 x 250, margins 20 / 15, spacing 10): the title with
    /// the version, the four links, the copyright with the current year, the build time and the
    /// italic description under them. Nothing else is named in the window.
    pub(crate) fn about_ui(&mut self, ui: &mut egui::Ui, _id: u64) {
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(20, 15)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("AstroT v{}", env!("CARGO_PKG_VERSION"))).size(22.0).strong().color(PALETTE.text));
                for (label, text, url) in [
                    ("Link to my ", "GitHub profile", "https://github.com/ft2801"),
                    ("Link to my ", "portfolio", "https://ft2801.github.io/Portfolio"),
                    ("Link to my ", "astronomy website", "https://ft2801.github.io/FT-Astrophotography"),
                    ("Link to the ", "AstroT website", "https://ft2801.github.io/AstroT-website"),
                ] {
                    // the row is as tall as the lines around it, and centred on the width of the
                    // translated words in the font they are drawn with
                    ui.spacing_mut().interact_size.y = 0.0;
                    ui.horizontal(|ui| {
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let w = ui.fonts_mut(|f| {
                            [self.tr(label), self.tr(text)]
                                .iter()
                                .map(|t| f.layout_no_wrap((*t).to_string(), font.clone(), PALETTE.text).size().x)
                                .sum::<f32>()
                        });
                        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(RichText::new(self.tr(label)).color(PALETTE.text));
                        let link = ui.hyperlink_to(RichText::new(self.tr(text)).color(PALETTE.text_blue), url);
                        if link.clicked() {
                            crate::updates_ui::open_in_browser(url);
                        }
                    });
                }
                let year = chrono::Datelike::year(&chrono::Local::now());
                ui.label(RichText::new(format!("\u{a9} {year} Fabio Tempera")).color(PALETTE.text));
                ui.label(RichText::new(format!("{} {}", self.tr("Build:"), env!("ASTROT_BUILD_TIMESTAMP"))).strong().color(PALETTE.text));
                ui.label(
                    RichText::new(self.tr("AstroT is a professional astronomical image processing application."))
                        .italics()
                        .color(Color32::from_rgb(0xaa, 0xaa, 0xaa)),
                );
            });
        });
    }

    /// The panel that lists every command of the registry with a filter over the names and the
    /// summaries: because every command of the registry has a parameter table, a row opens the
    /// same tool window its menu entry would open. It is the entry point of the families that
    /// have no menu of their own.
    pub(crate) fn palette_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let rows: Vec<(String, String)> =
            self.session.engine.commands().iter().map(|c| (c.name.to_string(), crate::l10n::t(c.summary).to_string())).collect();
        let mut filter = match self.state.window(id).map(|w| w.kind.clone()) {
            Some(WindowKind::Palette { filter }) => filter,
            _ => String::new(),
        };
        let mut open: Option<String> = None;
        egui::Frame::NONE.fill(PALETTE.help_bg).inner_margin(10.0).show(ui, |ui| {
            ui.label(RichText::new(crate::l10n::t("All Commands")).size(18.0).strong().color(PALETTE.text_blue));
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Filter"));
                ui.text_edit_singleline(&mut filter);
            });
            let needle = filter.trim().to_ascii_lowercase();
            let shown: Vec<&(String, String)> =
                rows.iter().filter(|(n, s)| needle.is_empty() || n.contains(&needle) || s.to_ascii_lowercase().contains(&needle)).collect();
            ui.label(crate::l10n::t_dyn(&format!("{} of {} commands", shown.len(), rows.len())));
            ui.separator();
            egui::ScrollArea::vertical().id_salt(("palette.list", id)).auto_shrink([false, false]).aside_from(ui, 18.0, |ui| {
                for (name, summary) in shown {
                    if crate::qt::list_row(ui, false, format!("{name}  -  {summary}")).clicked() {
                        open = Some(name.clone());
                    }
                }
            });
        });
        if let Some(w) = self.state.window_mut(id)
            && let WindowKind::Palette { filter: f } = &mut w.kind
        {
            *f = filter;
        }
        if let Some(name) = open
            && let Err(err) = self.open_tool(&name)
        {
            self.session.log(LogLevel::Warning, err);
        }
    }

    /// The Help & Tutorial window (`HelpDialog` of the reference, 800 x 600): one continuous guide,
    /// and then the table of every registered command.
    pub(crate) fn help_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let cmds: Vec<(String, String, String)> =
            self.session.engine.commands().iter().map(|c| (c.name.to_string(), c.usage.to_string(), c.summary.to_string())).collect();
        let lang = self.settings.language;
        let key = egui::Id::unique(("help.search", id));
        let mut query = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
        egui::Frame::NONE.fill(PALETTE.help_bg).inner_margin(10.0).show(ui, |ui| {
            let words = crate::help_manual::words_of(&query);
            let wanted = |texts: &[&str]| crate::help_manual::holds(&words, &texts.join(" "));
            let blocks = crate::help_manual::find(&words, lang);
            let cmds: Vec<_> = cmds.iter().filter(|c| wanted(&[c.0.as_str(), crate::l10n::t(&c.1), self.tr(&c.2)])).collect();
            ui.horizontal(|ui| {
                ui.label(self.tr("Search:"));
                let r = ui
                    .add(egui::TextEdit::singleline(&mut query).desired_width(280.0).hint_text(self.tr("Words of the guide or a command")));
                self.note_rect(&format!("window.{id}.search"), r.rect);
                if !words.is_empty() {
                    if ui.button(self.tr("Clear")).clicked() {
                        query.clear();
                    }
                    let found = blocks.len() + cmds.len();
                    ui.label(if found == 0 {
                        self.tr("Nothing found").to_string()
                    } else {
                        self.tr("Found: %1").replace("%1", &found.to_string())
                    });
                }
            });
            ui.data_mut(|d| d.insert_temp(key, query.clone()));
            ui.add_space(4.0);
            // a new search is read from its first result
            egui::ScrollArea::vertical()
                .id_salt(("help.text", id, words.join(" ")))
                .max_height(ui.available_height() - crate::updates_ui::FOOTER_H - ui.spacing().item_spacing.y)
                .auto_shrink([false, false])
                .aside(ui, |ui| {
                    for block in &blocks {
                        crate::help_manual::render_text(ui, block, lang, &words);
                    }
                    if !cmds.is_empty() {
                        ui.add_space(8.0);
                        ui.label(RichText::new(self.tr("Reference of All the Commands")).size(17.0).color(PALETTE.text_blue));
                    }
                    let mono = egui::FontId::monospace(crate::theme::TEXT);
                    let body = egui::FontId::proportional(13.0);
                    for (name, usage, summary) in cmds {
                        for (text, font, color) in [
                            (name.as_str(), &body, PALETTE.text_blue),
                            (crate::l10n::t(usage), &mono, PALETTE.help_shortcut),
                            (self.tr(summary), &body, PALETTE.help_body),
                        ] {
                            let format = egui::TextFormat { font_id: font.clone(), color, ..Default::default() };
                            let mut job = egui::text::LayoutJob::default();
                            crate::help_manual::append(&mut job, text, &format, &words);
                            ui.label(job);
                        }
                    }
                });
        });
        let footer = egui::vec2(ui.available_width(), crate::updates_ui::FOOTER_H);
        ui.allocate_ui_with_layout(footer, Layout::right_to_left(egui::Align::Center), |ui| {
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
            if ui.button(self.tr("Welcome to AstroT")).clicked() {
                self.pending.push(Pending::Ui(UiAction::WelcomeScreen));
            }
            if ui.button(self.tr("Open Log Folder")).clicked() {
                self.pending.push(Pending::Ui(UiAction::OpenLogFolder));
            }
        });
    }

    /// The bottom-anchored buttons of the reference's left sidebar (32x32, 24 px icons, hover #3d3d3d).
    pub(crate) fn sidebar_bottom_actions(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        let items: [(&str, &str, Option<UiAction>, &str); 4] = [
            ("help", "Help", Some(UiAction::Help), ""),
            // The custom script menu is not placed here: it opens from the sidemenu.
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
            if resp.on_hover_text(crate::l10n::t(tip)).clicked() {
                match action {
                    Some(a) => self.pending.push(Pending::Ui(a)),
                    None => self.session.log(LogLevel::Warning, missing),
                }
            }
        }
    }
}
