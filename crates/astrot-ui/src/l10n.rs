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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use crate::l10n_engine::ENGINE;
use crate::l10n_extra::EXTRA;
use crate::l10n_manual::MANUAL_TABLE;
use crate::l10n_tables::TABLE;
use crate::l10n_ui::UI_TABLE;

/// The reference language selector values; serialized with the exact the reference combo tags
/// (`System` / `en` / `it` / `es` / `fr` / `de`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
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
    /// All combo values with the tag stored in settings, like the reference's combo data.
    pub(crate) const ALL: &'static [(&'static str, Lang)] =
        &[("System", Lang::System), ("en", Lang::En), ("it", Lang::It), ("es", Lang::Es), ("fr", Lang::Fr), ("de", Lang::De)];

    /// Selector value saved in settings (`general/language`, "System" by default).
    #[cfg(test)]
    pub(crate) fn tag(&self) -> &'static str {
        Self::ALL.iter().find(|(_, l)| l == self).map(|(t, _)| *t).unwrap_or("System")
    }

    /// The name of the language in the language itself; the system one is a label to translate.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Lang::System => "System Default",
            Lang::En => "English",
            Lang::It => "Italiano",
            Lang::Es => "Español",
            Lang::Fr => "Français",
            Lang::De => "Deutsch",
        }
    }

    /// From a settings tag (anything unknown becomes System).
    #[cfg(test)]
    pub(crate) fn from_tag(tag: &str) -> Self {
        Self::ALL.iter().find(|(t, _)| *t == tag).map(|(_, l)| *l).unwrap_or(Lang::System)
    }

    /// Column number of this language in the translation table (0 = origin through 4 = de).
    pub(crate) fn column(&self) -> usize {
        match self {
            Lang::It => 1,
            Lang::Es => 2,
            Lang::Fr => 3,
            Lang::De => 4,
            Lang::System | Lang::En => 0,
        }
    }

    const fn to_u8(self) -> u8 {
        match self {
            Lang::System => 0,
            Lang::En => 1,
            Lang::It => 2,
            Lang::Es => 3,
            Lang::Fr => 4,
            Lang::De => 5,
        }
    }

    const fn from_u8(v: u8) -> Self {
        match v {
            1 => Lang::En,
            2 => Lang::It,
            3 => Lang::Es,
            4 => Lang::Fr,
            5 => Lang::De,
            _ => Lang::System,
        }
    }
}

/// Resolve `System` as the reference's `main.cpp` does: the preferred interface languages of the system
/// (`QLocale::system().uiLanguages()`: the display languages of Windows, the language list of
/// macOS, `LANGUAGE` / `LC_ALL` / `LC_MESSAGES` / `LANG` elsewhere), in order, and the first one
/// AstroT speaks wins; English when none is. The reference skips English (it has no catalogue for it), so
/// an English system with a second language showed that one: here English counts as spoken.
/// The answer is read once.
fn system_lang() -> Lang {
    static FOUND: std::sync::OnceLock<Lang> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| lang_of_locales(sys_locale::get_locales()))
}

/// The first of `locales` (BCP 47 tags such as `it-IT`, or POSIX names such as `it_IT.UTF-8`)
/// that AstroT speaks.
fn lang_of_locales(locales: impl IntoIterator<Item = String>) -> Lang {
    for loc in locales {
        let code = loc.to_ascii_lowercase();
        let lang = match code.get(..2).unwrap_or("") {
            "it" => Lang::It,
            "es" => Lang::Es,
            "fr" => Lang::Fr,
            "de" => Lang::De,
            "en" => Lang::En,
            _ => continue,
        };
        return lang;
    }
    Lang::En
}

#[cfg(not(test))]
static CURRENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(Lang::System.to_u8());

// The tests run side by side, each with its own application: each thread keeps its language.
#[cfg(test)]
std::thread_local! {
    static CURRENT_OF_TEST: std::cell::Cell<u8> = const { std::cell::Cell::new(Lang::System.to_u8()) };
}

