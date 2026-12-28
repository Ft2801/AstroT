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
//
// This file reproduces the behaviour of NumPy, SciPy and Astropy (hosted at
// https://numpy.org, https://scipy.org, https://www.astropy.org), which are
// licensed under BSD-3-Clause.  Original copyright their respective authors.
// -----------------------------------------------------------------------------

use astrot_core::wcs::{self, Wcs};
use astrot_core::{Error, Image, Result};
use astrot_stats::imstats::STATS_BASIC;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::statistics::image_statistics;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Annotation, Engine, Outcome, Selection};

/// The nine positions of the Aberration Inspector, in the order the reference lays them out: three rows
/// of three panels, from the top of the image to its bottom.
const PANEL_NAMES: [&str; 9] = ["Top-Left", "Top", "Top-Right", "Left", "Center", "Right", "Bottom-Left", "Bottom", "Bottom-Right"];

/// The tag of every panel in the name of the file it is saved to.
const PANEL_TAGS: [&str; 9] = ["tl", "tc", "tr", "ml", "mc", "mr", "bl", "bc", "br"];

/// The share of the shorter side of the image one panel of the Aberration Inspector is wide,
/// and the smallest panel the reference draws.
const PANEL_SHARE: f64 = 0.20;
const PANEL_MIN: i64 = 10;

/// The nine crops of the Aberration Inspector: a square of a fifth of the shorter side of the
/// image, centred on each of the nine positions and kept inside the frame, as
/// `AberrationInspectorDialog::updatePanels` of the reference cuts them.
fn panel_boxes(width: usize, height: usize) -> (usize, Vec<Selection>) {
    let (w, h) = (width as i64, height as i64);
    let size = (PANEL_SHARE * w.min(h) as f64) as i64;
    let size = size.max(PANEL_MIN).max(1) as usize;
    let half = size as i64 / 2;
    let cx = [half, w / 2, w - half];
    let cy = [half, h / 2, h - half];
    let clamp = |v: i64, limit: i64| v.clamp(0, (limit - size as i64).max(0)) as usize;
    let mut panels = Vec::with_capacity(9);
    for y in cy {
        for x in cx {
            let (x0, y0) = (clamp(x - half, w), clamp(y - half, h));
            let (cw, ch) = (size.min(width - x0), size.min(height - y0));
            panels.push(Selection { x: x0, y: y0, w: cw, h: ch });
        }
    }
    (size, panels)
}

/// The pixels of a rectangle of an image, with the metadata of the whole image.
fn crop_image(img: &Image, s: Selection) -> Result<Image> {
    let mut out = Image::new(s.w, s.h, img.channels())?;
    for c in 0..img.channels() {
        let src = img.plane(c).ok_or_else(|| Error::Internal { op: "crop".into(), message: format!("channel {c} is missing") })?;
        let dst = out.plane_mut(c).ok_or_else(|| Error::Internal { op: "crop".into(), message: format!("channel {c} is missing") })?;
        for y in 0..s.h {
            let from = (s.y + y) * img.width() + s.x;
            dst[y * s.w..(y + 1) * s.w].copy_from_slice(&src[from..from + s.w]);
        }
    }
    out.meta = img.meta.clone();
    Ok(out)
}

/// The engine `inspector`, `Aberration Inspector (9-Points)`: the nine crops of the image and
/// what each of them holds.
#[derive(Debug, Serialize, Deserialize)]
struct InspectorParams {
    name: Option<String>,
}

fn parse_inspector(args: &[String]) -> Result<Value> {
    if args.len() > 1 {
        return Err(crate::words::usage_err("inspector [name]"));
    }
    ser(&InspectorParams { name: args.first().cloned() })
}

fn exec_inspector(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: InspectorParams = de(v)?;
    let img = e.image()?;
    let (width, height) = (img.width(), img.height());
    let (size, panels) = panel_boxes(width, height);
    let threads = e.max_threads();
    let mut messages = vec![format!("Inspector: 9 panels of {size}x{size} pixels")];
    let mut found = Vec::new();
    let mut files = Vec::new();
    for (i, sel) in panels.iter().enumerate() {
        let (st, _) = image_statistics(img, 0, Some(*sel), STATS_BASIC, threads)?;
        let st = st.unwrap_or_default();
        let crop = crop_image(img, *sel)?;
        messages.push(format!(
            "{:<12} x={:<5} y={:<5} {:>4}x{:<4} median={:.6} mean={:.6} sigma={:.6}",
            PANEL_NAMES[i], sel.x, sel.y, sel.w, sel.h, st.median, st.mean, st.sigma
        ));
        if let Some(name) = p.name.as_ref() {
            let file = format!("{name}_{}.{}", PANEL_TAGS[i], e.fits_ext);
            let path = e.resolve(&file);
            astrot_fits::write_image(&path, &crop, super::seqproc::data_type_format(&crop))?;
            files.push(file);
        }
        found.push(json!({
            "name": PANEL_NAMES[i],
            "tag": PANEL_TAGS[i],
            "x": sel.x, "y": sel.y, "w": sel.w, "h": sel.h,
            "median": st.median, "mean": st.mean, "sigma": st.sigma,
            "min": st.min, "max": st.max,
        }));
    }
    if !files.is_empty() {
        messages.push(format!("Saved {}", files.join(", ")));
    }
    Ok(Outcome { messages, data: Some(json!({ "crop_size": size, "panels": found, "files": files })) })
}

