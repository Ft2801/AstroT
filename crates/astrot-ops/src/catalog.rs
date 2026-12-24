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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::path::Path;

/// What a record describes. The file it comes from decides the kind, as the engine does for the
/// annotation catalogue (`catalog_load_from_file`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Object,
    Star,
    ConstellationLine,
    ConstellationName,
    Galaxy,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Object => "object",
            Kind::Star => "star",
            Kind::ConstellationLine => "constellation-line",
            Kind::ConstellationName => "constellation-name",
            Kind::Galaxy => "galaxy",
        }
    }
}

/// One catalogue record, the `cat_item` of the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub alias: String,
    pub ra: f64,
    pub dec: f64,
    pub diameter_arcmin: Option<f64>,
    pub mag: Option<f64>,
    pub kind: Kind,
    pub pm: Option<(f64, f64)>,
}

/// The 109 Caldwell objects, in the format of the other lists: the list is part of the program.
pub const CALDWELL: &str = include_str!("caldwell.csv");
const CALDWELL_FILE: &str = "caldwell.csv";

/// The bundled lists, by the names `conesearch` and `catsearch` read them.
pub const NAMES: &[&str] =
    &["messier", "ngc", "ic", "ldn", "sh2", "stars", "constellations", "constellationsnames", "caldwell", "celestial"];

/// File of a bundled list inside the data folder.
pub fn file_of(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "messier" | "m" => Some("messier.csv"),
        "caldwell" => Some(CALDWELL_FILE),
        "ngc" => Some("ngc.csv"),
        "ic" => Some("ic.csv"),
        "ldn" => Some("ldn.csv"),
        "sh2" => Some("sh2.csv"),
        "stars" => Some("stars.csv"),
        "constellations" => Some("constellations.csv"),
        "constellationsnames" => Some("constellationsnames.csv"),
        "celestial" => Some("celestial/celestial_catalog.csv"),
        _ => None,
    }
}

fn kind_of_file(file: &str) -> Kind {
    let base = file.rsplit('/').next().unwrap_or(file);
    match base {
        "stars.csv" => Kind::Star,
        "constellations.csv" => Kind::ConstellationLine,
        "constellationsnames.csv" => Kind::ConstellationName,
        _ => Kind::Object,
    }
}

/// A decimal degree value; the bundled files hold degrees, and a value written as `12:34:56.7`
/// is read the way the engine reads it (hours for the right ascension, degrees for the declination).
fn parse_angle(text: &str, hours: bool) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(v) = text.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    let parts: Vec<f64> = text.split(':').filter_map(|p| p.parse::<f64>().ok()).collect();
    let (d, m, s) = match parts.as_slice() {
        [d, m, s] => (*d, *m, *s),
        [d, m] => (*d, *m, 0.0),
        _ => return None,
    };
    if !(d.is_finite() && m.is_finite() && s.is_finite()) {
        return None;
    }
    let sign = if d < 0.0 { -1.0 } else { 1.0 };
    let value = d.abs() + m / 60.0 + s / 3600.0;
    Some(sign * value * if hours { 15.0 } else { 1.0 })
}

