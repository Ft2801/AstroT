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

//! Structural checks run by `cargo xtask ci`:
//!
//! * [`layers`]: every workspace crate depends only on crates of a lower layer, and only the UI
//!   layers may use GUI toolkits (egui, eframe, winit, rfd).
//! * [`style`]: owner rule, no emoji and no em/en dashes anywhere in the repository text files.
//! * [`assets`]: every data artefact in `data.lock` and every bundled asset under `assets/` has a
//!   row in `ATTRIBUTION.md`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Layer of every workspace crate. A crate may depend only on crates with a strictly lower
/// layer, except crates of the same layer listed in `SAME_LAYER_OK`.
pub const LAYERS: &[(&str, u8)] = &[
    ("astrot-core", 0),
    ("astrot-par", 0),
    ("astrot-stats", 0),
    ("astrot-fftw", 0),
    ("astrot-lcmsff", 0),
    ("astrot-fits", 1),
    ("astrot-xisf", 1),
    ("astrot-expr", 1),
    ("astrot-cv", 1),
    ("astrot-gsl", 1),
    ("astrot-demosaic", 1),
    ("astrot-net", 1),
    ("astrot-io", 2),
    ("astrot-stretch", 3),
    ("astrot-ops", 3),
    ("astrot-calib", 3),
    ("astrot-seq", 3),
    ("astrot-register", 3),
    ("astrot-stack", 3),
    ("astrot-background", 3),
    ("astrot-filters", 3),
    ("astrot-color", 3),
    ("astrot-engine", 4),
    ("astrot-ui", 5),
    ("astrot-cli", 6),
    ("astrot-app", 6),
];

/// Same-layer dependencies that are allowed (processing crates reusing each other's kernels).
const SAME_LAYER_OK: &[(&str, &str)] = &[
    // The loops on every core are shared by every compute crate, the statistics included.
    ("astrot-core", "astrot-par"),
    ("astrot-stats", "astrot-par"),
    ("astrot-calib", "astrot-ops"),
    ("astrot-register", "astrot-ops"),
    ("astrot-stack", "astrot-ops"),
    ("astrot-stack", "astrot-seq"),
    ("astrot-register", "astrot-seq"),
    ("astrot-calib", "astrot-seq"),
    ("astrot-background", "astrot-ops"),
    ("astrot-color", "astrot-filters"),
    ("astrot-register", "astrot-filters"),
    // The functions of Pixel Math (boxblur, gauss, median, the statistics) are the kernels of the
    // OpenCV ports.
    ("astrot-expr", "astrot-cv"),
];

/// GUI toolkits: only layers >= 5 may depend on them.
const GUI_CRATES: &[&str] = &["egui", "eframe", "winit", "rfd", "egui_extras", "egui-winit", "egui_glow", "glow"];

fn layer_of(name: &str) -> Option<u8> {
    LAYERS.iter().find(|(n, _)| *n == name).map(|(_, l)| *l)
}

/// Dependencies listed in the `[dependencies]` table of a manifest (dev-dependencies excluded).
fn manifest_deps(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_deps = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_deps = t == "[dependencies]" || t.starts_with("[target.") && t.ends_with(".dependencies]");
            continue;
        }
        if !in_deps || t.is_empty() || t.starts_with('#') {
            continue;
        }
        let name: String = t.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        if !name.is_empty() {
            out.push(name);
        }
    }
    out
}

fn package_name(text: &str) -> Option<String> {
    let mut in_pkg = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_pkg = t == "[package]";
            continue;
        }
        if in_pkg && let Some(rest) = t.strip_prefix("name") {
            let v = rest.trim_start().trim_start_matches('=').trim().trim_matches('"');
            return Some(v.to_string());
        }
    }
    None
}