/// The engine `disto`: the distortion of the astrometric solution of the image, and the ask to draw
/// it over the image.
#[derive(Debug, Serialize, Deserialize)]
struct DistoParams {
    clear: bool,
}

fn parse_disto(args: &[String]) -> Result<Value> {
    match args.len() {
        0 => ser(&DistoParams { clear: false }),
        1 if args[0].eq_ignore_ascii_case("clear") => ser(&DistoParams { clear: true }),
        1 => Err(Error::param("disto", format!("Unknown parameter {}, aborting.", args[0]))),
        _ => Err(crate::words::usage_err("disto [clear]")),
    }
}

/// The points of the grid `disto` measures the distortion on: eleven by eleven over the image.
const GRID: usize = 11;

fn exec_disto(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: DistoParams = de(v)?;
    let img = e.image()?;
    // The engine asks wcslib for the distortion of the solution and draws it; AstroT measures the
    // same thing on the keywords of the image. `process_disto` refuses a solution that carries no
    // `lin.dispre`, that is one without the SIP terms, before it even looks at `clear`.
    let no_disto = || Error::param("disto", "This command only works on plate solved images with distortions included");
    let wcs = Wcs::from_meta(&img.meta).ok_or_else(no_disto)?;
    if !wcs.has_distortion() {
        return Err(no_disto());
    }
    if p.clear {
        e.disto = false;
        return Ok(Outcome { messages: Vec::new(), data: Some(json!({ "show": false })) });
    }
    let (width, height) = (img.width(), img.height());
    let mut grid = Vec::new();
    let mut worst = 0.0f64;
    for gy in 0..GRID {
        for gx in 0..GRID {
            let x = gx as f64 * (width as f64 - 1.0) / (GRID - 1) as f64 + 1.0;
            let y = gy as f64 * (height as f64 - 1.0) / (GRID - 1) as f64 + 1.0;
            let d = wcs.distortion_at([x, y]);
            worst = worst.max(d[0].hypot(d[1]));
            grid.push(json!({ "x": x, "y": y, "dx": d[0], "dy": d[1] }));
        }
    }
    let scale = wcs.pixel_scale();
    let (angle, flip) = wcs.rotation();
    let diagonal = ((width * width + height * height) as f64).sqrt();
    let corners: Vec<Value> = [[1.0, 1.0], [width as f64, 1.0], [width as f64, height as f64], [1.0, height as f64]]
        .iter()
        .map(|p| json!({ "ra": wcs.pixel_to_world(*p).map(|w| w[0]), "dec": wcs.pixel_to_world(*p).map(|w| w[1]) }))
        .collect();
    e.disto = true;
    Ok(Outcome {
        messages: vec![format!(
            "Distortion: {worst:.2} pixels at the most ({:.3} percent of the frame), scale {:.3} x {:.3} arcsec/px, angle {:.2} degrees",
            worst / diagonal * 100.0,
            scale[0],
            scale[1],
            angle
        )],
        data: Some(json!({
            "show": true,
            "max_displacement": worst,
            "percent": worst / diagonal * 100.0,
            "scale": scale,
            "rotation": angle,
            "mirrored": flip,
            "grid": grid,
            "corners": corners,
        })),
    })
}

/// The engine `visu`: the two levels of the display, which is where the image is mapped from and to.
#[derive(Debug, Serialize, Deserialize)]
struct VisuParams {
    low: u16,
    high: u16,
}

fn parse_visu(args: &[String]) -> Result<Value> {
    let pos = crate::words::positionals(args);
    if pos.len() != 2 || args.len() != 2 {
        return Err(Error::param("visu", format!("Values must be positive and less than {}.", u16::MAX)));
    }
    let low = crate::words::uint(pos[0], "low")?;
    let high = crate::words::uint(pos[1], "high")?;
    // The engine takes nothing that is not a level of a sixteen bit image.
    if low > u64::from(u16::MAX) || high > u64::from(u16::MAX) || high < 1 {
        return Err(Error::param("visu", format!("Values must be positive and less than {}.", u16::MAX)));
    }
    ser(&VisuParams { low: low as u16, high: high as u16 })
}