fn parse_number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Split a CSV line, honouring quoted fields (the object list has commas inside the
/// alternate names) and doubled quotes.
fn split_csv(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut quoted = false;
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                if quoted && i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                    i += 2;
                    continue;
                }
                quoted = !quoted;
            }
            b',' if !quoted => {
                out.push(line[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(line[start..].trim());
    out
}

/// Read one comma separated catalogue. The first line names the columns; a hash starts a
/// comment; a line whose count differs from the header is refused, as in the engine, so a broken file
/// is reported instead of being half read.
pub fn parse_csv(text: &str, file: &str) -> Result<Vec<Entry>, String> {
    let default_kind = kind_of_file(file);
    let mut header: Option<Vec<String>> = None;
    let column = |cols: &[String], name: &str| cols.iter().position(|c| c == name);
    let mut out = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if number == 0 {
            let first = line.trim_start_matches('\u{feff}').trim();
            if first.is_empty() || first.starts_with('#') {
                continue;
            }
        }
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let fields = split_csv(line);
        let Some(cols) = header.as_ref() else {
            let parsed: Vec<String> =
                fields.iter().map(|f| f.trim_start_matches('\u{feff}').trim_matches('"').to_ascii_lowercase()).collect();
            if parsed.is_empty() || !parsed.iter().any(|c| c == "ra") || !parsed.iter().any(|c| c == "dec") {
                return Err(format!("{file}: the header does not name ra and dec"));
            }
            header = Some(parsed);
            continue;
        };
        if fields.len() != cols.len() {
            return Err(format!("{file}: line {} has {} fields, the header has {}", number + 1, fields.len(), cols.len()));
        }
        let value = |i: Option<usize>| i.and_then(|k| fields.get(k)).map(|v| v.trim_matches('"').trim()).filter(|v| !v.is_empty());
        let Some(ra) = value(column(cols, "ra")).and_then(|v| parse_angle(v, true)) else { continue };
        let Some(dec) = value(column(cols, "dec")).and_then(|v| parse_angle(v, false)) else { continue };
        let name = value(column(cols, "name")).unwrap_or("object").to_string();
        if name.trim().is_empty() {
            continue;
        }
        let kind = match value(column(cols, "type")) {
            Some(t) if default_kind == Kind::Object => match t.to_ascii_lowercase().as_str() {
                "star" => Kind::Star,
                "galaxy" => Kind::Galaxy,
                _ => Kind::Object,
            },
            _ => default_kind,
        };
        let pm = match (value(column(cols, "pmra")).and_then(parse_number), value(column(cols, "pmdec")).and_then(parse_number)) {
            (Some(ra), Some(dec)) => Some((ra, dec)),
            _ => None,
        };
        out.push(Entry {
            name,
            alias: value(column(cols, "alias")).unwrap_or_default().to_string(),
            ra,
            dec,
            diameter_arcmin: value(column(cols, "diameter")).and_then(parse_number),
            mag: value(column(cols, "mag")).and_then(parse_number),
            kind,
            pm,
        });
    }
    Ok(out)
}

/// The object list carries its own header (`Name,RA,Dec,Alt Name,Type,Magnitude,Info,Catalog`).
pub fn parse_celestial_catalog(text: &str) -> Result<Vec<Entry>, String> {
    let mut header: Option<Vec<String>> = None;
    let mut out = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let fields = split_csv(line);
        let Some(cols) = header.as_ref() else {
            let parsed: Vec<String> =
                fields.iter().map(|f| f.trim_start_matches('\u{feff}').trim_matches('"').to_ascii_lowercase()).collect();
            if !parsed.iter().any(|c| c == "ra") || !parsed.iter().any(|c| c == "dec") {
                return Err(format!("celestial/celestial_catalog.csv: line {} does not start with a catalogue header", number + 1));
            }
            header = Some(parsed);
            continue;
        };
        if fields.len() != cols.len() {
            return Err(format!(
                "celestial/celestial_catalog.csv: line {} has {} fields, the header has {}",
                number + 1,
                fields.len(),
                cols.len()
            ));
        }
        let at = |name: &str| cols.iter().position(|c| c == name);
        let value = |i: Option<usize>| i.and_then(|k| fields.get(k)).map(|v| v.trim_matches('"').trim()).filter(|v| !v.is_empty());
        let Some(ra) = value(at("ra")).and_then(|v| parse_angle(v, false)) else { continue };
        let Some(dec) = value(at("dec")).and_then(|v| parse_angle(v, false)) else { continue };
        let Some(name) = value(at("name")) else { continue };
        let kind = match value(at("type")).unwrap_or_default().to_ascii_lowercase().as_str() {
            "star" | "double star" | "variable star" => Kind::Star,
            "galaxy" | "spiral galaxy" | "elliptical galaxy" | "irregular galaxy" => Kind::Galaxy,
            _ => Kind::Object,
        };
        out.push(Entry {
            name: name.to_string(),
            alias: value(at("alt name")).unwrap_or_default().to_string(),
            ra,
            dec,
            diameter_arcmin: None,
            mag: value(at("magnitude")).and_then(parse_number),
            kind,
            pm: None,
        });
    }
    Ok(out)
}

/// Load one bundled list from `dir`, which is the data folder that holds `messier.csv`.
pub fn load(name: &str, dir: &Path) -> Result<Vec<Entry>, String> {
    let file = file_of(name).ok_or_else(|| format!("unknown catalogue {name}, it is one of {}", NAMES.join(", ")))?;
    if file == CALDWELL_FILE {
        return parse_csv(CALDWELL, file);
    }
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    if file.ends_with("celestial_catalog.csv") { parse_celestial_catalog(&text) } else { parse_csv(&text, file) }
}

/// The designation without spaces, dashes and underscores, upper case: `NGC 7000`, `ngc7000`
/// and `NGC-7000` are the same object.
pub fn normalize(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | '\t')).flat_map(char::to_uppercase).collect()
}

/// First entry whose name or one of whose aliases matches `query`.
pub fn find<'a>(entries: &'a [Entry], query: &str) -> Option<&'a Entry> {
    let needle = normalize(query);
    if needle.is_empty() {
        return None;
    }
    entries
        .iter()
        .find(|e| normalize(&e.name) == needle)
        .or_else(|| entries.iter().find(|e| e.alias.split('/').any(|a| normalize(a) == needle)))
}

/// The name a search reports to the user: the first common name of the alias column when the
/// record carries one ("Vega" rather than the designation "alf Lyr"), the catalogue name otherwise.
pub fn display_name(entry: &Entry) -> &str {
    entry.alias.split('/').next().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&entry.name)
}

/// Angular distance in degrees, haversine on the sphere.
pub fn separation(ra1: f64, dec1: f64, ra2: f64, dec2: f64) -> f64 {
    let (a1, d1, a2, d2) = (ra1.to_radians(), dec1.to_radians(), ra2.to_radians(), dec2.to_radians());
    let (sd, sa) = (((d2 - d1) / 2.0).sin(), ((a2 - a1) / 2.0).sin());
    let h = sd * sd + d1.cos() * d2.cos() * sa * sa;
    2.0 * h.clamp(0.0, 1.0).sqrt().asin().to_degrees()
}

