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
// -----------------------------------------------------------------------------

use std::path::Path;

use astrot_core::{Error, Image, Result};
use astrot_stats::imstats::STATS_BASIC;
use serde_json::{Value, json};

use super::no_args;
use super::statistics::image_statistics;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

fn exec_dumpheader(e: &mut Engine, _: &Value) -> Result<Outcome> {
    // process_dumpheader: `gfit.header`, the records of the file as last loaded or saved.
    e.image()?;
    let Some(header) = e.fits_header.as_deref().filter(|h| !h.is_empty()) else {
        return Ok(Outcome::msg("Currently loaded image has no FITS header"));
    };
    let mut out = Outcome::msg("=FITS header for currently loaded image=");
    out.messages.extend(header.split('\n').map(String::from));
    Ok(out)
}

fn exec_info(e: &mut Engine, _: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (lo, hi) = img.min_max().unwrap_or((f32::NAN, f32::NAN));
    let fmt = img.meta.source_format.map(|f| format!("{f:?}")).unwrap_or_else(|| "?".into());
    let mut out = Outcome::msg(format!(
        "{}x{} pixels, {} channel(s), source {fmt}, range [{lo:.6}, {hi:.6}], {} header cards, row order {:?}",
        img.width(),
        img.height(),
        img.channels(),
        img.meta.cards.len(),
        img.meta.row_order
    ));
    out.data = Some(json!({ "width": img.width(), "height": img.height(), "channels": img.channels(), "min": lo, "max": hi }));
    Ok(out)
}

// ---- jsonmetadata --------------------------------------------------------------------------