fn exec_visu(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: VisuParams = de(v)?;
    // `visu` moves the sliders of the display and says nothing about it.
    e.visu = Some((p.low, p.high));
    Ok(Outcome { messages: Vec::new(), data: Some(json!({ "low": p.low, "high": p.high })) })
}

/// The engine `show`: the objects of a list, or one pair of coordinates, tagged over the image.
#[derive(Debug, Serialize, Deserialize)]
struct ShowParams {
    clear: bool,
    file: Option<String>,
    name: Option<String>,
    ra: Option<f64>,
    dec: Option<f64>,
    log: bool,
    tag: bool,
    /// What the overlay is built from (`object`, `list` or `clear`). The command line leaves it
    /// unset and the fields themselves decide, as the reference does; the dialog sets it so the
    /// fields it does not use are not taken as an object at the origin.
    #[serde(default)]
    mode: Option<String>,
}

fn parse_show(args: &[String]) -> Result<Value> {
    let mut p = ShowParams { clear: false, file: None, name: None, ra: None, dec: None, log: true, tag: true, mode: None };
    let mut rest: &[String] = args;
    if rest.first().is_some_and(|w| w == "-clear") {
        p.clear = true;
        p.mode = Some("clear".to_string());
        rest = &rest[1..];
        if rest.is_empty() {
            return ser(&p);
        }
    }
    if let Some(file) = rest.first().and_then(|w| w.strip_prefix("-list=")) {
        p.file = Some(file.to_string());
        p.mode = Some("list".to_string());
        for w in &rest[1..] {
            match w.to_ascii_lowercase().as_str() {
                "-nolog" => p.log = false,
                "-notag" => p.tag = false,
                _ => return Err(Error::param("show", format!("Invalid argument {w}, aborting."))),
            }
        }
        return ser(&p);
    }
    // A coordinate starts with a digit, or with a sign followed by one: everything else is the
    // name of the object, which comes first when it is given.
    let starts_coords = |w: &str| {
        let b = w.as_bytes();
        !b.is_empty() && (b[0].is_ascii_digit() || (b.len() > 1 && (b[0] == b'-' || b[0] == b'+') && b[1].is_ascii_digit()))
    };
    if let Some(first) = rest.first() {
        let flags: &[String] = if starts_coords(first) {
            let (ra, dec, used) = if let Some((ra, dec)) = first.split_once(',') {
                (ra, dec, 1)
            } else if rest.len() > 1 {
                (rest[0].as_str(), rest[1].as_str(), 2)
            } else {
                return Err(Error::param("show", "Could not parse target coordinates"));
            };
            let ra = parse_ra(ra).and_then(|r| parse_dec(dec).map(|d| (r, d)));
            let Some((ra, dec)) = ra else {
                return Err(Error::param("show", "Could not parse target coordinates"));
            };
            (p.ra, p.dec) = (Some(ra), Some(dec));
            rest = &rest[used..];
            // The word after the coordinates is the name, when another one follows; the flags
            // are what is left after it.
            let named = rest.first().filter(|w| !w.starts_with('-'));
            p.name = Some(named.cloned().unwrap_or_else(|| "object".to_string()));
            p.mode = Some("object".to_string());
            &rest[usize::from(named.is_some())..]
        } else if rest.len() > 2 {
            p.name = Some(rest[0].clone());
            let Some((ra, dec)) = parse_ra(&rest[1]).and_then(|r| parse_dec(&rest[2]).map(|d| (r, d))) else {
                return Err(Error::param("show", "Could not parse target coordinates"));
            };
            (p.ra, p.dec) = (Some(ra), Some(dec));
            p.mode = Some("object".to_string());
            // Here the name came first, so everything past the coordinates is a flag.
            &rest[3..]
        } else {
            return Err(Error::param("show", format!("Invalid argument {}, aborting.", rest[0])));
        };
        for w in flags {
            match w.to_ascii_lowercase().as_str() {
                "-nolog" => p.log = false,
                "-notag" => p.tag = false,
                _ => return Err(Error::param("show", format!("Invalid argument {w}, aborting."))),
            }
        }
        return ser(&p);
    }
    ser(&p)
}

/// `parse_hms` of the engine: a right ascension as decimal degrees, or as hours, minutes and seconds
/// separated by spaces or by colons.
fn parse_ra(text: &str) -> Option<f64> {
    if let Ok(v) = text.trim().parse::<f64>() {
        return Some(v);
    }
    let parts: Vec<f64> = text
        .split(|c: char| c == ':' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().ok())
        .collect::<Option<Vec<_>>>()?;
    match parts.as_slice() {
        [h, m, s] => Some(h * 15.0 + m * 15.0 / 60.0 + s * 15.0 / 3600.0),
        [h, m] => Some(h * 15.0 + m * 15.0 / 60.0),
        _ => None,
    }
}