pub fn layers(root: &Path) -> Result<String, Vec<String>> {
    let mut errors = Vec::new();
    let mut seen = 0usize;
    let crates_dir = root.join("crates");
    let mut manifests: Vec<PathBuf> = match fs::read_dir(&crates_dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path().join("Cargo.toml")).filter(|p| p.exists()).collect(),
        Err(e) => return Err(vec![format!("cannot read {}: {e}", crates_dir.display())]),
    };
    manifests.sort();
    for m in manifests {
        let text = match fs::read_to_string(&m) {
            Ok(t) => t,
            Err(e) => {
                errors.push(format!("{}: {e}", m.display()));
                continue;
            }
        };
        let Some(name) = package_name(&text) else {
            errors.push(format!("{}: no [package] name", m.display()));
            continue;
        };
        let Some(my) = layer_of(&name) else {
            errors.push(format!("{name}: not registered in xtask/src/checks.rs LAYERS"));
            continue;
        };
        seen += 1;
        for dep in manifest_deps(&text) {
            if GUI_CRATES.contains(&dep.as_str()) && my < 5 {
                errors.push(format!("{name} (L{my}) depends on GUI crate {dep}: only L5+ may"));
            }
            if let Some(dl) = layer_of(&dep) {
                let same_ok = SAME_LAYER_OK.iter().any(|(a, b)| *a == name && *b == dep);
                if dl > my || (dl == my && !same_ok) {
                    errors.push(format!("{name} (L{my}) must not depend on {dep} (L{dl})"));
                }
            }
        }
    }
    if errors.is_empty() { Ok(format!("layers OK ({seen} crates)")) } else { Err(errors) }
}

/// Characters the owner banned from every text file: em/en dashes and their look-alikes, and
/// emoji (pictographs, dingbats, symbols with emoji presentation, joiners and selectors).
pub fn banned_char(c: char) -> Option<&'static str> {
    let u = c as u32;
    match u {
        0x2012..=0x2015 | 0x2E3A | 0x2E3B | 0xFE58 | 0xFE31 | 0xFE32 => Some("dash"),
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE0F | 0x200D | 0x20E3 => Some("emoji"),
        0x231A | 0x231B | 0x2328 | 0x23CF | 0x23E9..=0x23F3 | 0x23F8..=0x23FA | 0x3030 | 0x303D | 0x3297 | 0x3299 => Some("emoji"),
        _ => None,
    }
}

const TEXT_EXT: &[&str] =
    &["rs", "md", "toml", "py", "sh", "json", "txt", "cpp", "h", "ssf", "atsf", "yml", "yaml", "lock", "jsonl", "svg"];
// Packaging products can contain copied third-party source and generated documentation; they are
// not project source and must not make a second pre-commit run fail after a local release build.
const SKIP_DIRS: &[&str] =
    &["target", ".git", "data", "deps", "dist", "stage", "generated", "__pycache__", ".venv", "venv", ".cache", "node_modules", "local"];

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with("target") {
                walk(&p, out);
            }
        } else {
            let ext = p.extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if TEXT_EXT.contains(&ext.as_str()) || name == "LICENSE" {
                out.push(p);
            }
        }
    }
}

pub fn style(root: &Path) -> Result<String, Vec<String>> {
    let mut files = Vec::new();
    walk(root, &mut files);
    files.sort();
    let mut errors = Vec::new();
    for f in &files {
        let Ok(text) = fs::read_to_string(f) else { continue };
        for (ln, line) in text.lines().enumerate() {
            for c in line.chars() {
                if let Some(kind) = banned_char(c) {
                    let rel = f.strip_prefix(root).unwrap_or(f);
                    errors.push(format!("{}:{}: banned {kind} U+{:04X}", rel.display(), ln + 1, c as u32));
                    break;
                }
            }
        }
    }
    if errors.is_empty() { Ok(format!("style OK ({} files, no emoji, no em/en dash)", files.len())) } else { Err(errors) }
}

/// `data.lock` names and `assets/` files must each have an `ATTRIBUTION.md` row mentioning them.
pub fn assets(root: &Path) -> Result<String, Vec<String>> {
    let attribution = fs::read_to_string(root.join("ATTRIBUTION.md")).unwrap_or_default();
    let mut errors = Vec::new();
    let mut checked = BTreeMap::new();
    if let Ok(lock) = fs::read_to_string(root.join("data.lock")) {
        for line in lock.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let dest = line.split('\t').nth(5).unwrap_or("").trim().to_string();
            if dest.is_empty() {
                errors.push(format!("data.lock: malformed row: {line}"));
                continue;
            }
            if !attribution.contains(&format!("`{dest}`")) {
                errors.push(format!("ATTRIBUTION.md has no row for data artefact `{dest}`"));
            }
            checked.insert(dest, ());
        }
    }
    let mut files = Vec::new();
    collect_files(&root.join("assets"), &mut files);
    for f in files {
        // ATTRIBUTION.md names the assets with `/`, whatever the separator of the host system.
        let rel = f.strip_prefix(root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        if rel.ends_with("README.md") {
            continue;
        }
        if !attribution.contains(&format!("`{rel}`")) {
            errors.push(format!("ATTRIBUTION.md has no row for asset `{rel}`"));
        }
        checked.insert(rel, ());
    }
    if errors.is_empty() { Ok(format!("assets OK ({} artefacts attributed)", checked.len())) } else { Err(errors) }
}

