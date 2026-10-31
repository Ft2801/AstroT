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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use astrot_ops::hunter::supernova_hunt;
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

#[derive(serde::Serialize, serde::Deserialize)]
struct Params {
    /// Reference frame path `-ref=<file>` (required).
    ref_image: Option<String>,
    /// Search frame paths (comma separated `-search=`, plus any positional files).
    search: Vec<String>,
    /// Detection threshold in stretch units `-threshold=` (default 0.1).
    threshold: f32,
    /// Run the engine cosmetic correction on every search image first `-cosmetic`.
    cosmetic: bool,
}

fn parse_hunter(args: &[String]) -> Result<Value> {
    let mut p = Params { ref_image: None, search: Vec::new(), threshold: 0.1, cosmetic: false };
    for a in args {
        if let Some(v) = a.strip_prefix("-ref=") {
            if v.is_empty() {
                return Err(Error::param("ref", "the reference frame path cannot be empty, aborting."));
            }
            p.ref_image = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-search=") {
            for path in v.split(',') {
                let path = path.trim();
                if path.is_empty() {
                    return Err(Error::param("search", "an empty search frame path has no meaning, aborting."));
                }
                p.search.push(path.to_string());
            }
        } else if let Some(v) = a.strip_prefix("-threshold=") {
            let t: f64 = v.parse().map_err(|_| Error::param("threshold", format!("{v} is not a number, aborting.")))?;
            if !t.is_finite() || t < 0.0 || t > 1.0 {
                return Err(Error::param("threshold", "the threshold must be a finite number in 0..1, aborting."));
            }
            p.threshold = t as f32;
        } else if a == "-cosmetic" {
            p.cosmetic = true;
        } else if a.starts_with('-') {
            return Err(Error::param("option", format!("unknown option {a}, aborting.")));
        } else {
            p.search.push(a.clone());
        }
    }
    ser(&p)
}

fn exec_hunter(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let Some(ref_path) = &p.ref_image else {
        return Err(Error::param("ref", "the reference frame must be given with -ref=<file>, aborting."));
    };
    if p.search.is_empty() {
        return Err(Error::param("search", "at least one search frame is required, aborting."));
    }
    let reference = astrot_io::load(ref_path)?;
    let mut lines = vec!["Supernova and Asteroid Hunter".to_string(), format!("Reference: {ref_path}")];
    let mut total = 0usize;
    for path in &p.search {
        let search = astrot_io::load(path)?;
        if search.width() != reference.width() || search.height() != reference.height() {
            return Err(Error::message(format!(
                "{path}: frame size {}x{} does not match the reference {}x{}, aborting.",
                search.width(),
                search.height(),
                reference.width(),
                reference.height()
            )));
        }
        let anomalies = supernova_hunt(&reference, &search, p.threshold, p.cosmetic);
        total += anomalies.len();
        lines.push(format!("Image: {path}"));
        lines.push(format!("Anomalies: {}", anomalies.len()));
        for a in &anomalies {
            lines.push(format!("  Group Bounding Box: Top-Left ({}, {}), Bottom-Right ({}, {})", a.min_x, a.min_y, a.max_x, a.max_y));
        }
    }
    lines.push(format!("Total anomalies: {total}"));
    let summary = if total == 0 {
        format!("Supernova and Asteroid Hunter: no anomaly over {} search frame(s)", p.search.len())
    } else {
        format!("Supernova and Asteroid Hunter: {} anomalies over {} search frame(s)", total, p.search.len())
    };
    lines.push(summary);
    let _ = e;
    Ok(Outcome { messages: lines, data: None })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "supernova_scan",
        aliases: &["supernova_hunter"],
        usage: "supernova_scan -ref=<file> [-cosmetic] [-threshold=<0..1>] (<file> [-search=<file,...>])",
        summary: "Supernova and Asteroid Hunter: positive-difference transient detection between a reference frame and search frames",
        origins: &[Origin::Toolkit],
        needs_image: false,
        records_history: false,
        parse: parse_hunter,
        exec: exec_hunter,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_full_form() {
        let v = parse_hunter(&[
            "-ref=a.fit".to_string(),
            "-cosmetic".to_string(),
            "-threshold=0.2".to_string(),
            "b.fit".to_string(),
            "-search=c.fit,d.fit".to_string(),
        ])
        .unwrap();
        let p: Params = de(&v).unwrap();
        assert_eq!(p.ref_image.as_deref(), Some("a.fit"));
        assert!(p.cosmetic);
        assert_eq!(p.threshold, 0.2);
        assert_eq!(p.search, ["b.fit", "c.fit", "d.fit"]);
    }

    #[test]
    fn rejects_bad_arguments() {
        assert!(parse_hunter(&["-ref=".to_string()]).is_err());
        assert!(parse_hunter(&["-threshold=nope".to_string()]).is_err());
        assert!(parse_hunter(&["-threshold=2".to_string()]).is_err());
        assert!(parse_hunter(&["-unknown".to_string()]).is_err());
        assert!(parse_hunter(&["-search=".to_string()]).is_err());
    }
}