/// `parse_dms` of the engine: a declination as decimal degrees, or as degrees, minutes and seconds,
/// the sign of the whole angle being the one of its first field.
fn parse_dec(text: &str) -> Option<f64> {
    let text = text.trim();
    if let Ok(v) = text.parse::<f64>() {
        return Some(v);
    }
    let parts: Vec<f64> = text
        .split(|c: char| c == ':' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().ok())
        .collect::<Option<Vec<_>>>()?;
    let (d, m, s) = match parts.as_slice() {
        [d, m, s] => (*d, *m, *s),
        [d, m] => (*d, *m, 0.0),
        _ => return None,
    };
    // The engine takes the sign of the angle from its first field alone, the minutes and the seconds
    // being added to it or taken away from it.
    Some(if d == 0.0 && !text.starts_with('-') { s / 3600.0 + m / 60.0 + d } else { -(s / 3600.0) - m / 60.0 + d })
}

/// One list of objects: the columns the engine knows of a catalogue file, and the objects they hold.
struct Catalogue {
    has_name: bool,
    has_mag: bool,
    has_kind: bool,
    items: Vec<Annotation>,
}

/// `catalog_load_from_file`: a comma separated file whose first line names its columns,
/// the ones of an engine catalogue (`ra`, `dec`, `mag`, `name`, `type`, `diameter`, `ra1`,
/// `dec1` and the others), the lines that start with a hash being comments.
fn load_catalogue(path: &std::path::Path) -> Result<Catalogue> {
    let text =
        astrot_core::textfile::read_table(path).map_err(|err| Error::param("show", format!("Could not open the catalog ({err})")))?;
    let mut columns: Option<Vec<String>> = None;
    let mut index = (None, None, None, None, None, None, None, None);
    let mut cat = Catalogue { has_name: false, has_mag: false, has_kind: false, items: Vec::new() };
    let basename = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_ascii_lowercase();
    let file_kind = match basename.as_str() {
        "stars.csv" => Some("star"),
        "constellations.csv" => Some("constellation-line"),
        "constellationsnames.csv" => Some("constellation-name"),
        _ => None,
    };
    for line in text.lines() {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let Some(cols) = columns.as_ref() else {
            let parsed: Vec<String> =
                fields.iter().map(|f| f.trim_start_matches('\u{feff}').trim_matches('"').to_ascii_lowercase()).collect();
            let at = |name: &str| parsed.iter().position(|c| c == name);
            index = (at("ra"), at("dec"), at("mag"), at("name"), at("type"), at("diameter"), at("ra1"), at("dec1"));
            if index.0.is_none() || index.1.is_none() {
                return Err(Error::param("show", "Did not find the minimal set of columns necessary for the catalog input, aborting."));
            }
            if index.6.is_some() != index.7.is_some() {
                return Err(Error::param("show", "Catalogue line geometry requires both ra1 and dec1 columns."));
            }
            cat.has_name = index.3.is_some();
            cat.has_mag = index.2.is_some();
            cat.has_kind = index.4.is_some() || file_kind.is_some();
            columns = Some(parsed);
            continue;
        };
        if fields.len() != cols.len() {
            return Err(Error::param("show", format!("Malformed line found {line}")));
        }
        let value = |i: Option<usize>| i.and_then(|k| fields.get(k)).map(|v| v.trim_matches('"').trim()).filter(|v| !v.is_empty());
        let Some(ra) = value(index.0).and_then(parse_ra) else { continue };
        let Some(dec) = value(index.1).and_then(parse_dec) else { continue };
        if ra == 0.0 && dec == 0.0 {
            continue;
        }
        let world_end = match (value(index.6).and_then(parse_ra), value(index.7).and_then(parse_dec)) {
            (Some(ra), Some(dec)) => Some((ra, dec)),
            _ => None,
        };
        let name =
            value(index.3).map(str::to_string).unwrap_or_else(|| if world_end.is_some() { String::new() } else { "object".to_string() });
        cat.items.push(Annotation {
            name,
            ra,
            dec,
            mag: value(index.2).and_then(|v| v.parse().ok()),
            kind: value(index.4).map(str::to_string).or_else(|| file_kind.map(str::to_string)),
            diameter_arcmin: value(index.5).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()),
            world_end,
            end_position: None,
            position: None,
        });
    }
    Ok(cat)
}

fn point_inside_image(point: (f64, f64), width: usize, height: usize) -> bool {
    point.0.is_finite() && point.1.is_finite() && (0.0..width as f64).contains(&point.0) && (0.0..height as f64).contains(&point.1)
}

fn segment_intersects_image(start: (f64, f64), end: (f64, f64), width: usize, height: usize) -> bool {
    if ![start.0, start.1, end.0, end.1].iter().all(|v| v.is_finite()) || width == 0 || height == 0 {
        return false;
    }
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 1.0;
    for (p, q) in [(-dx, start.0), (dx, width as f64 - 1.0 - start.0), (-dy, start.1), (dy, height as f64 - 1.0 - start.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                lo = lo.max(t);
            } else {
                hi = hi.min(t);
            }
            if lo > hi {
                return false;
            }
        }
    }
    true
}

