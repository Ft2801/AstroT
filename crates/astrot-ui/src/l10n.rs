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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use crate::l10n_extra::EXTRA;
use crate::l10n_manual::MANUAL_TABLE;
use crate::l10n_tables::TABLE;
use crate::l10n_ui::UI_TABLE;

/// TStar language selector values; serialized with the exact TStar combo tags
/// (`System` / `en` / `it` / `es` / `fr` / `de`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Lang {
    /// Follow the operating system locale (Qt "System Default").
    #[default]
    System,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "it")]
    It,
    #[serde(rename = "es")]
    Es,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "de")]
    De,
}

impl Lang {
    /// All combo values with the tag stored in settings, like TStar's combo data.
    pub(crate) const ALL: &'static [(&'static str, Lang)] =
        &[("System", Lang::System), ("en", Lang::En), ("it", Lang::It), ("es", Lang::Es), ("fr", Lang::Fr), ("de", Lang::De)];

    /// Selector value saved in settings (TStar `general/language`, "System" by default).
    pub(crate) fn tag(&self) -> &'static str {
        Self::ALL.iter().find(|(_, l)| l == self).map(|(t, _)| *t).unwrap_or("System")
    }

    /// From a settings tag (anything unknown becomes System).
    pub(crate) fn from_tag(tag: &str) -> Self {
        Self::ALL.iter().find(|(t, _)| *t == tag).map(|(_, l)| *l).unwrap_or(Lang::System)
    }

    /// Column number of this language in the translation table (0 = origin through 4 = de).
    fn column(&self) -> usize {
        match self {
            Lang::It => 1,
            Lang::Es => 2,
            Lang::Fr => 3,
            Lang::De => 4,
            Lang::System | Lang::En => 0,
        }
    }
}

/// Resolve `System` against the process locale (`LANG`/`LC_ALL`), exactly like Qt's default
/// translator lookup: an `it_IT.UTF-8` locale selects Italian, and so on; English otherwise.
fn system_lang() -> Lang {
    let loc = std::env::var("LC_ALL").ok().filter(|s| !s.is_empty()).or_else(|| std::env::var("LANG").ok()).unwrap_or_default();
    match &loc.to_ascii_lowercase()[..loc.len().min(2)] {
        "it" => Lang::It,
        "es" => Lang::Es,
        "fr" => Lang::Fr,
        "de" => Lang::De,
        _ => Lang::En,
    }
}

static CURRENT: std::sync::Mutex<Lang> = std::sync::Mutex::new(Lang::System);

/// The language the widgets without a handle on the application translate to; the application
/// sets it at the start of every frame.
pub(crate) fn set_current(lang: Lang) {
    if let Ok(mut c) = CURRENT.lock() {
        *c = lang;
    }
}

/// Translate into the current language. A label that ends with a colon finds its translation
/// under the text without it, so one entry serves both forms.
pub(crate) fn t(origin: &str) -> &str {
    let lang = CURRENT.lock().map_or(Lang::System, |c| *c);
    let found = tr(lang, origin);
    if !std::ptr::eq(found, origin) {
        return found;
    }
    let Some(stem) = origin.strip_suffix(':') else { return origin };
    let translated = tr(lang, stem);
    if std::ptr::eq(translated, stem) {
        return origin;
    }
    static WITH_COLON: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, &'static str>>> = std::sync::OnceLock::new();
    let spaced = matches!(lang, Lang::Fr) || (lang == Lang::System && system_lang() == Lang::Fr);
    let text = format!("{translated}{}", if spaced { " :" } else { ":" });
    let cache = WITH_COLON.get_or_init(Default::default);
    let Ok(mut cache) = cache.lock() else { return origin };
    if let Some(v) = cache.get(&text) {
        return v;
    }
    let leaked: &'static str = Box::leak(text.clone().into_boxed_str());
    cache.insert(text, leaked);
    leaked
}