fn parse_jsonmetadata(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let Some(file) = pos.first() else {
        return Err(words::usage_err("jsonmetadata FITS_file [-stats_from_loaded] [-nostats] [-out=]"));
    };
    let mut out = None;
    for a in args.iter().filter(|a| a.starts_with('-')) {
        if let Some(v) = a.strip_prefix("-out=") {
            if !v.is_empty() {
                out = Some(v.to_string());
            }
        } else if a != "-nostats" && a != "-stats_from_loaded" {
            return Err(Error::param("jsonmetadata", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({
        "file": file,
        "out": out,
        "nostats": words::flag(args, "nostats"),
        "stats_from_loaded": words::flag(args, "stats_from_loaded"),
    }))
}

/// The statistics of every channel, as the engine writes them in the JSON: `nb_channels` is three
/// for a CFA image (the four filters are counted as three, as in `compute_all_channels_
/// statistics_single_image` with `STATS_FOR_CFA`), the number of planes otherwise.
fn statistics_json(img: &Image) -> Result<Value> {
    let cfa = img.channels() == 1 && img.meta.get_str("BAYERPAT").is_some_and(|b| !b.trim().is_empty());
    let nplane = if cfa { 3 } else { img.channels() };
    let mut map = serde_json::Map::new();
    for layer in 0..nplane {
        let super_layer = if cfa { -(layer as i32) - 1 } else { layer as i32 };
        let (st, _) = image_statistics(img, super_layer, None, STATS_BASIC)?;
        let Some(s) = st else {
            continue;
        };
        map.insert(
            format!("channel{layer}"),
            json!({
                "mean": s.mean,
                "median": s.median,
                "sigma": s.sigma,
                "noise": s.bgnoise,
                "min": s.min,
                "max": s.max,
                // yyjson_mut_real: the counts are written as reals (`76800.0`).
                "total_pix_count": s.total as f64,
                "good_pix_count": s.ngoodpix as f64,
            }),
        );
    }
    Ok(Value::Object(map))
}

/// The member order of the documents of `jsonmetadata`: the engine adds the members in this order
/// (serde_json sorts the keys of its maps).
const JSON_ORDER: [&str; 12] =
    ["headers", "statistics", "key", "value", "mean", "median", "sigma", "noise", "min", "max", "total_pix_count", "good_pix_count"];

/// The pretty form of yyjson: four-space indentation, `key: value`, empty containers as `[]`/`{}`.
fn yyjson_pretty(v: &Value) -> String {
    fn rank(k: &str) -> usize {
        JSON_ORDER.iter().position(|x| *x == k).unwrap_or(JSON_ORDER.len())
    }
    fn write(v: &Value, depth: usize, out: &mut String) {
        let pad = |d: usize| "    ".repeat(d);
        match v {
            Value::Array(a) if !a.is_empty() => {
                out.push_str("[\n");
                for (i, x) in a.iter().enumerate() {
                    out.push_str(&pad(depth + 1));
                    write(x, depth + 1, out);
                    out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(depth));
                out.push(']');
            }
            Value::Object(m) if !m.is_empty() => {
                let mut keys: Vec<&String> = m.keys().collect();
                keys.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
                out.push_str("{\n");
                for (i, k) in keys.iter().enumerate() {
                    out.push_str(&pad(depth + 1));
                    out.push_str(&Value::String((*k).clone()).to_string());
                    out.push_str(": ");
                    write(&m[k.as_str()], depth + 1, out);
                    out.push_str(if i + 1 < keys.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(depth));
                out.push('}');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    let mut out = String::new();
    write(v, 0, &mut out);
    out
}

fn exec_jsonmetadata(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let file = p.get("file").and_then(Value::as_str).unwrap_or_default();
    let path = e.image_path(file);
    let cards = match astrot_io::detect(&path) {
        Some(astrot_io::FileFormat::Fits) => astrot_fits::read_header_cards(&path)?,
        _ => Vec::new(),
    };
    // a plain FITS as its header says it; the others, and an image in an extension, by their cards
    let plain = cards.iter().any(|c| c.key == "NAXIS" && c.value.as_i64() > Some(0)) && cards.iter().all(|c| c.key != "XTENSION");
    let keyvals = if plain && !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("fz")) {
        astrot_fits::read_header_keyvals(&path)?
    } else {
        let cards = if cards.is_empty() { astrot_io::read_header(&path)?.0.cards } else { cards };
        astrot_fits::cards_keyvals(&cards)
    };
    let headers: Vec<Value> = keyvals.into_iter().map(|(key, value)| json!({ "key": key, "value": value })).collect();

    let mut out = Outcome::default();
    let statistics = if !p.get("nostats").and_then(Value::as_bool).unwrap_or(false) {
        let from_loaded = p.get("stats_from_loaded").and_then(Value::as_bool).unwrap_or(false);
        if from_loaded && e.image().is_ok() {
            let img = e.image()?.clone();
            Some(statistics_json(&img)?)
        } else {
            if from_loaded {
                out.messages.push(format!("No image appears to be loaded, reloading from '{file}'"));
            }
            let img = astrot_io::load(&path)?;
            Some(statistics_json(&img)?)
        }
    } else {
        None
    };

    let mut doc = serde_json::Map::new();
    doc.insert("headers".into(), Value::Array(headers));
    if let Some(s) = statistics {
        doc.insert("statistics".into(), s);
    }
    // the engine `replace_ext(input_filename, ".json")`: the name of the input with a json suffix.
    let out_name = match p.get("out").and_then(Value::as_str) {
        Some(o) => o.to_string(),
        None => {
            let stem = astrot_core::paths::image_stem(Path::new(file)).unwrap_or_else(|| file.to_string());
            format!("{stem}.json")
        }
    };
    let out_path = e.resolve(&out_name);
    // YYJSON_WRITE_PRETTY: four spaces, the members in the order they were added, no final
    // newline.
    let text = yyjson_pretty(&Value::Object(doc));
    astrot_core::atomic::save(&out_path, text).map_err(|err| Error::io(&out_path, err))?;
    out.messages.push(format!("Save metadata to the JSON file '{out_name}'"));
    Ok(out)
}

fn exec_history(e: &mut Engine, _: &Value) -> Result<Outcome> {
    let mut out = Outcome::default();
    for (i, h) in e.history.iter().enumerate() {
        out.messages.push(format!("{:>3}  {} {}", i + 1, h.command, h.params));
    }
    Ok(out)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, aliases, usage, summary, origins, parse, exec| CommandSpec {
        name,
        aliases,
        usage,
        summary,
        origins,
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        s("dumpheader", &[], "dumpheader", "Print the FITS header", &[Engine, Application], no_args, exec_dumpheader),
        CommandSpec {
            needs_image: false,
            ..s(
                "jsonmetadata",
                &[],
                "jsonmetadata FITS_file [-stats_from_loaded] [-nostats] [-out=]",
                "Write the header, and the statistics of the channels, as a JSON file",
                &[Engine],
                parse_jsonmetadata,
                exec_jsonmetadata,
            )
        },
        s("info", &["imageinfo"], "info", "Image geometry and range", &[Native], no_args, exec_info),
        CommandSpec {
            needs_image: false,
            ..s("history", &[], "history", "Commands applied to the current image", &[Application, Toolkit], no_args, exec_history)
        },
    ]
}