/// The language the widgets without a handle on the application translate to; the application
/// sets it at the start of every frame.
pub(crate) fn set_current(lang: Lang) {
    #[cfg(not(test))]
    CURRENT.store(lang.to_u8(), std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    CURRENT_OF_TEST.set(lang.to_u8());
}

/// The effective language of the current interface frame, resolving System to the detected locale.
pub(crate) fn current_lang() -> Lang {
    #[cfg(not(test))]
    let code = CURRENT.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    let code = CURRENT_OF_TEST.get();
    match Lang::from_u8(code) {
        Lang::System => system_lang(),
        lang => lang,
    }
}

/// Translate into the current language. A label that ends with a colon finds its translation
/// under the text without it, and a menu label that ends with "..." under the text without the
/// dots, so one entry serves every form.
pub fn t(origin: &str) -> &str {
    if origin.is_empty() {
        return origin;
    }
    let lang = current_lang();
    if lang.column() == 0 {
        return keys(origin);
    }
    let found = tr(lang, origin);
    if !std::ptr::eq(found, origin) {
        return found;
    }
    // A label written with spaces around it (a run of a rich line) keeps them around its
    // translation.
    let trimmed = origin.trim();
    if trimmed.len() != origin.len() && !trimmed.is_empty() {
        let inner = tr(lang, trimmed);
        if std::ptr::eq(inner, trimmed) {
            return origin;
        }
        let lead = &origin[..origin.len() - origin.trim_start().len()];
        let trail = &origin[origin.trim_end().len()..];
        return remember(format!("{lead}{inner}{trail}")).unwrap_or(origin);
    }
    origin
}

/// A text that names a shortcut, with the key of the system: Command on macOS, Ctrl elsewhere.
pub(crate) fn keys(text: &str) -> &str {
    if cfg!(target_os = "macos") { command_key(text) } else { text }
}

fn command_key(text: &str) -> &str {
    if !text.contains("Ctrl") && !text.contains("Strg") {
        return text;
    }
    remember(text.replace("Ctrl", "Cmd").replace("Strg", "Cmd")).unwrap_or(text)
}

/// A translation composed from a row (a colon, dots or spaces added), kept once for the session:
/// the labels of the interface are a fixed set.
fn remember(text: String) -> Option<&'static str> {
    static SUFFIXED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, &'static str>>> = std::sync::OnceLock::new();
    let cache = SUFFIXED.get_or_init(Default::default);
    let mut cache = cache.lock().ok()?;
    if let Some(v) = cache.get(&text) {
        return Some(v);
    }
    let leaked: &'static str = Box::leak(text.clone().into_boxed_str());
    cache.insert(text, leaked);
    Some(leaked)
}

/// One message of the catalogues with `%1`, `%2`... where the values go: the literal pieces
/// between them, and the numbers of the placeholders in order.
struct Template {
    pieces: Vec<&'static str>,
    slots: Vec<usize>,
    row: &'static (&'static str, &'static str, &'static str, &'static str, &'static str),
}

/// The catalogue messages with placeholders, by the first three bytes of their first piece.
fn templates() -> &'static std::collections::HashMap<[u8; 3], Vec<Template>> {
    static T: std::sync::OnceLock<std::collections::HashMap<[u8; 3], Vec<Template>>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut map: std::collections::HashMap<[u8; 3], Vec<Template>> = std::collections::HashMap::new();
        for table in [TABLE, EXTRA, MANUAL_TABLE, UI_TABLE, ENGINE] {
            for row in table {
                let key = row.0;
                let (mut pieces, mut slots, mut rest) = (Vec::new(), Vec::new(), key);
                let mut from = 0;
                while let Some(at) = rest[from..].find('%').map(|i| from + i) {
                    let digit = rest[at + 1..].chars().next().and_then(|c| c.to_digit(10));
                    // A percent sign of the text itself ("%4%").
                    let Some(d) = digit.filter(|d| *d >= 1) else {
                        from = at + 1;
                        continue;
                    };
                    pieces.push(&rest[..at]);
                    slots.push(d as usize);
                    rest = &rest[at + 2..];
                    from = 0;
                }
                pieces.push(rest);
                if slots.is_empty() {
                    continue;
                }
                // A message that opens with a value ("%1 files") goes to the bucket of no prefix,
                // provided its fixed text is long enough to tell it apart.
                let bucket = match pieces[0].as_bytes() {
                    [a, b, c, ..] => [*a, *b, *c],
                    [] if pieces[1].len() >= 3 || pieces.iter().map(|p| p.len()).sum::<usize>() >= 8 => [0, 0, 0],
                    // A row of a list opens with spaces and its number.
                    [b' ', ..] if pieces.iter().map(|p| p.trim().len()).sum::<usize>() >= 8 => [0, 0, 0],
                    _ => continue,
                };
                map.entry(bucket).or_default().push(Template { pieces, slots, row });
            }
        }
        // The row with the most words of its own first: "Stars: %1" is not the log line that
        // goes on after the number.
        for bucket in map.values_mut() {
            bucket.sort_by_key(|t| std::cmp::Reverse(t.pieces.iter().map(|p| p.len()).sum::<usize>()));
        }
        map
    })
}