fn circle_intersects_image(center: (f64, f64), radius: f64, width: usize, height: usize) -> bool {
    if ![center.0, center.1, radius].iter().all(|v| v.is_finite()) || radius < 0.0 || width == 0 || height == 0 {
        return false;
    }
    let (x, y) = (center.0.clamp(0.0, width as f64 - 1.0), center.1.clamp(0.0, height as f64 - 1.0));
    let min_distance2 = (center.0 - x).powi(2) + (center.1 - y).powi(2);
    let max_distance2 = [0.0, width as f64 - 1.0]
        .into_iter()
        .flat_map(|corner_x| {
            [0.0, height as f64 - 1.0].into_iter().map(move |corner_y| (center.0 - corner_x).powi(2) + (center.1 - corner_y).powi(2))
        })
        .fold(0.0_f64, f64::max);
    min_distance2 <= radius * radius && radius * radius <= max_distance2
}

fn exec_show(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ShowParams = de(v)?;
    // The dialog says which fields it filled in; the command line sets none and the fields
    // themselves decide. An empty catalogue name is "not given".
    let mode = p.mode.as_deref();
    let file = p.file.as_ref().filter(|f| !f.trim().is_empty() && mode != Some("object") && mode != Some("clear"));
    let name = p.name.clone().filter(|n| !n.trim().is_empty());
    let coordinates = if matches!(mode, Some("list") | Some("clear")) { (None, None) } else { (p.ra, p.dec) };
    let img = e.image()?;
    let (width, height) = (img.width(), img.height());
    let wcs = Wcs::from_meta(&img.meta).ok_or_else(|| Error::param("show", "This command only works on plate solved images"))?;
    if p.clear || mode == Some("clear") {
        e.annotations.clear();
    }
    let mut cat = match file {
        Some(file) => load_catalogue(&e.resolve(file))?,
        None => Catalogue { has_name: name.is_some(), has_mag: false, has_kind: false, items: Vec::new() },
    };
    if let (Some(ra), Some(dec)) = coordinates {
        cat.items.push(Annotation {
            name: name.clone().unwrap_or_else(|| "object".to_string()),
            ra,
            dec,
            mag: None,
            kind: None,
            diameter_arcmin: None,
            world_end: None,
            end_position: None,
            position: None,
        });
    }
    // The engine only keeps the objects the image holds, and gives the tag of each of them the
    // position the front end draws it at.
    let mut messages = Vec::new();
    let mut shown: Vec<Annotation> = Vec::new();
    let log = p.log && cat.has_name;
    let pixel_scale_arcsec = wcs.pixel_scale().into_iter().sum::<f64>() * 0.5;
    for item in cat.items.iter_mut() {
        let Some(pos) = wcs.world_to_pixel(item.ra, item.dec).map(|p| (p[0] - 1.0, p[1] - 1.0)) else { continue };
        let end = item.world_end.and_then(|(ra, dec)| wcs.world_to_pixel(ra, dec).map(|p| (p[0] - 1.0, p[1] - 1.0)));
        item.end_position = end;
        let radius_px = if item.kind.as_deref() == Some("star") {
            Some(6.0)
        } else {
            item.diameter_arcmin
                .filter(|_| pixel_scale_arcsec.is_finite() && pixel_scale_arcsec > 0.0)
                .map(|diameter| diameter * 30.0 / pixel_scale_arcsec)
        };
        let visible = point_inside_image(pos, width, height)
            || end.is_some_and(|end| segment_intersects_image(pos, end, width, height))
            || radius_px.is_some_and(|radius| circle_intersects_image(pos, radius, width, height));
        item.position = visible.then_some(pos);
        if item.position.is_none() {
            continue;
        }
        if log {
            let mut line = item.name.clone();
            if let Some(kind) = item.kind.as_ref() {
                line.push_str(&format!(" ({kind})"));
            }
            line.push_str(&format!(", RA: {}, DEC: {}", wcs::format_ra(item.ra), wcs::format_dec(item.dec)));
            if let Some(mag) = item.mag {
                line.push_str(&format!(" , mag:{mag:3.1}"));
            }
            messages.push(line);
        }
        shown.push(item.clone());
    }
    e.annotations.extend(shown.iter().cloned());
    messages.push(format!("{} objects found in the image (mag limit 0.00) using input catalogue", shown.len()));
    Ok(Outcome {
        messages,
        data: Some(json!({
            "objects": shown,
            "in_image": shown.len(),
            "total": cat.items.len(),
            "log": log,
            "tag": p.tag && cat.has_name,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "inspector",
            aliases: &[],
            usage: "inspector [name]",
            summary: "The nine crops of the CCD inspector and what each of them holds",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_inspector,
            exec: exec_inspector,
            params: &[],
        },
        CommandSpec {
            name: "disto",
            aliases: &[],
            usage: "disto [clear]",
            summary: "The distortion of the astrometric solution of the image",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_disto,
            exec: exec_disto,
            params: &[],
        },
        CommandSpec {
            name: "visu",
            aliases: &[],
            usage: "visu low high",
            summary: "The two levels the image is displayed from and to",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_visu,
            exec: exec_visu,
            params: &[],
        },
        CommandSpec {
            name: "show",
            aliases: &[],
            usage: "show [-clear] [-list=file.csv | name RA Dec] [-nolog] [-notag]",
            summary: "The objects of a catalogue tagged over a plate solved image",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_show,
            exec: exec_show,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::CardValue;

    /// A 200 x 200 monochrome image with a Gaussian star at its centre, and the astrometric
    /// solution `platesolve` would write for it: one arc second per pixel, north up.
    fn solved_image() -> Image {
        let n = 200usize;
        let mut img = Image::new(n, n, 1).expect("the image");
        for (k, v) in img.planes_mut().next().expect("the plane").iter_mut().enumerate() {
            let (x, y) = (k % n, k / n);
            let (dx, dy) = (x as f64 + 0.5 - 100.0, y as f64 + 0.5 - 100.0);
            *v = 0.05 + 0.5 * (-(dx * dx + dy * dy) / (2.0 * 1.6 * 1.6)).exp() as f32;
        }
        for (key, value) in [
            ("CRVAL1", 10.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 100.0),
            ("CRPIX2", 100.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
        ] {
            img.meta.set(key, CardValue::Real(value), "the solution");
        }
        img
    }

    #[test]
    fn the_nine_crops_of_the_inspector() {
        // A fifth of the shorter side: forty pixels, centred on the nine positions and kept
        // inside the frame.
        let (size, panels) = panel_boxes(200, 200);
        assert_eq!(size, 40);
        assert_eq!(panels.len(), 9);
        assert_eq!(panels[0], Selection { x: 0, y: 0, w: 40, h: 40 });
        assert_eq!(panels[4], Selection { x: 80, y: 80, w: 40, h: 40 });
        assert_eq!(panels[8], Selection { x: 160, y: 160, w: 40, h: 40 });
        // An image too small for a fifth of it to be ten pixels wide still gets nine panels.
        let (size, panels) = panel_boxes(32, 32);
        assert_eq!(size, 10);
        assert_eq!(panels[8], Selection { x: 22, y: 22, w: 10, h: 10 });
    }

    #[test]
    fn the_inspector_measures_the_nine_panels() {
        let mut e = crate::Engine::new();
        e.image = Some(solved_image());
        let out = e.exec_line("inspector").expect("the inspector runs");
        let text = out.messages.join("\n");
        assert!(text.starts_with("Inspector: 9 panels of 40x40 pixels"), "{text}");
        assert!(text.contains("Top-Left "), "{text}");
        assert!(text.contains("Bottom-Right"), "{text}");
        let data = out.data.expect("the data");
        assert_eq!(data["crop_size"], 40);
        let panels = data["panels"].as_array().expect("the panels");
        assert_eq!(panels.len(), 9);
        assert_eq!(panels[0]["name"], "Top-Left");
        assert_eq!(panels[8]["tag"], "br");
        // The star of the image sits at its centre, which brightens the panel that holds it.
        assert!(panels[4]["mean"].as_f64().expect("the mean") > panels[0]["mean"].as_f64().expect("the mean"), "{text}");
    }

    #[test]
    fn the_inspector_saves_its_panels() {
        let dir = std::env::temp_dir().join(format!("astrot_inspector_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the directory");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.image = Some(solved_image());
        let out = e.exec_line("inspector panel").expect("the inspector runs");
        let text = out.messages.join("\n");
        assert!(text.contains("Saved panel_tl.fit, panel_tc.fit"), "{text}");
        let saved = astrot_io::load(dir.join("panel_br.fit")).expect("the panel");
        assert_eq!((saved.width(), saved.height()), (40, 40));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_levels_of_the_display() {
        let mut e = crate::Engine::new();
        e.image = Some(solved_image());
        let out = e.exec_line("visu 100 60000").expect("the visu runs");
        assert_eq!(e.visu, Some((100, 60000)), "{:?}", out.messages);
        assert_eq!(out.data.expect("the data")["high"], 60000);
        // The engine takes nothing that is not a level of a sixteen bit image, and nothing at all
        // when either of the two is missing.
        assert!(e.exec_line("visu 100").is_err());
        assert!(e.exec_line("visu 70000 100").is_err());
        assert!(e.exec_line("visu 100 0").is_err());
    }

    #[test]
    fn the_distortion_of_the_solution() {
        // A solution without the SIP terms has no `lin.dispre`, and `process_disto` refuses it
        // with the same words it uses for an image that is not plate solved at all: `clear`
        // included, as the reference tests the distortion before it reads the argument.
        let mut e = crate::Engine::new();
        e.image = Some(solved_image());
        let err = e.exec_line("disto").expect_err("a plain solution has no distortion to show");
        assert!(err.to_string().contains("This command only works on plate solved images with distortions included"), "{err}");
        assert!(e.exec_line("disto clear").is_err());
        assert!(!e.disto);
        let mut img = solved_image();
        img.meta.set("A_2_0", CardValue::Real(1e-5), "sip");
        img.meta.set("B_0_2", CardValue::Real(1e-5), "sip");
        let mut e = crate::Engine::new();
        e.image = Some(img);
        let out = e.exec_line("disto").expect("the disto runs");
        let text = out.messages.join("\n");
        assert!(text.contains("scale 1.000 x 1.000 arcsec/px"), "{text}");
        assert!(e.disto);
        let data = out.data.expect("the data");
        assert_eq!(data["grid"].as_array().expect("the grid").len(), GRID * GRID);
        let out = e.exec_line("disto clear").expect("the disto runs");
        assert_eq!(out.data.expect("the data")["show"], false);
        assert!(!e.disto);
        // A word that is not `clear` is refused, as the engine refuses it.
        assert!(e.exec_line("disto other").is_err());
        assert!(e.exec_line("disto clear now").is_err());
    }

    #[test]
    fn the_distortion_disto_measures() {
        let mut img = solved_image();
        img.meta.set("A_2_0", CardValue::Real(1e-5), "sip");
        img.meta.set("A_0_2", CardValue::Real(1e-5), "sip");
        let mut e = crate::Engine::new();
        e.image = Some(img);
        let out = e.exec_line("disto").expect("the disto runs");
        let text = out.messages.join("\n");
        // The worst shift of the grid is the one of the corners: 1e-5 times the square of the
        // ninety nine pixels that hold between the reference pixel and the corner, twice over.
        assert!(text.contains("Distortion: 0.20 pixels at the most"), "{text}");
        assert!((out.data.expect("the data")["max_displacement"].as_f64().expect("the shift") - 0.196).abs() < 5e-3);
    }

    /// `show`: one pair of coordinates, as the engine takes them, decimal or in hours.
    #[test]
    fn one_object_is_tagged_over_the_image() {
        let mut e = crate::Engine::new();
        e.image = Some(solved_image());
        let out = e.exec_line("show M31 10.0 20.0").expect("the show runs");
        let text = out.messages.join("\n");
        assert!(text.contains("M31, RA: 00 40 00.0, DEC: +20 00 00.0"), "{text}");
        assert!(text.ends_with("1 objects found in the image (mag limit 0.00) using input catalogue"), "{text}");
        assert_eq!(e.annotations.len(), 1);
        assert_eq!(e.annotations[0].name, "M31");
        let (x, y) = e.annotations[0].position.expect("the position");
        assert!((x - 99.0).abs() < 1e-6 && (y - 99.0).abs() < 1e-6, "{x} {y}");
        // The name may come last, the coordinates may be hours, minutes and seconds, and the
        // object may be named on the command line or not.
        let mut e = crate::Engine::new();
        e.image = Some(solved_image());
        let out = e.exec_line("show \"00 40 00\" \"+20 00 00\" Sombrero").expect("the show runs");
        assert!(out.messages.join("\n").contains("Sombrero, RA: 00 40 00.0"), "{:?}", out.messages);
        let mut e = crate::Engine::new();
        e.image = Some(solved_image());
        let out = e.exec_line("show 10.0,20.0").expect("the show runs");
        assert_eq!(e.annotations[0].name, "object");
        assert!(out.messages.iter().any(|m| m.contains("object, RA:")), "{:?}", out.messages);
        // The coordinates must be readable, and an object outside of the image is not tagged.
        let mut e = crate::Engine::new();
        e.image = Some(solved_image());
        assert!(e.exec_line("show M31 abc def").is_err());
        let out = e.exec_line("show -clear").expect("the show runs");
        assert_eq!(e.annotations.len(), 0);
        assert!(out.messages.join("\n").ends_with("0 objects found in the image (mag limit 0.00) using input catalogue"));
    }

    /// `show name RA Dec -nolog -notag`: the flags come after the three words of the object, and
    /// are the words past the coordinates when the name came first.
    #[test]
    fn the_flags_of_a_named_object_are_read() {
        let mut e = crate::Engine::new();
        e.image = Some(solved_image());
        let out = e.exec_line("show M31 10.0 20.0 -nolog").expect("the show runs");
        let text = out.messages.join("\n");
        assert!(!text.contains("M31, RA:"), "{text}");
        assert!(text.ends_with("1 objects found in the image (mag limit 0.00) using input catalogue"), "{text}");
        let data = out.data.expect("the data");
        assert_eq!(data["log"], false);
        assert_eq!(data["tag"], true);
        assert_eq!(data["objects"][0]["name"], "M31");
        let out = e.exec_line("show M31 10.0 20.0 -notag").expect("the show runs");
        let data = out.data.expect("the data");
        assert_eq!(data["log"], true);
        assert_eq!(data["tag"], false);
        assert!(out.messages.join("\n").contains("M31, RA: 00 40 00.0"), "{:?}", out.messages);
        // A word that is neither is refused, in this form as in the others.
        assert!(e.exec_line("show M31 10.0 20.0 -nope").is_err());
    }

    /// `show -list=`: a comma separated file whose first line names its columns.
    #[test]
    fn the_objects_of_a_list_are_tagged() {
        let dir = std::env::temp_dir().join(format!("astrot_show_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the directory");
        let csv = dir.join("objects.csv");
        std::fs::write(
            &csv,
            "# the objects of the field\nname,ra,dec,mag,type\nM31,10.0,20.0,3.4,galaxy\nM32,10.0005,20.0002,8.1,galaxy\nNowhere,50.0,20.0,9.9,star\n",
        )
        .expect("the list");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.image = Some(solved_image());
        let out = e.exec_line("show -list=objects.csv").expect("the show runs");
        let text = out.messages.join("\n");
        assert!(text.contains("M31 (galaxy), RA: 00 40 00.0, DEC: +20 00 00.0 , mag:3.4"), "{text}");
        assert!(text.ends_with("2 objects found in the image (mag limit 0.00) using input catalogue"), "{text}");
        assert_eq!(e.annotations.len(), 2);
        // The one outside of the field is not tagged, and the names are kept for the tag.
        assert!(e.annotations.iter().all(|a| a.name != "Nowhere"));
        assert_eq!(e.annotations[1].kind.as_deref(), Some("galaxy"));
        let data = out.data.expect("the data");
        assert_eq!(data["in_image"], 2);
        assert_eq!(data["total"], 3);
        // A list with no right ascension is refused, as is a ragged one.
        std::fs::write(&csv, "name,dec\nM31,20.0\n").expect("the list");
        assert!(e.exec_line("show -list=objects.csv").is_err());
        std::fs::write(&csv, "name,ra,dec\nM31,10.0\n").expect("the list");
        assert!(e.exec_line("show -list=objects.csv").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalogue_diameters_and_constellation_lines_are_projected_and_clipped() {
        let dir = std::env::temp_dir().join(format!("astrot_show_geometry_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the directory");
        let img = solved_image();
        let wcs = Wcs::from_meta(&img.meta).expect("the test image WCS");
        let (circle_ra, circle_dec) = {
            let p = wcs.pixel_to_world([-9.0, 100.0]).expect("a point just left of the image");
            (p[0], p[1])
        };
        let (line_ra, line_dec) = {
            let p = wcs.pixel_to_world([-10.0, 60.0]).expect("an off-image line start");
            (p[0], p[1])
        };
        let (line_end_ra, line_end_dec) = {
            let p = wcs.pixel_to_world([80.0, 60.0]).expect("an in-image line end");
            (p[0], p[1])
        };
        let (far_ra, far_dec) = {
            let p = wcs.pixel_to_world([-1000.0, 100.0]).expect("a far off-image point");
            (p[0], p[1])
        };
        let csv = dir.join("shapes.csv");
        std::fs::write(
            &csv,
            format!(
                "name,ra,dec,diameter,ra1,dec1\nM31,{circle_ra:.12},{circle_dec:.12},0.6666666667,,\n,{line_ra:.12},{line_dec:.12},,{line_end_ra:.12},{line_end_dec:.12}\nFar,{far_ra:.12},{far_dec:.12},0.6666666667,,\n"
            ),
        )
        .expect("the catalogue");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img);
        let out = e.exec_line("show -list=shapes.csv").expect("the catalogue is projected");
        assert_eq!(e.annotations.len(), 2, "the visible circle and line remain, the distant circle does not");
        assert!(out.messages.last().is_some_and(|m| m.starts_with("2 objects found")));
        let circle = &e.annotations[0];
        assert_eq!(circle.name, "M31");
        assert!((circle.position.expect("the overlapping circle").0 + 10.0).abs() < 1e-4);
        assert!((circle.diameter_arcmin.expect("catalogue diameter") - 2.0 / 3.0).abs() < 1e-8);
        let line = &e.annotations[1];
        assert!(line.name.is_empty(), "unlabelled constellation lines do not acquire a fake `object` label");
        let start = line.position.expect("the crossing line start");
        let end = line.end_position.expect("the projected second endpoint");
        assert!(start.0 < 0.0 && end.0 > 0.0, "line crosses the image: {start:?} to {end:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
