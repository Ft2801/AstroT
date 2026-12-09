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
// -----------------------------------------------------------------------------

use astrot_core::Result;
use serde::Serialize;
use serde_json::Value;

use crate::{Engine, Outcome};

/// The area a command belongs to, used by the coverage report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    /// The command engine of the suite.
    Engine,
    /// A tool of the reference application.
    Application,
    /// A tool of the specialised toolkit.
    Toolkit,
    /// A convenience of the command line.
    Native,
}

/// Word parser: script arguments -> canonical JSON parameters.
pub type ParseFn = fn(&[String]) -> Result<Value>;
/// Executor: canonical JSON parameters -> effect on the engine.
pub type ExecFn = fn(&mut Engine, &Value) -> Result<Outcome>;

/// Kind, range and default of one dialog parameter.
///
/// `Choice` values are the exact strings of the canonical JSON (serde variant names), shown
/// with their reference labels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamKind {
    Float {
        min: f64,
        max: f64,
        default: f64,
        step: f64,
        decimals: u8,
    },
    Int {
        min: i64,
        max: i64,
        default: i64,
    },
    Bool {
        default: bool,
    },
    Choice {
        options: &'static [(&'static str, &'static str)],
        default: &'static str,
    },
    /// Integer-valued choice (canonical JSON stores the number).
    IntChoice {
        options: &'static [(i64, &'static str)],
        default: i64,
    },
    /// Free text (an expression); `multiline` asks for a text area.
    Text {
        default: &'static str,
        multiline: bool,
    },
    /// An open image (the reference's view selectors). The canonical value is a file path: the GUI
    /// writes the chosen view to a temporary FITS file; `optional` views may stay empty (null).
    View {
        optional: bool,
    },
    /// A file already on disk, chosen in the file browser of the window (the three mono frames
    /// of a composition, the file a command reads or writes). The canonical value is the path.
    Path {
        /// The path may stay empty: the command then picks its own default.
        optional: bool,
    },
    /// A read-only line the GUI fills in from the target image, not a command parameter:
    /// The reference shows it next to the widget it describes (`DebayerDialog`'s "Detected:" label).
    Info {
        source: InfoSource,
    },
}

/// What an [`ParamKind::Info`] line shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum InfoSource {
    /// `DebayerDialog::detectPatternFromHeader`: the Bayer pattern of the header.
    BayerPattern,
}

/// One user-editable parameter of a command, as shown in its tool dialog.
///
/// The key is a top-level key of the canonical JSON parameters. Keys not listed keep the value
/// produced by [`CommandSpec`]'s parser from `ParamTable::defaults` (see `commands::params`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Param {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: ParamKind,
    pub tooltip: &'static str,
}

impl CommandSpec {
    /// Parameter documentation string in the compact form scripts and the control channel read through
    /// `engine.commands`, e.g. `{"beta":f=1,"human_luminance":b=false,"clip_mode":"Clip|Rescale"="Clip"}`.
    /// Commands without a dialog schema document their words in `usage`.
    pub fn params_doc(&self) -> String {
        // Read-only labels (the reference's "Detected:" line) are not command parameters.
        let fields: Vec<String> = self
            .params
            .iter()
            .filter(|p| !matches!(p.kind, ParamKind::Info { .. }))
            .map(|p| match p.kind {
                ParamKind::Float { default, .. } => format!("\"{}\":f={default}", p.key),
                ParamKind::Int { default, .. } => format!("\"{}\":i={default}", p.key),
                ParamKind::Bool { default } => format!("\"{}\":b={default}", p.key),
                ParamKind::Choice { options, default } => {
                    let o: Vec<&str> = crate::parx::map_collect(options, |(v, _)| *v);
                    format!("\"{}\":\"{}\"=\"{default}\"", p.key, o.join("|"))
                }
                ParamKind::IntChoice { options, default } => {
                    let o: Vec<String> = crate::parx::map_collect(options, |(v, _)| v.to_string());
                    format!("\"{}\":i({})={default}", p.key, o.join("|"))
                }
                ParamKind::Text { default, .. } => format!("\"{}\":s={default:?}", p.key),
                ParamKind::View { optional } => format!("\"{}\":view{}", p.key, if optional { "?" } else { "" }),
                ParamKind::Path { optional } => format!("\"{}\":path{}", p.key, if optional { "?" } else { "" }),
                ParamKind::Info { .. } => String::new(),
            })
            .collect();
        format!("{{{}}}", fields.join(","))
    }
}