/// Translate a UI label. `origin` is the English source string used in the source code; the
/// returned string is either a table translation or the origin itself when untranslated.
pub(crate) fn tr(lang: Lang, origin: &str) -> &str {
    let lang = if lang == Lang::System { system_lang() } else { lang };
    let col = lang.column();
    if col == 0 {
        return origin;
    }
    let key = origin.to_ascii_lowercase();
    // The catalogue of the reference comes first: it holds the strings the manual documents.
    if let Ok(i) = TABLE.binary_search_by(|p| p.0.to_ascii_lowercase().cmp(&key)) {
        return match col {
            1 => TABLE[i].1,
            2 => TABLE[i].2,
            3 => TABLE[i].3,
            _ => TABLE[i].4,
        };
    }
    // Then the strings this suite adds (welcome, update, tutorial sections, the model store).
    match EXTRA.binary_search_by(|p| p.0.to_ascii_lowercase().cmp(&key)) {
        Ok(i) => match col {
            1 => EXTRA[i].1,
            2 => EXTRA[i].2,
            3 => EXTRA[i].3,
            _ => EXTRA[i].4,
        },
        // Last, the guide.
        Err(_) => match MANUAL_TABLE.binary_search_by(|p| p.0.to_ascii_lowercase().cmp(&key)) {
            Ok(i) => match col {
                1 => MANUAL_TABLE[i].1,
                2 => MANUAL_TABLE[i].2,
                3 => MANUAL_TABLE[i].3,
                _ => MANUAL_TABLE[i].4,
            },
            Err(_) => match UI_TABLE.binary_search_by(|p| p.0.to_ascii_lowercase().cmp(&key)) {
                Ok(i) => match col {
                    1 => UI_TABLE[i].1,
                    2 => UI_TABLE[i].2,
                    3 => UI_TABLE[i].3,
                    _ => UI_TABLE[i].4,
                },
                Err(_) => origin,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l10n_tables::TABLE_LEN;

    #[test]
    fn every_sentence_of_the_guide_has_its_translations() {
        assert!(MANUAL_TABLE.windows(2).all(|p| p[0].0.to_ascii_lowercase() < p[1].0.to_ascii_lowercase()), "sorted for the search");
        for line in crate::help_manual::MANUAL.lines() {
            let text = line.trim_start_matches('#').trim_start().trim_start_matches("- ");
            // The proper names of the tools stay as they are.
            const NAMES: [&str; 5] =
                ["GHS (Generalized Hyperbolic Stretch)", "Star Stretch", "Cosmic Clarity", "Plate Solving", "Wavescale HDR"];
            if text.is_empty() || NAMES.contains(&text) {
                continue;
            }
            for lang in [Lang::It, Lang::Es, Lang::Fr, Lang::De] {
                assert!(tr(lang, text) != text || text.len() < 12 || !text.contains(' '), "not translated: {text}");
            }
        }
    }

    #[test]
    fn table_is_sorted_for_binary_search() {
        assert_eq!(TABLE.len(), TABLE_LEN);
        for w in TABLE.windows(2) {
            assert!(w[0].0.to_ascii_lowercase() < w[1].0.to_ascii_lowercase(), "{} then {}", w[0].0, w[1].0);
        }
    }

    #[test]
    fn extra_table_is_sorted_and_translated() {
        use crate::l10n_extra::EXTRA_LEN;
        assert_eq!(EXTRA.len(), EXTRA_LEN);
        for w in EXTRA.windows(2) {
            assert!(w[0].0.to_ascii_lowercase() < w[1].0.to_ascii_lowercase(), "{} then {}", w[0].0, w[1].0);
        }
        for row in EXTRA {
            assert!(!row.1.is_empty() && !row.2.is_empty() && !row.3.is_empty() && !row.4.is_empty(), "{}", row.0);
        }
        assert_eq!(tr(Lang::It, "Open the folder"), "Apri la cartella");
        assert_eq!(tr(Lang::De, "AstroT is up to date"), "AstroT ist aktuell");
        assert_eq!(tr(Lang::Fr, "Welcome to AstroT"), "Bienvenue sur AstroT");
        assert_eq!(tr(Lang::Es, "Update Available"), "Actualización disponible");
        // The catalogue of the reference wins over this table, case-insensitively: the row below
        // exists in both, and the wording of the reference is the one the window shows.
        assert_eq!(tr(Lang::De, "check for updates on startup"), "Beim Start nach Updates suchen");
    }

    #[test]
    fn translations_match_tstar_catalogues_and_fall_back_to_english() {
        assert_eq!(tr(Lang::It, "Settings"), "Impostazioni");
        assert_eq!(tr(Lang::Fr, "Linear"), "Linéaire", "french uses the AstroT catalogue string");
        assert_eq!(tr(Lang::Es, "Settings"), "Ajustes");
        assert_eq!(tr(Lang::It, "this string does not exist"), "this string does not exist");
        assert_eq!(tr(Lang::En, "Settings"), "Settings");
    }
}
