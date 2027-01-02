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

use std::path::Path;

use astrot_core::{CardValue, Error, Result, SampleFormat};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

// ------------------------------------------------------------------ catalogue export

/// Canonical parameters of `catalogue_export`.
#[derive(Debug, Serialize, Deserialize)]
struct CatalogueExportParams {
    name: String,
    format: String,
    master: String,
    messier: String,
    ngc: String,
    ic: String,
    caldwell: String,
}

/// `_normalize_for_routing`: upper case, spaces removed.
fn routing_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase()
}

/// `_sanitize_filename`: backslashes, slashes and colons become underscores, runs of spaces
/// collapse, and everything outside letters, digits, underscore, dash, dot, parentheses and
/// space is dropped. An empty result is `export`.
fn sanitize_filename(name: &str) -> String {
    let mut s = String::with_capacity(name.len());
    for c in name.trim().chars() {
        match c {
            '\\' | '/' | ':' => s.push('_'),
            c if c.is_whitespace() => s.push(' '),
            c if c.is_alphanumeric() || c == '_' || c == '-' || c == '.' || c == '(' || c == ')' => s.push(c),
            _ => {}
        }
    }
    // Runs of spaces collapse to one, as `re.sub(r"\s+", " ", s)` does.
    let mut out = String::with_capacity(s.len());
    let mut last_space = false;
    for c in s.chars() {
        if c == ' ' {
            if !last_space {
                out.push(c);
            }
            last_space = true;
        } else {
            out.push(c);
            last_space = false;
        }
    }
    let trimmed = out.trim().trim_matches('_').to_string();
    if trimmed.is_empty() { "export".to_string() } else { trimmed }
}

/// The folder of the catalogue the name belongs to (`_pick_target_folder`), with the
/// digit guard of the export action: the prefix is a catalogue only when a digit follows it.
fn target_folder(p: &CatalogueExportParams) -> &str {
    let n = routing_name(&p.name);
    let digit_at = |i: usize| n.as_bytes().get(i).is_some_and(u8::is_ascii_digit);
    let chosen = if n.starts_with('M') && digit_at(1) {
        &p.messier
    } else if n.starts_with("NGC") && digit_at(3) {
        &p.ngc
    } else if n.starts_with("IC") && digit_at(2) {
        &p.ic
    } else if n.starts_with('C') && digit_at(1) {
        &p.caldwell
    } else {
        ""
    };
    if chosen.trim().is_empty() { &p.master } else { chosen }
}