/// [`t`] for a text built at run time ("Star Analysis: Found 12 stars"): when the text is no row
/// of its own, the catalogue message with placeholders it was made from is found, translated, and
/// given the values back.
pub(crate) fn t_dyn(text: &str) -> std::borrow::Cow<'_, str> {
    let lang = current_lang();
    if lang.column() == 0 {
        return std::borrow::Cow::Borrowed(text);
    }
    let found = t(text);
    if !std::ptr::eq(found, text) || text.len() < 4 {
        return std::borrow::Cow::Borrowed(found);
    }
    // The console paints every line on every frame: the searches are kept, a bounded set.
    type Cache = std::sync::Mutex<std::collections::HashMap<(Lang, String), Option<String>>>;
    static CACHE: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&(lang, text.to_string())).cloned()) {
        return hit.map_or(std::borrow::Cow::Borrowed(text), std::borrow::Cow::Owned);
    }
    let out = t_dyn_in(lang, text);
    if let Ok(mut c) = cache.lock() {
        if c.len() > 8192 {
            c.clear();
        }
        let v = match &out {
            std::borrow::Cow::Owned(s) => Some(s.clone()),
            std::borrow::Cow::Borrowed(_) => None,
        };
        c.insert((lang, text.to_string()), v);
    }
    out
}

/// The template search of [`t_dyn`] into `lang`.
pub(crate) fn t_dyn_in(lang: Lang, text: &str) -> std::borrow::Cow<'_, str> {
    t_dyn_depth(lang, text, 0)
}

/// A piece of a composed message: its own row, else its template (a message built from others,
/// as an error that carries the reason of the command, nests a few levels at most).
fn piece_in(lang: Lang, text: &str, depth: usize) -> String {
    let own = tr(lang, text);
    if !std::ptr::eq(own, text) {
        return own.to_string();
    }
    t_dyn_depth(lang, text, depth + 1).into_owned()
}