/// Entries within `radius_deg` of a sky position, nearest first. A line of a constellation is
/// not an object and is skipped.
pub fn cone_search(entries: &[Entry], ra: f64, dec: f64, radius_deg: f64) -> Vec<(f64, Entry)> {
    let mut out: Vec<(f64, Entry)> = entries
        .iter()
        .filter(|e| e.kind != Kind::ConstellationLine)
        .map(|e| (separation(ra, dec, e.ra, e.dec), e.clone()))
        .filter(|(d, _)| *d <= radius_deg)
        .collect();
    crate::parx::sort_stable(&mut out[..], |a, b| a.0.total_cmp(&b.0));
    out
}

/// CSV of the given records, with the provenance column the command writes.
pub fn to_csv(rows: &[(String, Entry)]) -> String {
    let mut out = String::from("catalogue,name,alias,ra,dec,diameter,mag,kind\n");
    for (catalogue, e) in rows {
        let clean = |s: &str| s.replace(',', " ");
        out.push_str(&format!(
            "{},{},{},{:.6},{:.6},{},{},{}\n",
            clean(catalogue),
            clean(&e.name),
            clean(&e.alias),
            e.ra,
            e.dec,
            e.diameter_arcmin.map(|v| format!("{v:.3}")).unwrap_or_default(),
            e.mag.map(|v| format!("{v:.3}")).unwrap_or_default(),
            e.kind.as_str()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Caldwell objects are numbered from north to south: 109 of them, each found by its
    /// number, by its NGC name and by its common name.
    #[test]
    fn the_caldwell_list_is_whole() {
        let list = load("caldwell", Path::new("")).expect("the list is part of the program");
        assert_eq!(list.len(), 109);
        for (i, pair) in list.windows(2).enumerate() {
            assert_eq!(pair[0].name, format!("C{}", i + 1));
            assert!(pair[1].dec < pair[0].dec + 0.8, "{} after {}", pair[1].name, pair[0].name);
        }
        for query in ["C20", "NGC 7000", "north america nebula"] {
            assert_eq!(find(&list, query).map(|e| e.name.as_str()), Some("C20"), "{query}");
        }
    }

    fn data_dir() -> std::path::PathBuf {
        std::env::var_os("ASTROT_DATA_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
    }

    #[test]
    fn messier_catalogue_loads_and_answers_by_designation_and_alias() {
        let m = load("messier", &data_dir()).expect("the bundled messier catalogue");
        assert!(m.len() >= 100, "{} records", m.len());
        let m42 = find(&m, "M 42").expect("M42");
        assert_eq!(m42.name, "M42");
        assert!((m42.ra - 83.81817).abs() < 1e-6, "{}", m42.ra);
        assert!((m42.dec + 5.390222).abs() < 1e-6, "{}", m42.dec);
        assert!(find(&m, "Orion Nebula").is_some(), "the alias list is searched");
    }

    #[test]
    fn designations_are_compared_without_spaces_or_dashes() {
        let ngc = load("ngc", &data_dir()).expect("the bundled ngc catalogue");
        assert!(find(&ngc, "ngc-7000").is_some());
        assert!(find(&ngc, "NGC7000").is_some());
        let sh2 = load("sh2", &data_dir()).expect("the bundled sh2 catalogue");
        assert!(find(&sh2, "Sh2 155").is_some());
        assert_eq!(normalize("NGC 7000"), "NGC7000");
    }

    #[test]
    fn cone_search_is_sorted_and_clipped() {
        let m = load("messier", &data_dir()).expect("the bundled messier catalogue");
        let found = cone_search(&m, 83.82208, -5.39111, 6.0);
        assert_eq!(found.first().map(|(_, e)| e.name.as_str()), Some("M42"));
        assert!(found.iter().all(|(d, _)| *d <= 6.0));
        assert!(found.len() >= 2, "the Orion belt is inside six degrees");
    }

    #[test]
    fn celestial_object_list_reads_padded_designations() {
        let cat = load("celestial", &data_dir()).expect("the bundled celestial catalogue");
        assert!(cat.len() > 5000, "{} records", cat.len());
        let m1 = find(&cat, "M1").expect("M1");
        assert_eq!(m1.name, "M      1");
        assert!((m1.ra - 83.625).abs() < 1e-6);
        assert!(find(&cat, "NGC 1952").is_some(), "the alternate name is searched");
    }

    #[test]
    fn constellation_lines_are_loaded_but_not_searched_as_objects() {
        let lines = load("constellations", &data_dir()).expect("the constellation lines");
        assert!(lines.len() > 600, "{} segments", lines.len());
        assert!(lines.iter().all(|e| e.kind == Kind::ConstellationLine));
        let names = load("constellationsnames", &data_dir()).expect("the constellation names");
        assert!(find(&names, "Orion").is_some());
    }

    #[test]
    fn a_broken_file_is_reported_instead_of_half_read() {
        let err = parse_csv("name,ra,dec\nM1,1,2\nM2,3\n", "messier.csv").expect_err("the second line is short");
        assert!(err.contains("line 3"), "{err}");
    }
}