fn parse_catalogue_export(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err(
            "catalogue_export -name=<object> [-format=png|jpg|tif|fit] -master=<dir> [-messier=] [-ngc=] [-ic=] [-caldwell=]",
        ));
    }
    let mut p = CatalogueExportParams {
        name: String::new(),
        format: "png".into(),
        master: String::new(),
        messier: String::new(),
        ngc: String::new(),
        ic: String::new(),
        caldwell: String::new(),
    };
    for a in args {
        let (key, value) =
            a.split_once('=').ok_or_else(|| Error::param("catalogue_export", format!("Unknown parameter {a}, aborting.")))?;
        match key {
            "-name" => p.name = value.to_string(),
            "-format" => p.format = value.to_ascii_lowercase(),
            "-master" | "-folder" => p.master = value.to_string(),
            "-messier" => p.messier = value.to_string(),
            "-ngc" => p.ngc = value.to_string(),
            "-ic" => p.ic = value.to_string(),
            "-caldwell" => p.caldwell = value.to_string(),
            _ => return Err(Error::param("catalogue_export", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if !matches!(p.format.as_str(), "png" | "jpg" | "jpeg" | "tif" | "tiff" | "fit" | "fits" | "fts") {
        return Err(Error::param("catalogue_export", format!("Unknown format {}, aborting.", p.format)));
    }
    ser(&p)
}

fn exec_catalogue_export(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let mut p: CatalogueExportParams = de(v)?;
    p.name = astrot_core::names::for_file(&p.name);
    // The dialog refuses an export without a name or a master folder when Export is pressed.
    if p.name.trim().is_empty() {
        return Err(Error::param("catalogue_export", "Please enter an Image Name (e.g. M31, NGC5060)."));
    }
    if p.master.trim().is_empty() {
        return Err(Error::param("catalogue_export", "Please set a Master Image Folder."));
    }
    let folder = target_folder(&p);
    let dir = e.resolve(folder);
    std::fs::create_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
    let stem = sanitize_filename(&p.name);
    let path = dir.join(format!("{stem}.{}", p.format));
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    save_any(&path, img)?;
    Ok(Outcome {
        messages: vec![format!("Exported: {}", path.display())],
        data: Some(json!({ "file": path.to_string_lossy(), "folder": dir.to_string_lossy(), "name": p.name })),
    })
}

/// Save in the format of the extension: the three formats of the exporter dialog, plus FITS
/// which the same saver understands.
fn save_any(path: &Path, img: &astrot_core::Image) -> Result<()> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => {
            let bytes = astrot_io::export::jpeg_bytes(img, 95, !img.meta.display_top_down)?;
            astrot_io::export::write_bytes(path, &bytes)
        }
        "tif" | "tiff" => astrot_io::save_as_shown(path, img, &astrot_io::SaveOptions { sample: SampleFormat::U16, ..Default::default() }),
        _ => astrot_io::save_as_shown(path, img, &astrot_io::SaveOptions::default()),
    }
}

// ------------------------------------------------------------------ FITS bundle

/// Canonical parameters of `fits_bundle`.
#[derive(Debug, Serialize, Deserialize)]
struct BundleParams {
    out: String,
    /// The frames of the bundle: the list of the command line, or the text field of the window
    /// (names separated by commas, semicolons or whitespace).
    #[serde(default, deserialize_with = "bundle_files")]
    files: Vec<String>,
    /// An open view chosen in the window, appended to the frames; `resolve_views` writes its
    /// temporary FITS path here. Null (no view selected) deserializes to None.
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    separate: bool,
    #[serde(default = "bundle_format")]
    format: String,
}

fn bundle_format() -> String {
    "f32".into()
}

fn bundle_files<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    use serde::Deserialize;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum FilesForm {
        List(Vec<String>),
        Text(String),
    }
    Ok(match FilesForm::deserialize(d)? {
        FilesForm::List(v) => v,
        FilesForm::Text(t) => t.split([',', ';', '\n', '\t']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect(),
    })
}

fn parse_fits_bundle(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err("fits_bundle -out=<file.fit> <file> [<file> ...] [-separate] [-format=f32|f64|u16|u8]"));
    }
    let mut p = BundleParams { out: String::new(), files: Vec::new(), view: None, separate: false, format: "f32".into() };
    for a in args {
        if a == "-separate" {
            p.separate = true;
            continue;
        }
        if let Some(v) = a.strip_prefix("-out=") {
            p.out = v.to_string();
        } else if let Some(v) = a.strip_prefix("-view=") {
            p.view = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-format=") {
            p.format = v.to_ascii_lowercase();
        } else if a.starts_with('-') {
            return Err(Error::param("fits_bundle", format!("Unknown parameter {a}, aborting.")));
        } else {
            p.files.push(a.to_string());
        }
    }
    if p.out.trim().is_empty() {
        return Err(Error::param("fits_bundle", "Missing argument to -out=, aborting."));
    }
    if p.files.is_empty() && p.view.as_deref().unwrap_or("").trim().is_empty() {
        return Err(Error::param("fits_bundle", "There are no open image or table views to export."));
    }
    if !matches!(p.format.as_str(), "f32" | "f64" | "u16" | "u8") {
        return Err(Error::param("fits_bundle", format!("Unknown format {}, aborting.", p.format)));
    }
    ser(&p)
}

