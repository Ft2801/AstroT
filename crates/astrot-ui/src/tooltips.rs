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

//! Contextual parameter help. The selected editorial copy is keyed by the canonical command
//! and parameter key, never by the generic tooltip text shared across different fields.

use astrot_engine::Param;
use egui::{Color32, RichText, Ui};

use crate::l10n::Lang;
#[cfg(test)]
use crate::tooltip_data::TOOLTIP_COUNT;
use crate::tooltip_data::TOOLTIP_ROWS;

/// The translated editorial tooltip for one parameter, if this is one of the selected fields.
pub(crate) fn lookup(command: &str, key: &str) -> Option<&'static str> {
    lookup_in(command, key, crate::l10n::current_lang())
}

fn lookup_in(command: &str, key: &str, lang: Lang) -> Option<&'static str> {
    let column = match lang {
        Lang::System | Lang::En => 0,
        Lang::It => 1,
        Lang::Es => 2,
        Lang::Fr => 3,
        Lang::De => 4,
    };
    let row = TOOLTIP_ROWS.iter().find(|row| row.0 == command && row.1 == key)?;
    Some(crate::l10n::keys(row.2[column]))
}

/// The editorial text for a selected field, or the existing localized tooltip for any other
/// parameter. An empty result means that neither source has copy for this field.
pub(crate) fn for_param(command: &str, param: &Param) -> Option<String> {
    if let Some(text) = lookup(command, param.key) {
        return Some(text.to_owned());
    }
    (!param.tooltip.is_empty()).then(|| crate::l10n::t(param.tooltip).to_owned())
}

/// Add an egui-native, rich-text tooltip to a widget response; a disabled widget has it too.
pub(crate) fn attach(response: egui::Response, text: &str) -> egui::Response {
    if text.is_empty() {
        return response;
    }
    let show = |ui: &mut Ui| {
        ui.set_max_width(420.0);
        render_markdown(ui, text);
    };
    response.on_hover_ui(show).on_disabled_hover_ui(show)
}

/// Split on explicit Markdown line breaks, normalize CRLF, and retain blank lines as paragraph gaps.
fn markdown_lines(source: &str) -> impl Iterator<Item = &str> + '_ {
    source.split('\n').map(|line| line.trim_end_matches('\r'))
}

/// Render the small Markdown subset used by contextual help, without a WebView or HTML window.
/// Newlines and blank lines are retained; headings, ordered/unordered lists, block quotes,
/// **bold**, *italic*, and `code` spans are laid out as native egui widgets.
pub(crate) fn render_markdown(ui: &mut Ui, source: &str) {
    for line in markdown_lines(source) {
        if line.trim().is_empty() {
            ui.add_space(4.0);
            continue;
        }

        let (body, size, color, strong, marker) = if let Some(text) = line.strip_prefix("### ") {
            (text, 14.0, Color32::from_rgb(0xF2, 0xB3, 0x62), true, None)
        } else if let Some(text) = line.strip_prefix("## ") {
            (text, 16.0, Color32::from_rgb(0xF2, 0xB3, 0x62), true, None)
        } else if let Some(text) = line.strip_prefix("# ") {
            (text, 19.0, Color32::from_rgb(0xF2, 0xB3, 0x62), true, None)
        } else if let Some(text) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            (text, 13.0, Color32::WHITE, false, Some("•"))
        } else if let Some(text) = line.strip_prefix("> ") {
            (text, 13.0, Color32::from_gray(190), false, Some("│"))
        } else if let Some((digits, text)) = line.split_once(". ")
            && !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
        {
            (text, 13.0, Color32::WHITE, false, Some(digits))
        } else {
            (line, 13.0, Color32::WHITE, false, None)
        };

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if let Some(marker) = marker {
                ui.label(RichText::new(format!("{marker} ")).size(size).color(color));
            }
            for (text, style) in inline_spans(body) {
                let mut rich =
                    RichText::new(text).size(size).color(if style.bold || strong { Color32::from_rgb(0xF2, 0xB3, 0x62) } else { color });
                if style.bold || strong {
                    rich = rich.strong();
                }
                if style.italic {
                    rich = rich.italics();
                }
                if style.code {
                    rich = rich.monospace().background_color(Color32::from_gray(48));
                }
                ui.add(egui::Label::new(rich).wrap());
            }
        });
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    code: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    Bold,
    Italic,
    Code,
}