/// [`t_dyn_in`] at a nesting `depth` of composed messages.
fn t_dyn_depth(lang: Lang, text: &str, depth: usize) -> std::borrow::Cow<'_, str> {
    if text.len() < 4 || depth > 4 {
        return std::borrow::Cow::Borrowed(text);
    }
    let lang = if lang == Lang::System { system_lang() } else { lang };
    let col = lang.column();
    if col == 0 {
        return std::borrow::Cow::Borrowed(text);
    }
    // A command may say several lines at once: each one is a message of its own.
    if text.contains('\n') {
        let lines: Vec<String> = text.split('\n').map(|l| piece_in(lang, l, depth)).collect();
        if lines.iter().zip(text.split('\n')).all(|(new, old)| old.trim().is_empty() || new != old) {
            return std::borrow::Cow::Owned(lines.join("\n"));
        }
    }
    let b = text.as_bytes();
    let own = templates().get(&[b[0], b[1], b[2]]).into_iter().flatten();
    let leading = templates().get(&[0, 0, 0]).into_iter().flatten();
    'next: for tpl in own.chain(leading) {
        let Some(mut rest) = text.strip_prefix(tpl.pieces[0]) else { continue };
        let mut values: Vec<&str> = Vec::with_capacity(tpl.slots.len());
        for (k, piece) in tpl.pieces[1..].iter().enumerate() {
            let last = k + 2 == tpl.pieces.len();
            let at = if last {
                if piece.is_empty() {
                    rest.len()
                } else if rest.ends_with(piece) {
                    rest.len() - piece.len()
                } else {
                    continue 'next;
                }
            } else if piece.is_empty() {
                // Two values side by side ("gains %1%2"): the second is a remark that opens with
                // a comma, a space or a bracket, and both end where the next words begin.
                let end = match tpl.pieces[k + 2..].iter().find(|p| !p.is_empty()) {
                    Some(p) => match rest.find(p) {
                        Some(at) => at,
                        None => continue 'next,
                    },
                    None => rest.len(),
                };
                rest[..end].find([',', ' ', '(', '[']).unwrap_or(end)
            } else {
                match rest.find(piece) {
                    Some(at) => at,
                    None => continue 'next,
                }
            };
            // Only a remark glued to the words or to the value before it can be missing.
            let before = tpl.pieces[k];
            if at == 0 && (k == 0 || !before.is_empty()) && !before.ends_with(|c: char| c.is_alphanumeric() || c == ')') {
                continue 'next;
            }
            values.push(&rest[..at]);
            rest = &rest[at + piece.len()..];
        }
        // A message that opens with a value takes there a number ("12 files"), a label or message
        // of the tables (a tool name: "Rotate & Crop Tool Applied to x.fit"), or any name when
        // the fixed words of the template are enough to recognise it.
        if tpl.pieces[0].is_empty() {
            let letters: usize = tpl.pieces.iter().map(|p| p.chars().filter(|c| c.is_alphabetic()).count()).sum();
            let known = |v: &str| {
                v.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | ','))
                    // a name that reads the same in this language has a row too
                    || !std::ptr::eq(tr(lang, v), v)
                    || piece_in(lang, v, depth) != v
            };
            // The command that speaks ("planetarystacker: analysis 2.84 s, total 15.91 s").
            let command = |v: &str| {
                letters >= 5
                    && tpl.pieces[1].starts_with(": ")
                    && v.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            };
            // The whole path of a file ("C:\\night\\result.fit has been saved.").
            let path = |v: &str| {
                let b = v.as_bytes();
                letters >= 10
                    && !tpl.pieces[1].starts_with(": ")
                    && (v.starts_with('/') || (b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\')))
                    && !v.contains(": ")
            };
            // The image the line is about ("pa.fit: matched to the reference").
            let image = |v: &str| {
                letters >= 10
                    && tpl.pieces[1].starts_with(": ")
                    && !v.contains(": ")
                    && v.rsplit_once('.').is_some_and(|(name, ext)| {
                        !name.is_empty()
                            && ["fit", "fits", "fts", "xisf", "tif", "tiff", "png", "jpg", "jpeg"]
                                .iter()
                                .any(|e| ext.eq_ignore_ascii_case(e))
                    })
            };
            if !(tpl.slots.len() > 3 && letters > 12) && !values.first().is_some_and(|v| known(v) || command(v) || path(v) || image(v)) {
                continue;
            }
        }
        let target = match col {
            1 => tpl.row.1,
            2 => tpl.row.2,
            3 => tpl.row.3,
            _ => tpl.row.4,
        };
        let mut out = target.to_string();
        for (slot, value) in tpl.slots.iter().zip(&values).rev() {
            let mark = format!("%{slot}");
            // A name in backquotes (a parameter, a command) stays as written; any other value
            // is a label (a tool name) or a message of its own, translated too.
            let value = if out.contains(&format!("`{mark}`")) { (*value).to_string() } else { piece_in(lang, value, depth) };
            out = out.replace(&mark, &value);
        }
        return std::borrow::Cow::Owned(out);
    }
    // A message prefixed with the command or the tool that raised it ("invert_mask: ..."), or
    // with the file it is about (a path of any length, kept as written): the prefix and the
    // message are translated each on their own.
    if let Some((head, tail)) = text.split_once(": ")
        && !head.is_empty()
        && (head.len() <= 48 || head.contains(['/', '\\']))
        && !tail.is_empty()
    {
        let (h, t) = (piece_in(lang, head, depth), piece_in(lang, tail, depth));
        if h != head || t != tail {
            let sep = if lang == Lang::Fr { " : " } else { ": " };
            return std::borrow::Cow::Owned(format!("{h}{sep}{t}"));
        }
    }
    std::borrow::Cow::Borrowed(text)
}

/// Translate a UI label. `origin` is the English source string used in the source code; the
/// returned string is either a table translation or the origin itself when untranslated.
///
/// The tables are searched in their order of precedence (the catalogue of the reference, the
/// strings this suite adds, the guide, the interface strings) through one index built on the first
/// call: the labels of every frame go through here.
pub(crate) fn tr(lang: Lang, origin: &str) -> &str {
    keys(find(lang, origin))
}