fn exec_fits_bundle(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: BundleParams = de(v)?;
    let sample = match p.format.as_str() {
        "f64" => SampleFormat::F64,
        "u16" => SampleFormat::U16,
        "u8" => SampleFormat::U8,
        _ => SampleFormat::F32,
    };
    let out = e.resolve(&p.out);
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
    }
    let mut entries: Vec<Value> = Vec::new();
    // The open view chosen in the window is appended to the frames of the list; `resolve_views`
    // has written its temporary FITS path into `view`.
    let mut files = p.files.clone();
    if let Some(view) = p.view.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        files.push(view.to_string());
    }
    if files.is_empty() {
        return Err(Error::param("fits_bundle", "There are no open image or table views to export."));
    }
    if p.separate
        && let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
    }
    let paths: Vec<(usize, std::path::PathBuf)> = files.iter().map(|file| e.image_path(file)).enumerate().collect();
    let single_file = |title: &str| out.parent().unwrap_or(Path::new(".")).join(format!("{title}.fit"));
    for (_, path) in &paths {
        let single = p.separate.then(|| single_file(&astrot_core::paths::image_stem(path).unwrap_or_else(|| "IMAGE".to_string())));
        for written in single.iter().chain([&out]) {
            if let Some((_, source)) = paths.iter().find(|(_, source)| astrot_core::paths::same_file(source, written)) {
                return Err(Error::param(
                    "fits_bundle",
                    format!("the result would replace the original {}: choose another folder", source.display()),
                ));
            }
        }
    }
    // Frames of the same name write the same single file: the last one stays.
    let titles: std::collections::BTreeSet<_> =
        paths.iter().map(|(_, path)| astrot_core::paths::image_stem(path).map(|s| s.to_lowercase())).collect();
    let workers = if p.separate && titles.len() < paths.len() { 1 } else { astrot_seq::parallel::max_threads().min(4) };
    let encoded = astrot_seq::parallel::map_ordered(&paths, workers, |(index, path)| -> Result<(Vec<u8>, Value)> {
        let mut img =
            astrot_io::load(path).map_err(|err| Error::param("fits_bundle", format!("Could not read {}: {err}", path.display())))?;
        let title = astrot_core::paths::image_stem(path).unwrap_or_else(|| "IMAGE".to_string());
        img.meta.set("EXTNAME", CardValue::Str(title.clone()), "name of this image");
        let hdu = if *index == 0 {
            astrot_fits::write_image_bytes(&img, sample)?
        } else {
            astrot_fits::write_image_extension_bytes(&img, sample)?
        };
        if p.separate {
            astrot_fits::write_image_checksum(single_file(&title), &img, sample, false)?;
        }
        let entry = json!({ "ext": index, "name": title, "width": img.width(), "height": img.height(), "channels": img.channels() });
        Ok((hdu, entry))
    });
    let mut bytes: Vec<u8> = Vec::new();
    for one in encoded {
        let (hdu, entry) = one?;
        bytes.extend_from_slice(&hdu);
        entries.push(entry);
    }
    astrot_core::atomic::write_atomic(&out, &bytes)?;
    Ok(Outcome {
        messages: vec![format!("Exported {} images to {}", entries.len(), out.display())],
        data: Some(json!({ "file": out.to_string_lossy(), "entries": entries })),
    })
}

// ------------------------------------------------------------------ tables