/// The first line of the licence block every source file of the repository opens with.
pub const HEADER_MARKER: &str = "This file is part of AstroT, a Professional Astrophotography Processing Suite.";

/// The kinds of file that carry the licence block (code, build files, scripts, workflows).
const HEADER_EXT: &[&str] = &["rs", "toml", "py", "sh", "yml", "yaml", "bat", "cmd", "iss", "js", "css", "html"];

/// Directories whose files are generated or fetched, never written by hand.
const HEADER_SKIP: &[&str] =
    &["target", ".git", "data", "deps", "dist", "stage", "generated", "__pycache__", ".venv", "venv", ".cache", "node_modules", "local"];

fn walk_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if !HEADER_SKIP.contains(&name.as_str()) && !name.starts_with("target") {
                walk_sources(&p, out);
            }
        } else if p.extension().is_some_and(|x| HEADER_EXT.contains(&x.to_string_lossy().as_ref())) {
            out.push(p);
        }
    }
}

/// What is wrong with the header of a file, if anything. Every header has the same shape: a rule, the
/// licence, a rule, where the file comes from, a rule, a blank line. A shebang or `@echo off` may
/// stand before it.
pub fn header_fault(text: &str) -> Option<&'static str> {
    let mut lines = text.lines().take(60).peekable();
    while lines.next_if(|l| l.starts_with("#!") || l.starts_with("@echo")).is_some() {}
    let Some(first) = lines.next() else { return Some("no licence block") };
    let is_rule = |l: &str| l.split_once(' ').is_some_and(|(_, r)| r.len() >= 20 && r.bytes().all(|b| b == b'-'));
    if !is_rule(first) || !lines.next().is_some_and(|l| l.ends_with(HEADER_MARKER)) {
        return Some("no licence block");
    }
    let mark = first.split(' ').next().unwrap_or("");
    let mut block = || {
        for (n, l) in lines.by_ref().enumerate() {
            if l == first {
                return Some(n);
            }
            if !l.starts_with(mark) {
                return None;
            }
        }
        None
    };
    if block().is_none_or(|n| n < 10) {
        return Some("the licence is cut or has no rule under it");
    }
    if block().is_none_or(|n| n == 0) {
        return Some("no note on where the file comes from, closed by a rule");
    }
    if lines.next().is_some_and(|l| !l.is_empty()) { Some("no blank line under the header") } else { None }
}

/// The addresses the header of a file names, those of the licence of AstroT aside: the projects the
/// file carries.
fn header_origins(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for line in text.lines().take_while(|l| !l.is_empty()) {
        words.extend(line.split_whitespace().skip(1).map(str::to_string));
    }
    let of = |word: &String| {
        let from = word.find("https://").or_else(|| word.find("http://"))?;
        let end = word[from..].find([')', ',', ';', '>']).map_or(word.len(), |n| from + n);
        Some(word[from..end].trim_end_matches(['.', ':', '/']).to_string())
    };
    words.iter().filter_map(of).filter(|url| !url.ends_with("gnu.org/licenses")).collect()
}