fn inline_spans(source: &str) -> Vec<(String, InlineStyle)> {
    let mut spans = Vec::new();
    let mut style = InlineStyle::default();
    let mut rest = source;
    while !rest.is_empty() {
        let mut next: Option<(usize, &'static str, Marker)> = None;
        for (token, marker) in [("**", Marker::Bold), ("*", Marker::Italic), ("`", Marker::Code)] {
            if let Some(at) = rest.find(token) {
                let active = match marker {
                    Marker::Bold => style.bold,
                    Marker::Italic => style.italic,
                    Marker::Code => style.code,
                };
                let has_close = active || rest[at + token.len()..].contains(token);
                if has_close && next.is_none_or(|(old, _, _)| at < old) {
                    next = Some((at, token, marker));
                }
            }
        }
        let Some((at, token, marker)) = next else {
            spans.push((rest.to_owned(), style));
            break;
        };
        if at > 0 {
            spans.push((rest[..at].to_owned(), style));
        }
        match marker {
            Marker::Bold => style.bold = !style.bold,
            Marker::Italic => style.italic = !style.italic,
            Marker::Code => style.code = !style.code,
        }
        rest = &rest[at + token.len()..];
    }
    if source.is_empty() {
        spans.push((String::new(), InlineStyle::default()));
    }
    spans
}

/// Number of rows in the generated field-specific catalogue; shared with tests and validation.
#[cfg(test)]
fn catalog_len() -> usize {
    TOOLTIP_ROWS.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalogue_has_unique_command_parameter_pairs_and_five_languages() {
        let pairs: HashSet<(&str, &str)> = TOOLTIP_ROWS.iter().map(|(command, key, _)| (*command, *key)).collect();
        assert_eq!(catalog_len(), TOOLTIP_COUNT);
        assert_eq!(pairs.len(), TOOLTIP_COUNT);
        assert!(TOOLTIP_ROWS.iter().all(|(_, _, text)| text.iter().all(|s| !s.is_empty())));
    }

    /// Every row of the catalogue names a parameter a window really shows (a renamed key would
    /// leave its tooltip unused).
    #[test]
    fn every_catalogue_row_belongs_to_a_parameter_of_a_window() {
        let engine = astrot_engine::Engine::new();
        for (command, key, _) in TOOLTIP_ROWS {
            let spec = engine.find(command).unwrap_or_else(|| panic!("no command {command}"));
            assert!(spec.params.iter().any(|p| p.key == *key), "{command} has no parameter {key}");
        }
    }

    /// The tooltip every parameter shows, in every language: its catalogue row, else the text of
    /// the engine through the translation tables.
    /// Every parameter of a tool of the menus has its text, under the pointer and in the help.
    #[test]
    fn every_parameter_of_the_menus_has_a_tooltip() {
        let engine = astrot_engine::Engine::new();
        let mut missing = Vec::new();
        for item in crate::menus::MENU {
            if let crate::menus::Action::Tool(command) = item.action
                && let Some(spec) = engine.find(command)
            {
                for p in spec.params.iter().filter(|p| super::for_param(command, p).is_none()) {
                    missing.push(format!("{command}.{} ({})", p.key, p.label));
                }
            }
        }
        assert!(missing.is_empty(), "{} without a text: {}", missing.len(), missing.join(", "));
    }

    #[test]
    fn every_parameter_tooltip_is_translated() {
        let engine = astrot_engine::Engine::new();
        let mut missing = std::collections::BTreeSet::new();
        let mut total = 0;
        for spec in engine.commands() {
            for p in spec.params {
                total += 1;
                if p.tooltip.is_empty() || lookup_in(spec.name, p.key, Lang::It).is_some() {
                    continue;
                }
                for lang in [Lang::It, Lang::Es, Lang::Fr, Lang::De] {
                    if std::ptr::eq(crate::l10n::tr(lang, p.tooltip), p.tooltip) {
                        missing.insert(p.tooltip);
                    }
                }
            }
        }
        assert!(total > 1000, "{total}");
        // a palette or channel name ("HOO") reads the same in every language
        let words: Vec<&&str> = missing.iter().filter(|m| !(m.len() <= 4 && m.chars().all(|c| c.is_ascii_uppercase()))).collect();
        assert!(words.is_empty(), "tooltips without translation: {words:?}");
    }

    #[test]
    fn lookup_is_specific_to_the_command_and_parameter_pair() {
        let clip = lookup_in("seqght", "inner.clip", Lang::En);
        let colour = lookup_in("seqght", "inner.colour", Lang::En);
        assert!(clip.is_some());
        assert_ne!(clip, colour);
        assert_ne!(lookup_in("binxy", "factor", Lang::En), lookup_in("nb_rgb_stars", "factor", Lang::En));
        assert_eq!(lookup_in("not_a_tool", "inner.clip", Lang::En), None);
    }

    #[test]
    fn markdown_lines_keep_newlines_blank_paragraphs_and_normalize_crlf() {
        assert_eq!(markdown_lines("first\n\nsecond\r\nthird").collect::<Vec<_>>(), vec!["first", "", "second", "third"]);
    }

    #[test]
    fn rich_text_parser_keeps_bold_italic_and_code_spans() {
        let spans = inline_spans("plain **bold** *italic* `code`");
        assert!(spans.iter().any(|(text, style)| text == "bold" && style.bold));
        assert!(spans.iter().any(|(text, style)| text == "italic" && style.italic));
        assert!(spans.iter().any(|(text, style)| text == "code" && style.code));
    }
}