fn parse_table(args: &[String]) -> Result<Value> {
    let sub = args.first().map(String::as_str).unwrap_or("");
    let mut value = match sub {
        "new" => {
            let name = args.get(1).ok_or_else(|| words::usage_err("table new <name> <column1,column2,...>"))?;
            let columns = args.get(2).ok_or_else(|| words::usage_err("table new <name> <column1,column2,...>"))?;
            let columns: Vec<String> = columns.split(',').map(|s| s.trim().to_string()).collect();
            if columns.iter().any(String::is_empty) {
                return Err(Error::param("table", "Empty column name, aborting."));
            }
            json!({ "action": "new", "name": name, "columns": columns })
        }
        "add" => {
            let name = args.get(1).ok_or_else(|| words::usage_err("table add <name> <v1,v2,...>"))?;
            let row = args.get(2).ok_or_else(|| words::usage_err("table add <name> <v1,v2,...>"))?;
            json!({ "action": "add", "name": name, "row": split_row(row) })
        }
        "delete" | "del" => {
            let name = args.get(1).ok_or_else(|| words::usage_err("table delete <name> <row>"))?;
            let row: usize = args.get(2).and_then(|r| r.parse().ok()).ok_or_else(|| words::usage_err("table delete <name> <row>"))?;
            json!({ "action": "delete", "name": name, "row": row })
        }
        "save" => {
            let name = args.get(1).ok_or_else(|| words::usage_err("table save <name> <file.csv>"))?;
            let file = args.get(2).ok_or_else(|| words::usage_err("table save <name> <file.csv>"))?;
            json!({ "action": "save", "name": name, "file": file })
        }
        "clear" => {
            let name = args.get(1).ok_or_else(|| words::usage_err("table clear <name>"))?;
            json!({ "action": "clear", "name": name })
        }
        "list" => json!({ "action": "list" }),
        _ => return Err(words::usage_err("table new|add|delete|save|clear|list ...")),
    };
    if args.len() > 3 {
        return Err(Error::param("table", format!("Unknown parameter {}, aborting.", args[3])));
    }
    // The window shows one row per field of the command: the keys it does not fill keep the value
    // that means "not given".
    if let Some(o) = value.as_object_mut() {
        o.entry("name").or_insert(json!(""));
        o.entry("columns").or_insert(json!(""));
        o.entry("fields").or_insert(json!(""));
        o.entry("row").or_insert(json!(0));
        o.entry("file").or_insert(json!(""));
    }
    Ok(value)
}

/// A field of the `table` command as text: a list of values is joined with commas, anything else
/// is the text the window typed.
fn table_field(v: &Value, key: &str) -> Option<String> {
    match v.get(key) {
        Some(Value::Array(a)) => Some(a.iter().map(crate::commands::value_word).collect::<Vec<_>>().join(",")),
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Null) | None => None,
        Some(other) => Some(other.to_string()),
    }
}