fn find(lang: Lang, origin: &str) -> &str {
    type Row = (&'static str, &'static str, &'static str, &'static str, &'static str);
    struct Index {
        exact: std::collections::HashMap<&'static str, &'static Row>,
        lower: std::collections::HashMap<String, &'static Row>,
    }
    static INDEX: std::sync::OnceLock<Index> = std::sync::OnceLock::new();
    let lang = if lang == Lang::System { system_lang() } else { lang };
    let col = lang.column();
    if col == 0 {
        return origin;
    }
    let index = INDEX.get_or_init(|| {
        let mut lower: std::collections::HashMap<String, &'static Row> = std::collections::HashMap::new();
        let mut exact: std::collections::HashMap<&'static str, &'static Row> = std::collections::HashMap::new();
        for table in [TABLE, EXTRA, MANUAL_TABLE, UI_TABLE, ENGINE] {
            for row in table {
                let k = row.0.to_ascii_lowercase();
                let winner = *lower.entry(k).or_insert(row);
                if std::ptr::eq(winner, row) {
                    exact.entry(row.0).or_insert(row);
                }
            }
        }
        Index { exact, lower }
    });
    let lookup = |s: &str| {
        index.exact.get(s).copied().or_else(|| {
            if s.bytes().any(|b| b.is_ascii_uppercase()) {
                index.lower.get(&s.to_ascii_lowercase()).copied()
            } else {
                index.lower.get(s).copied()
            }
        })
    };
    if let Some(row) = lookup(origin) {
        // A row found under another case that keeps its text ("b" for the channel "B") leaves
        // the label as it was written.
        return keep_case(row, col, origin);
    }

    let spaced = matches!(lang, Lang::Fr);
    if let Some(stem) = origin.strip_suffix("...") {
        if let Some(row) = lookup(stem) {
            let translated = keep_case(row, col, stem);
            return remember(format!("{translated}...")).unwrap_or(origin);
        }
    } else if let Some(stem) = origin.strip_suffix(':') {
        if let Some(row) = lookup(stem) {
            let tail = if spaced { " :" } else { ":" };
            let translated = keep_case(row, col, stem);
            return remember(format!("{translated}{tail}")).unwrap_or(origin);
        }
    } else {
        let mut with_colon = origin.to_ascii_lowercase();
        with_colon.push(':');
        if let Some(row) = index.lower.get(&with_colon).copied() {
            let written = format!("{origin}:");
            let translated = keep_case(row, col, &written);
            let bare = translated.trim_end_matches(':').trim_end();
            return remember(bare.to_string()).unwrap_or(origin);
        }
    }

    origin
}

/// The text of `row` in column `col`, or `written` itself when the row only keeps its text and
/// was found under another case (the row "b" must not turn the label "B" into "b").
fn keep_case<'a>(
    row: &'static (&'static str, &'static str, &'static str, &'static str, &'static str),
    col: usize,
    written: &'a str,
) -> &'a str {
    let text = match col {
        1 => row.1,
        2 => row.2,
        3 => row.3,
        _ => row.4,
    };
    if text == row.0 && row.0 != written { written } else { text }
}