/// A registered command.
#[derive(Debug, Clone)]
pub struct CommandSpec {
    /// Canonical lowercase name.
    pub name: &'static str,
    /// Alternative names (the reference TSS, the engine command ids, the engine synonyms).
    pub aliases: &'static [&'static str],
    /// One-line usage in the engine notation.
    pub usage: &'static str,
    pub summary: &'static str,
    pub origins: &'static [Origin],
    pub needs_image: bool,
    /// Whether the command is appended to the image history (pure queries are not).
    pub records_history: bool,
    pub parse: ParseFn,
    pub exec: ExecFn,
    /// Dialog schema (empty for commands without a tool dialog).
    pub params: &'static [Param],
}

/// The reference of every command as Markdown, the text of `docs/commands.md`: one section per
/// command with its usage, its summary, its other names and whether it needs a loaded image.
#[cfg(test)]
pub fn reference_markdown(specs: &[CommandSpec]) -> String {
    let mut out = String::from(
        "<!-- prettier-ignore-start -->\n\n\
         # Command Reference\n\n\
         Every command of the engine, as the console, the scripts (`.atsf`, `.ssf`) and `astrot-cli` run it. \
         Parameters in `[brackets]` are optional, `{a | b}` is a choice. `help <command>` prints the same \
         usage in the application.\n\n\
         This file is generated from the command registry: run \
         `ASTROT_BLESS=1 cargo test -p astrot-engine --lib command_reference` after changing a command.\n\n",
    );
    let mut sorted: Vec<&CommandSpec> = specs.iter().collect();
    sorted.sort_by_key(|c| c.name);
    out.push_str(&format!("{} commands.\n\n", sorted.len()));
    for c in sorted {
        out.push_str(&format!("## {}\n\n", c.name));
        out.push_str("```text\n");
        out.push_str(c.usage.trim());
        out.push_str("\n```\n\n");
        let summary = c.summary.trim();
        if !summary.is_empty() {
            out.push_str(summary);
            out.push_str("\n\n");
        }
        let mut notes = Vec::new();
        if !c.aliases.is_empty() {
            notes.push(format!("Also: {}.", c.aliases.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", ")));
        }
        if c.needs_image {
            notes.push("Needs a loaded image.".to_string());
        }
        if !notes.is_empty() {
            out.push_str(&notes.join(" "));
            out.push_str("\n\n");
        }
    }
    out.push_str("<!-- prettier-ignore-end -->\n");
    out
}

#[cfg(test)]
mod reference_tests {
    /// `docs/commands.md` is the reference of the registry as it is; `ASTROT_BLESS=1` writes it.
    #[test]
    fn command_reference_matches_the_registry() {
        let e = crate::Engine::new();
        let text = super::reference_markdown(e.commands());
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/commands.md");
        if std::env::var("ASTROT_BLESS").is_ok_and(|v| v == "1") {
            std::fs::write(&path, &text).expect("docs/commands.md written");
            return;
        }
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        if on_disk != text {
            // Name the sections that differ so the fix is readable from the failure alone.
            let sections = |s: &str| {
                let mut m = std::collections::BTreeMap::new();
                for chunk in s.split("\n## ").skip(1) {
                    let name = chunk.lines().next().unwrap_or("").trim().to_string();
                    m.insert(name, chunk.to_string());
                }
                m
            };
            let disk = sections(&on_disk);
            let want = sections(&text);
            let mut diff = Vec::new();
            for (name, body) in &want {
                match disk.get(name) {
                    None => diff.push(format!("+{name}")),
                    Some(old) if old != body => diff.push(format!("~{name}")),
                    _ => {}
                }
            }
            for name in disk.keys() {
                if !want.contains_key(name) {
                    diff.push(format!("-{name}"));
                }
            }
            let count = |s: &str| s.lines().find(|l| l.ends_with(" commands.")).unwrap_or("").to_string();
            panic!(
                "docs/commands.md is out of date: run ASTROT_BLESS=1 cargo test -p astrot-engine --lib command_reference; \
                 disk [{}] want [{}]; sections: {}",
                count(&on_disk),
                count(&text),
                diff.join(", ")
            );
        }
    }
}