/// A row is a comma separated list; a field may be quoted to keep its commas, as in CSV.
fn split_row(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// CSV field, quoted when it holds a comma, a quote or a newline.
fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

fn exec_table(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let action = v.get("action").and_then(Value::as_str).unwrap_or("");
    let name = v.get("name").and_then(Value::as_str).unwrap_or("");
    let find = |tables: &Vec<crate::Table>, n: &str| tables.iter().position(|t| t.name == n);
    match action {
        "new" => {
            if find(&e.tables, name).is_some() {
                return Err(Error::param("table", format!("A table named {name} already exists, aborting.")));
            }
            let typed = table_field(v, "columns").unwrap_or_default();
            let columns: Vec<String> = if typed.is_empty() {
                match v.get("columns") {
                    Some(Value::Array(a)) => a.iter().map(crate::commands::value_word).collect(),
                    _ => Vec::new(),
                }
            } else {
                split_row(&typed)
            };
            let columns: Vec<String> = columns.into_iter().map(|c| c.trim().to_string()).collect();
            if columns.iter().any(String::is_empty) {
                return Err(Error::param("table", "Empty column name, aborting."));
            }
            e.tables.push(crate::Table { name: name.to_string(), columns, rows: Vec::new() });
            Ok(Outcome::msg(format!("Table {name} created")))
        }
        "add" => {
            let i = find(&e.tables, name).ok_or_else(|| Error::param("table", format!("No table named {name}, aborting.")))?;
            // The window types the row in its own single field; a line of words carries it as a list.
            let typed = table_field(v, "fields").unwrap_or_default();
            let row: Vec<String> = if typed.is_empty() {
                match v.get("row") {
                    Some(Value::Array(a)) => a.iter().map(crate::commands::value_word).collect(),
                    _ => Vec::new(),
                }
            } else {
                split_row(&typed)
            };
            if row.len() != e.tables[i].columns.len() {
                return Err(Error::param(
                    "table",
                    format!("The row has {} fields and the table {} columns, aborting.", row.len(), e.tables[i].columns.len()),
                ));
            }
            e.tables[i].rows.push(row);
            Ok(Outcome::msg(format!("Table {name}: {} rows", e.tables[i].rows.len())))
        }
        "delete" => {
            let i = find(&e.tables, name).ok_or_else(|| Error::param("table", format!("No table named {name}, aborting.")))?;
            let row = match v.get("row") {
                Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as usize,
                Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
                _ => 0,
            };
            if row >= e.tables[i].rows.len() {
                return Err(Error::param("table", format!("No row {row} in table {name}, aborting.")));
            }
            e.tables[i].rows.remove(row);
            Ok(Outcome::msg(format!("Table {name}: {} rows", e.tables[i].rows.len())))
        }
        "clear" => {
            let i = find(&e.tables, name).ok_or_else(|| Error::param("table", format!("No table named {name}, aborting.")))?;
            e.tables[i].rows.clear();
            Ok(Outcome::msg(format!("Table {name}: 0 rows")))
        }
        "save" => {
            let i = find(&e.tables, name).ok_or_else(|| Error::param("table", format!("No table named {name}, aborting.")))?;
            let file = v.get("file").and_then(Value::as_str).unwrap_or("");
            let path = e.resolve(file);
            let table = &e.tables[i];
            let mut text = crate::parx::map_collect(&table.columns[..], |c| csv_field(c)).join(",");
            for row in &table.rows {
                text.push('\n');
                text.push_str(&crate::parx::map_collect(&row[..], |c| csv_field(c)).join(","));
            }
            text.push('\n');
            astrot_core::atomic::write_atomic(&path, text.as_bytes())?;
            Ok(Outcome {
                messages: vec![format!("{} has been saved.", path.display())],
                data: Some(json!({ "file": path.to_string_lossy(), "rows": table.rows.len() })),
            })
        }
        _ => {
            let names: Vec<Value> =
                crate::parx::map_collect(&e.tables[..], |t| json!({ "name": t.name, "columns": t.columns, "rows": t.rows.len() }));
            let messages = if e.tables.is_empty() {
                vec!["No tables loaded.".to_string()]
            } else {
                e.tables.iter().map(|t| format!("{}: {} columns, {} rows", t.name, t.columns.len(), t.rows.len())).collect()
            };
            Ok(Outcome { messages, data: Some(json!({ "tables": names })) })
        }
    }
}

// ------------------------------------------------------------------ registry

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "catalogue_export",
            aliases: &["acv_export"],
            usage: "catalogue_export -name=<object> [-format=png|jpg|tif|fit] -master=<dir> [-messier=] [-ngc=] [-ic=] [-caldwell=]",
            summary: "Astro Catalog Viewer exporter: save the image in the folder of its catalog (M, NGC, IC, Caldwell, master)",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: false,
            parse: parse_catalogue_export,
            exec: exec_catalogue_export,
            params: &[],
        },
        CommandSpec {
            name: "fits_bundle",
            aliases: &["export_fits_bundle"],
            usage: "fits_bundle -out=<file.fit> <file> [<file> ...] [-separate] [-format=f32|f64|u16|u8]",
            summary: "Export several images into one multi-extension FITS bundle, optionally with one file each",
            origins: &[Origin::Toolkit],
            needs_image: false,
            records_history: false,
            parse: parse_fits_bundle,
            exec: exec_fits_bundle,
            params: &[],
        },
        CommandSpec {
            name: "table",
            aliases: &["create_table"],
            usage: "table new <name> <col1,col2,...> | table add <name> <v1,v2,...> | table delete <name> <row> | table clear <name> | table save <name> <file.csv> | table list",
            summary: "Create and edit a table document of named columns and rows, saved as a comma separated file",
            origins: &[Origin::Toolkit],
            needs_image: false,
            records_history: false,
            parse: parse_table,
            exec: exec_table,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::Engine;

    /// The table document follows the rows of its window: one field per action, the columns and
    /// the values written as text, exactly as the dialog sends them.
    #[test]
    fn table_follows_the_rows_of_its_window() {
        let mut e = Engine::new();
        let v = json!({ "action": "new", "name": "obs", "columns": "date,exposure", "fields": "", "row": 0, "file": "" });
        e.exec_json("table", &v).expect("the table is created");
        let v = json!({ "action": "add", "name": "obs", "columns": "", "fields": "2026-10-27,120", "row": 0, "file": "" });
        e.exec_json("table", &v).expect("the row is added");
        assert_eq!(e.tables[0].rows, vec![vec!["2026-10-27".to_string(), "120".to_string()]]);
        let v = json!({ "action": "add", "name": "obs", "fields": "one", "row": 0, "columns": "", "file": "" });
        let err = e.exec_json("table", &v).expect_err("one value for two columns");
        assert!(format!("{err}").contains("1 fields and the table 2 columns"), "{err}");
        let v = json!({ "action": "delete", "name": "obs", "row": "0", "columns": "", "fields": "", "file": "" });
        e.exec_json("table", &v).expect("the row is deleted");
        assert!(e.tables[0].rows.is_empty());
        // The line still carries a row as a list, and the window still types one as text.
        let out = e.exec_line("table add obs 2026-10-28,60").expect("the line adds a row");
        assert_eq!(out.messages[0], "Table obs: 1 rows");
    }

    fn params(name: &str) -> CatalogueExportParams {
        CatalogueExportParams {
            name: name.into(),
            format: "png".into(),
            master: "/tmp/master".into(),
            messier: "/tmp/m".into(),
            ngc: "/tmp/ngc".into(),
            ic: "/tmp/ic".into(),
            caldwell: "/tmp/c".into(),
        }
    }

    #[test]
    fn the_catalogue_is_chosen_by_the_prefix_and_a_digit() {
        for (name, want) in [
            ("M31", "/tmp/m"),
            ("M 31", "/tmp/m"),
            ("m42", "/tmp/m"),
            ("NGC5060", "/tmp/ngc"),
            ("NGC 5060", "/tmp/ngc"),
            ("IC405", "/tmp/ic"),
            ("C14", "/tmp/c"),
            ("Abell 21", "/tmp/master"),
            ("Messier 31", "/tmp/master"),
            ("M", "/tmp/master"),
            ("NGC", "/tmp/master"),
            ("IC", "/tmp/master"),
            ("Mars", "/tmp/master"),
        ] {
            assert_eq!(target_folder(&params(name)), want, "{name}");
        }
        // An empty folder of the catalogue falls back to the master one.
        let mut p = params("M31");
        p.messier.clear();
        assert_eq!(target_folder(&p), "/tmp/master");
    }

    #[test]
    fn the_name_is_sanitised_like_the_dialog() {
        assert_eq!(sanitize_filename("M31"), "M31");
        assert_eq!(sanitize_filename("  M 31  "), "M 31");
        assert_eq!(sanitize_filename("M31/Ha:only"), "M31_Ha_only");
        assert_eq!(sanitize_filename("M31*?"), "M31");
        assert_eq!(sanitize_filename("***"), "export");
        assert_eq!(sanitize_filename(""), "export");
    }

    #[test]
    fn the_rows_of_a_table_quote_their_commas() {
        assert_eq!(split_row("1,2,3"), vec!["1", "2", "3"]);
        assert_eq!(split_row("a,\"b,c\",d"), vec!["a", "b,c", "d"]);
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    }

    #[test]
    fn a_table_is_created_filled_and_saved() {
        let mut e = Engine::new();
        // The table is written into the working directory: a scratch folder, not the sources.
        let dir = std::env::temp_dir().join(format!("astrot_table_save_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        e.cwd = dir.clone();
        e.exec_line("table new stars name,ra,dec").unwrap();
        e.exec_line("table add stars M31,10.68,41.27").unwrap();
        e.exec_line("table add stars M33,23.46,30.66").unwrap();
        let out = e.exec_line("table save stars stars.csv").unwrap();
        assert!(out.messages.iter().any(|m| m.contains("stars.csv has been saved.")));
        let text = std::fs::read_to_string(e.cwd.join("stars.csv")).unwrap();
        assert_eq!(text, "name,ra,dec\nM31,10.68,41.27\nM33,23.46,30.66\n");
        // A wrong number of fields is refused, and the table keeps its rows.
        assert!(e.exec_line("table add stars only_one").is_err());
        assert!(e.exec_line("table delete stars 9").is_err());
        let list = e.exec_line("table list").unwrap();
        let data = list.data.unwrap();
        assert_eq!(data["tables"][0]["rows"], 2);
        e.exec_line("table delete stars 0").unwrap();
        assert_eq!(e.tables[0].rows.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_image_goes_to_the_folder_of_its_catalogue() {
        let mut e = Engine::new();
        let dir = std::env::temp_dir().join(format!("astrot-acv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        e.cwd = dir.clone();
        let img = astrot_core::Image::new(4, 3, 1).unwrap();
        e.image = Some(img);
        let line = format!("catalogue_export -name=M31 -format=png -master={0}/master -messier={0}/messier", dir.display());
        let out = e.exec_line(&line).unwrap();
        let written = dir.join("messier").join("M31.png");
        assert!(written.exists(), "{:?}", out.messages);
        // The same name with a slash in it stays inside the folder.
        let line = format!("catalogue_export -name=M31/special -master={}/master", dir.display());
        e.exec_line(&line).unwrap();
        assert!(dir.join("master").join("M31_special.png").exists());
        // `acv_export` is the name of the reference window and runs the same command.
        let line = format!("acv_export -name=Mosaic -master={}/master", dir.display());
        let out = e.exec_line(&line).unwrap();
        assert!(dir.join("master").join("Mosaic.png").exists(), "{:?}", out.messages);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bundle_has_one_extension_per_image() {
        let mut e = Engine::new();
        let dir = std::env::temp_dir().join(format!("astrot-bundle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        e.cwd = dir.clone();
        for (name, w, h) in [("first", 6, 4), ("second", 8, 5)] {
            let mut img = astrot_core::Image::new(w, h, 1).unwrap();
            img.data_mut().iter_mut().enumerate().for_each(|(i, v)| *v = i as f32);
            astrot_io::save(dir.join(format!("{name}.fit")), &img, &astrot_io::SaveOptions::default()).unwrap();
        }
        // the separate files would take the place of the originals
        assert!(e.exec_line("fits_bundle -out=bundle.fit first.fit second.fit -separate").is_err());
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let out = e.exec_line("fits_bundle -out=out/bundle.fit first.fit second.fit -separate").unwrap();
        assert!(dir.join("out/bundle.fit").exists() && dir.join("out/first.fit").exists());
        let bytes = std::fs::read(dir.join("out/bundle.fit")).unwrap();
        // The primary HDU and one extension, each with its own geometry.
        let images = astrot_fits::parse_hdus(&bytes).unwrap();
        assert_eq!(images.len(), 2);
        let name = images[1].cards.iter().find(|c| c.key == "EXTNAME").and_then(|c| c.value.as_str());
        assert_eq!(name, Some("second"));
        let data = out.data.unwrap();
        assert_eq!(data["entries"][1]["width"], 8);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