/// Every row of every table (english, italian, spanish, french, german).
#[cfg(test)]
pub(crate) fn all_rows() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str, &'static str, &'static str)> {
    TABLE.iter().chain(EXTRA.iter()).chain(MANUAL_TABLE.iter()).chain(UI_TABLE.iter())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l10n_tables::TABLE_LEN;

    /// The program speaks to its user informally in every language.
    #[test]
    fn the_translations_use_the_informal_address() {
        let formal = [
            "Ihr",
            "Ihre",
            "Ihren",
            "Ihrem",
            "Ihrer",
            "Ihres",
            "Ihnen",
            "vous",
            "Vous",
            "votre",
            "Votre",
            "vos",
            "Vos",
            "Veuillez",
            "veuillez",
            "Cliquez",
            "cliquez",
            "Choisissez",
            "Sélectionnez",
            "sélectionnez",
            "Utilisez",
            "utilisez",
            "usted",
            "Usted",
            "Seleccione",
            "seleccione",
            "Introduzca",
            "Elija",
            "elija",
            "Descargue",
            "descargue",
        ];
        for (file, text) in [
            ("l10n_tables", include_str!("l10n_tables.rs")),
            ("l10n_ui", include_str!("l10n_ui.rs")),
            ("l10n_extra", include_str!("l10n_extra.rs")),
            ("l10n_engine", include_str!("l10n_engine.rs")),
            ("l10n_manual", include_str!("l10n_manual.rs")),
            ("control_tips_data", include_str!("control_tips_data.rs")),
            ("tooltip_data", include_str!("tooltip_data.rs")),
            ("tool_guide", include_str!("tool_guide.rs")),
        ] {
            for (k, line) in text.lines().enumerate() {
                let words: Vec<&str> = line.split(|c: char| !c.is_alphanumeric()).collect();
                let found = words.iter().find(|w| formal.contains(w));
                assert_eq!(found, None, "{file}.rs:{}: {line}", k + 1);
                let german = words.windows(2).any(|w| w[1] == "Sie" && w[0].ends_with("en"));
                assert!(!german, "{file}.rs:{}: {line}", k + 1);
            }
        }
    }

    #[test]
    fn a_line_about_an_image_is_translated() {
        let line = "M 31 left.fit: matched to the reference, gain 1.000 1.002 0.998, offset +0.0 -1.2 +3.4";
        let it = super::t_dyn_in(super::Lang::It, line);
        assert_eq!(it, "M 31 left.fit: pareggiato al riferimento, guadagno 1.000 1.002 0.998, scostamento +0.0 -1.2 +3.4");
    }

    #[test]
    fn the_shortcuts_of_macos_name_the_command_key() {
        assert_eq!(command_key("Ctrl+Z / Ctrl+Shift+Z: undo / redo"), "Cmd+Z / Cmd+Shift+Z: undo / redo");
        assert_eq!(command_key("Rückgängig (Strg+Z)"), "Rückgängig (Cmd+Z)");
        assert_eq!(command_key("Control points"), "Control points");
    }

    #[test]
    fn a_row_that_keeps_its_text_keeps_the_case_of_the_label() {
        // the table has the row "b" -> "b": the channel button "B" stays "B"
        for lang in [Lang::It, Lang::Es, Lang::Fr, Lang::De] {
            assert_eq!(tr(lang, "B"), "B");
            assert_eq!(tr(lang, "b"), "b");
        }
        assert_eq!(tr(Lang::It, "Blue:"), "Blu:");
        set_current(Lang::It);
        let shown = t("B");
        set_current(Lang::System);
        assert_eq!(shown, "B");
    }

    #[test]
    fn every_sentence_of_the_guide_has_its_translations() {
        assert!(MANUAL_TABLE.windows(2).all(|p| p[0].0.to_ascii_lowercase() < p[1].0.to_ascii_lowercase()), "sorted for the search");
        for line in crate::help_manual::MANUAL.lines() {
            let text = line.trim_start_matches('#').trim_start().trim_start_matches("- ");
            // The proper names of the tools stay as they are.
            const NAMES: [&str; 5] =
                ["GHS (Generalized Hyperbolic Stretch)", "Star Stretch", "Cosmic Clarity", "Plate Solving", "Wavescale HDR"];
            if text.is_empty() || NAMES.contains(&text) || line.starts_with("@tool ") {
                continue;
            }
            for lang in [Lang::It, Lang::Es, Lang::Fr, Lang::De] {
                assert!(tr(lang, text) != text || text.len() < 12 || !text.contains(' '), "not translated: {text}");
            }
        }
    }

    #[test]
    fn the_system_language_is_the_first_preferred_one_with_a_translation() {
        let list = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(lang_of_locales(list(&["it-IT"])), Lang::It);
        assert_eq!(lang_of_locales(list(&["en-US", "de-DE"])), Lang::En, "English is spoken too");
        assert_eq!(lang_of_locales(list(&["ja-JP", "es-ES"])), Lang::Es);
        assert_eq!(lang_of_locales(list(&["fr_FR.UTF-8"])), Lang::Fr);
        assert_eq!(lang_of_locales(list(&["ja-JP"])), Lang::En);
        assert_eq!(lang_of_locales(Vec::new()), Lang::En);
    }

    #[test]
    fn the_lines_of_one_message_are_translated_each_on_its_own() {
        let text = "field_rotation: altitude 38.95 deg, azimuth 191.70 deg, latitude 45.00 deg: -13.391 arcsec/s (-803.464 arcsec/min of field rotation)\nfield_rotation: no exposure limit at this position";
        for lang in [Lang::It, Lang::Es, Lang::Fr, Lang::De] {
            let out = t_dyn_in(lang, text);
            let (new, old): (Vec<&str>, Vec<&str>) = (out.lines().collect(), text.lines().collect());
            assert_eq!(new.len(), 2, "{out}");
            assert!(new[0] != old[0] && new[1] != old[1] && new[0].contains("38.95"), "{out}");
        }
    }

    #[test]
    fn a_message_built_at_run_time_finds_its_catalogue_template() {
        assert_eq!(t_dyn_in(Lang::It, "12 of 530 commands"), "12 di 530 comandi", "a message that opens with a number");
        assert_eq!(t_dyn_in(Lang::It, "many of 530 commands"), "many of 530 commands", "only a number opens such a message");
        assert_eq!(
            t_dyn_in(Lang::It, "Rotate & Crop Tool Applied to m42.fit"),
            format!("{} applicato a m42.fit", tr(Lang::It, "Rotate & Crop Tool")),
            "a tool name opens the message of an applied tool"
        );
        let out = t_dyn_in(Lang::It, "Star Analysis: Found 12 stars").into_owned();
        assert!(out.contains("12") && out != "Star Analysis: Found 12 stars", "{out}");
        assert_eq!(t_dyn_in(Lang::It, "no such message 3"), "no such message 3");
        assert_eq!(
            t_dyn_in(Lang::It, "planetarystacker: analysis 2.84 s, total 15.91 s"),
            "planetarystacker: analisi 2.84 s, totale 15.91 s",
            "the command that speaks opens the message"
        );
        // The reason after a long file path is translated, the path stays as written.
        let path = r"C:\Users\someone\Pictures\astro\2026\session_with_a_long_name\light_0001.nef";
        let text = format!("malformed RAW data: {path}: the camera of this file is not supported, or the file is damaged");
        assert_eq!(
            t_dyn_in(Lang::It, &text),
            format!("dati RAW non validi: {path}: la fotocamera di questo file non è supportata, oppure il file è danneggiato")
        );
    }

    /// An error of the engine is composed: the command, the parameter, the reason. Every piece
    /// is translated where it has a row, the names in backquotes stay as written.
    #[test]
    fn a_composed_error_is_translated_piece_by_piece() {
        let reason = tr(Lang::It, "there is no mask, create one first");
        assert_ne!(reason, "there is no mask, create one first");
        assert_eq!(
            t_dyn_in(Lang::It, "invert_mask: invalid parameter `mask`: there is no mask, create one first"),
            format!("invert_mask: parametro non valido `mask`: {reason}")
        );
        let de = t_dyn_in(Lang::De, "invalid parameter `mask`: there is no mask, create one first").into_owned();
        assert!(de.starts_with("ungültiger Parameter `mask`: "), "{de}");
        let fr = t_dyn_in(Lang::Fr, "script error at line 3: unknown command `foo`").into_owned();
        assert_eq!(fr, "erreur de script à la ligne 3 : commande inconnue `foo`");
        let path = "invalid parameter `starnet`: The file '/Users/a b/StarNet2.pkg' is the installer of StarNet, not the program. Open it to install it, then press Search Again in the Settings.";
        let it = t_dyn_in(Lang::It, path);
        assert!(it.contains("Il file '/Users/a b/StarNet2.pkg' è l'installatore di StarNet"), "{it}");
        // a message without rows stays as it was
        assert_eq!(t_dyn_in(Lang::It, "abc: xyz qwe"), "abc: xyz qwe");
    }

    /// The messages of the engine (command results and errors) reach the console translated,
    /// directly or through their template, and every row keeps the placeholders of its key.
    #[test]
    fn engine_messages_are_translated() {
        assert_eq!(t_dyn_in(Lang::It, "Stacked image 5"), "Impilata l'immagine 5");
        assert_eq!(t_dyn_in(Lang::De, "Total: 0 failed, 2 registered."), "Gesamt: 0 fehlgeschlagen, 2 registriert.");
        // The lines of the log of a stacking, values and nested texts included.
        for (line, it) in [
            ("Execution time: 50.58 ms", "Tempo di esecuzione: 50.58 ms"),
            ("Setting CWD (Current working directory) to 'C:\\lights'", "Cartella di lavoro corrente impostata a 'C:\\lights'"),
            ("Input normalization ....... additive + scaling", "Normalizzazione iniziale .. additivo + scalatura"),
            ("Pixel rejection ........... none", "Reiezione dei pixel ....... nessuna"),
            (
                "ABE: degree 2, 120 samples, down 4, patch 15, RBF smooth 0.10",
                "ABE: grado 2, 120 campioni, riduzione 4, riquadro 15, levigatura RBF 0.10",
            ),
            ("long.fit: 459 pixels (1.304%) saturated or non-linear", "long.fit: 459 pixel (1.304%) saturi o non lineari"),
            (
                "Warning: image 5 is left out, its file l_00005.fit is incomplete",
                "Attenzione: l'immagine 5 è lasciata fuori, il suo file l_00005.fit è incompleto",
            ),
            (
                "malformed FITS data: the file l_00005.fit is incomplete, copy it again or leave it out",
                "dati FITS non validi: il file l_00005.fit è incompleto, copialo di nuovo o lascialo fuori",
            ),
            ("M42: 20% - 50 frames stacked (640x480, 3 s)", "M42: 20% - 50 frame sommati (640x480, 3 s)"),
            (
                "Stars: 90, Truncated mean[FWHM]: 3.10, Sensor tilt[FWHM]: 0.20 (6%), Off-axis aberration[FWHM]: 0.10",
                "Stelle: 90, media troncata[FWHM]: 3.10, inclinazione del sensore[FWHM]: 0.20 (6%), aberrazione fuori asse[FWHM]: 0.10",
            ),
        ] {
            assert_eq!(piece_in(Lang::It, line, 0).to_lowercase(), it.to_lowercase());
        }
        assert_eq!(
            piece_in(Lang::It, r"C:\my nights\light_curve.csv has been saved.", 0),
            r"C:\my nights\light_curve.csv è stato salvato."
        );
        assert_eq!(
            piece_in(Lang::It, "  2  unknown  G 16.79  80.7\"/h towards 120\u{b0}  10 images", 0),
            "  2  sconosciuto  G 16.79  80.7\"/h verso 120\u{b0}  10 immagini"
        );
        assert_eq!(
            piece_in(Lang::It, "  1  (28316) 1999 CK101  G 16.11  17.4\"/h towards 266\u{b0}  12 images  O-C -0.07\" +0.00\"", 0),
            "  1  (28316) 1999 CK101  G 16.11  17.4\"/h verso 266\u{b0}  12 immagini  O-C -0.07\" +0.00\""
        );
        assert_eq!(piece_in(Lang::De, "/home/a/result.fit has been saved.", 0), "/home/a/result.fit wurde gespeichert.");
        assert_eq!(tr(Lang::Fr, "Waiting for second image"), "En attente de la deuxième image");
        for row in ENGINE {
            fn slots(s: &str) -> Vec<&str> {
                let mut v: Vec<&str> =
                    s.match_indices('%').filter_map(|(i, _)| s.get(i..i + 2)).filter(|p| p.as_bytes()[1].is_ascii_digit()).collect();
                v.sort_unstable();
                v
            }
            let key = slots(row.0);
            for t in [row.1, row.2, row.3, row.4] {
                assert!(!t.is_empty() && slots(t) == key, "{} -> {t}", row.0);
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
    fn a_message_translates_with_and_without_its_remarks() {
        let it = |s| t_dyn_in(Lang::It, s).into_owned();
        assert_eq!(it("Curves Transformation: 4 control points"), "Trasformazione a curve: 4 punti di controllo");
        assert_eq!(
            it("whitebalance: star based, sigma 3, 154 stars, gains 1.0000 1.0922 1.0318, color matrix at strength 0.50"),
            it("whitebalance: star based, sigma 3, 154 stars, gains 1.0000 1.0922 1.0318") + ", matrice colore a intensità 0.50"
        );
        assert_eq!(it("SCNR Applied to x.fit"), it("ArcSinh Stretch Applied to x.fit").replace(tr(Lang::It, "ArcSinh Stretch"), "SCNR"));
    }

    #[test]
    fn menu_entries_with_dots_translate() {
        assert_eq!(tr(Lang::It, "Isophote Viewer"), "Visualizzatore isofote");
        assert_eq!(tr(Lang::It, "Crop to Equatorial Rectangle..."), "Ritaglia a un rettangolo equatoriale...");
        assert_eq!(tr(Lang::It, "Check for Updates..."), "Verifica aggiornamenti...");
        assert_eq!(tr(Lang::It, "Resize Canvas..."), "Ridimensiona tela...");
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
        assert_eq!(tr(Lang::Fr, "Linear"), "Linéaire", "french uses the AstroT catalog string");
        assert_eq!(tr(Lang::Es, "Settings"), "Ajustes");
        assert_eq!(tr(Lang::It, "this string does not exist"), "this string does not exist");
        assert_eq!(tr(Lang::En, "Settings"), "Settings");
    }

    #[test]
    fn the_pattern_line_of_the_calibration_is_translated_whole() {
        for (tail, want) in [
            ("settings ", "Schema del filtro: RGGB dall’header, orientamento: top-down dalle impostazioni "),
            ("header", "Schema del filtro: RGGB dall’header, orientamento: top-down dall’header"),
        ] {
            assert_eq!(t_dyn_in(Lang::It, &format!("Filter Pattern: RGGB from header, Orientation: top-down from {tail}")), want);
        }
    }
}