/// `CONTRIBUTING.md`, "Copyright headers": every source file opens with the licence block, and every
/// project its header names has a row in ATTRIBUTION.md.
pub fn headers(root: &Path) -> Result<String, Vec<String>> {
    let attribution = fs::read_to_string(root.join("ATTRIBUTION.md")).unwrap_or_default();
    let mut files = Vec::new();
    walk_sources(root, &mut files);
    files.sort();
    let errors: Vec<String> = files
        .iter()
        .filter_map(|f| {
            let text = fs::read_to_string(f).ok()?;
            let unknown = || header_origins(&text).into_iter().find(|url| !attribution.contains(url.as_str()));
            let fault = match header_fault(&text) {
                Some(fault) => fault.to_string(),
                None => format!("ATTRIBUTION.md has no row for {}", unknown()?),
            };
            Some(format!("{}: {fault}", f.strip_prefix(root).unwrap_or(f).to_string_lossy().replace('\\', "/")))
        })
        .collect();
    if errors.is_empty() { Ok(format!("headers OK ({} files)", files.len())) } else { Err(errors) }
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let p = e.path();
        if p.is_dir() { collect_files(&p, out) } else { out.push(p) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banned_chars_are_detected() {
        assert_eq!(banned_char('\u{2014}'), Some("dash"));
        assert_eq!(banned_char('\u{2013}'), Some("dash"));
        assert_eq!(banned_char('\u{1F680}'), Some("emoji"));
        assert_eq!(banned_char('\u{2705}'), Some("emoji"));
        assert_eq!(banned_char('-'), None);
        assert_eq!(banned_char('\u{00A9}'), None, "copyright sign is allowed");
        assert_eq!(banned_char('\u{2264}'), None, "math symbols are allowed");
    }

    #[test]
    fn a_header_names_its_origins() {
        let text = "// see <https://www.gnu.org/licenses/>.\n// from Some Library\n// (https://example.org/lib), and\n// https://example.org/other.\n\n// https://example.org/below\n";
        assert_eq!(header_origins(text), ["https://example.org/lib", "https://example.org/other"]);
    }

    #[test]
    fn manifest_parsing() {
        let t = "[package]\nname = \"sample-crate\"\n[dependencies]\nastrot-core.workspace = true\negui = \"0.33\"\n[dev-dependencies]\nastrot-io = {path=\"x\"}\n";
        assert_eq!(package_name(t).as_deref(), Some("sample-crate"));
        assert_eq!(manifest_deps(t), vec!["astrot-core".to_string(), "egui".to_string()]);
    }

    #[test]
    fn every_header_has_the_same_shape() {
        let rule = format!("# {}\n", "-".repeat(77));
        let licence = format!("{rule}# {HEADER_MARKER}\n{}{rule}", "# licence\n".repeat(14));
        let whole = format!("#!/usr/bin/env python3\n{licence}# This file is an original work of AstroT.\n{rule}\nimport os\n");
        assert_eq!(header_fault(&whole), None);
        assert!(header_fault("fn main() {}\n").is_some());
        assert!(header_fault(&format!("{licence}\nimport os\n")).is_some(), "no note");
        assert!(header_fault(&format!("{licence}# This file is an original work of AstroT.\n\nimport os\n")).is_some(), "open");
        assert!(header_fault(&whole.replace("\n\nimport", "\nimport")).is_some(), "no blank line");
        assert!(header_fault(&format!("{}{licence}", "x\n".repeat(40))).is_some(), "too late");
    }

    #[test]
    fn generated_packages_are_not_treated_as_project_sources() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("astrot-xtask-walk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src"))?;
        let source = root.join("src/source.py");
        let rule = format!("# {}\n", "-".repeat(77));
        let licence = format!("{rule}# {HEADER_MARKER}\n{}{rule}", "# licence\n".repeat(14));
        fs::write(&source, format!("{licence}# This file is an original work of AstroT.\n{rule}\nimport os\n"))?;
        for generated in ["dist", "packaging/stage", "packaging/generated", ".venv", ".cache"] {
            let dir = root.join(generated);
            fs::create_dir_all(&dir)?;
            fs::write(dir.join("generated.py"), format!("# not a project header {}\n", '\u{2014}'))?;
        }
        assert!(style(&root).is_ok(), "generated text must not affect style");
        assert!(headers(&root).is_ok(), "generated code must not affect headers");
        fs::write(&source, format!("# no project header {}\n", '\u{2014}'))?;
        assert!(style(&root).is_err(), "real project sources must still be checked");
        assert!(headers(&root).is_err(), "real project headers must still be checked");
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn every_source_file_of_the_repository_opens_with_the_licence_block() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new("."));
        assert_eq!(headers(root).map(|_| ()), Ok(()));
    }
}
