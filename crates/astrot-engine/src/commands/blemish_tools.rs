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
//
// The banding reduction follows CanonBandingReduction.js v0.9.1, Copyright (C)
// 2009-2013 Georg Viehoever, GPL-3.0, as the reference describes it.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use astrot_ops::blemish::{BandingAxis, BandingOptions, LineDefect, reduce_banding_plane, remove_line_defect_plane};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

fn pair(v: &str, key: &str, cmd: &str) -> Result<(f64, f64)> {
    let (a, b) = v.split_once(',').ok_or_else(|| Error::param(cmd, format!("-{key} takes two numbers separated by a comma")))?;
    let x = a.trim().parse::<f64>().map_err(|_| Error::param(cmd, format!("Bad first number in -{key}")))?;
    let y = b.trim().parse::<f64>().map_err(|_| Error::param(cmd, format!("Bad second number in -{key}")))?;
    Ok((x, y))
}

fn channels(list: &str, total: usize, cmd: &str) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    for part in list.split(',') {
        let n: usize = part.trim().parse().map_err(|_| Error::param(cmd, format!("Bad channel {part}")))?;
        if n == 0 || n > total {
            return Err(Error::param(cmd, format!("Channel {n} does not exist in a frame of {total} channel(s)")));
        }
        if !out.contains(&(n - 1)) {
            out.push(n - 1);
        }
    }
    Ok(out)
}

fn check_keys(cmd: &str, args: &[String], allowed: &[&str]) -> Result<()> {
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            let bare = key.split('/').next().unwrap_or(key);
            if !allowed.contains(&bare) {
                return Err(Error::param(cmd, format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Banding
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BandingParams {
    amount: f64,
    protect: bool,
    sigma: f64,
    axis: String,
    channels: String,
}

fn parse_banding(args: &[String]) -> Result<Value> {
    check_keys("banding_reduction", args, &["amount", "protect", "noprotect", "sigma", "axis", "channels"])?;
    let mut p = BandingParams { amount: 1.0, protect: true, sigma: 3.0, axis: "h".into(), channels: String::new() };
    if let Some(v) = words::opt(args, "amount") {
        p.amount = words::num(v, "amount")?;
    }
    if let Some(v) = words::opt(args, "sigma") {
        p.sigma = words::num(v, "sigma")?;
    }
    if let Some(v) = words::opt(args, "axis") {
        p.axis = v.to_string();
    }
    if let Some(v) = words::opt(args, "channels") {
        p.channels = v.to_string();
    }
    if words::flag(args, "protect") {
        p.protect = true;
    }
    if words::flag(args, "noprotect") {
        p.protect = false;
    }
    if !(0.0..=4.0).contains(&p.amount) {
        return Err(Error::param("banding_reduction", "-amount runs from 0 to 4"));
    }
    if p.sigma < 0.0 || !p.sigma.is_finite() {
        return Err(Error::param("banding_reduction", "-sigma must not be negative"));
    }
    let axis = p.axis.to_ascii_lowercase();
    if !(axis.starts_with('h') || axis.starts_with('v') || axis.starts_with('r') || axis.starts_with('c')) {
        return Err(Error::param("banding_reduction", "-axis is h (rows) or v (columns)"));
    }
    ser(&p)
}

fn exec_banding(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: BandingParams = de(v)?;
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let total = img.channels();
    let sel = if p.channels.is_empty() { (0..total).collect::<Vec<_>>() } else { channels(&p.channels, total, "banding_reduction")? };
    let axis = if p.axis.to_ascii_lowercase().starts_with('h') || p.axis.to_ascii_lowercase().starts_with('r') {
        BandingAxis::Horizontal
    } else {
        BandingAxis::Vertical
    };
    let opt = BandingOptions { amount: p.amount, protect_highlights: p.protect, sigma: p.sigma, axis };
    for c in sel.iter().copied() {
        if let Some(plane) = img.plane_mut(c) {
            reduce_banding_plane(plane, w, h, &opt);
        }
    }
    Ok(Outcome {
        messages: vec![format!(
            "Banding reduced on {} channel(s), amount {:.2}, {}",
            sel.len(),
            p.amount,
            if axis == BandingAxis::Horizontal { "rows" } else { "columns" }
        )],
        data: Some(json!({ "channels": crate::parx::map_collect(&sel[..], |c| c + 1), "amount": p.amount, "axis": p.axis })),
    })
}

// ---------------------------------------------------------------------------------------
// Linear defect
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LineParams {
    p0: String,
    p1: String,
    mid: String,
    thickness: f64,
    feather: f64,
    opacity: f64,
    full: bool,
    channels: String,
}

fn parse_line(args: &[String]) -> Result<Value> {
    check_keys("linear_defect", args, &["p0", "p1", "mid", "thickness", "feather", "opacity", "full", "channels"])?;
    let mut p = LineParams {
        p0: String::new(),
        p1: String::new(),
        mid: String::new(),
        thickness: 6.0,
        feather: 0.5,
        opacity: 1.0,
        full: false,
        channels: String::new(),
    };
    p.p0 = words::opt(args, "p0").unwrap_or("").to_string();
    p.p1 = words::opt(args, "p1").unwrap_or("").to_string();
    if p.p0.is_empty() || p.p1.is_empty() {
        return Err(Error::param("linear_defect", "The two ends of the defect are required: -p0=x,y -p1=x,y"));
    }
    let _ = pair(&p.p0, "p0", "linear_defect")?;
    let _ = pair(&p.p1, "p1", "linear_defect")?;
    if let Some(v) = words::opt(args, "mid") {
        let _ = pair(v, "mid", "linear_defect")?;
        p.mid = v.to_string();
    }
    if let Some(v) = words::opt(args, "thickness") {
        p.thickness = words::num(v, "thickness")?;
    }
    if let Some(v) = words::opt(args, "feather") {
        p.feather = words::num(v, "feather")?;
    }
    if let Some(v) = words::opt(args, "opacity") {
        p.opacity = words::num(v, "opacity")?;
    }
    if let Some(v) = words::opt(args, "channels") {
        p.channels = v.to_string();
    }
    p.full = words::flag(args, "full");
    if p.thickness < 1.0 {
        return Err(Error::param("linear_defect", "-thickness is at least one pixel"));
    }
    if !(0.0..=1.0).contains(&p.feather) {
        return Err(Error::param("linear_defect", "-feather runs from 0 to 1"));
    }
    if !(0.0..=1.0).contains(&p.opacity) {
        return Err(Error::param("linear_defect", "-opacity runs from 0 to 1"));
    }
    ser(&p)
}

fn exec_line(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: LineParams = de(v)?;
    let (x0, y0) = pair(&p.p0, "p0", "linear_defect")?;
    let (x1, y1) = pair(&p.p1, "p1", "linear_defect")?;
    let mid = if p.mid.is_empty() { None } else { Some(pair(&p.mid, "mid", "linear_defect")?) };
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let total = img.channels();
    let sel = if p.channels.is_empty() { (0..total).collect::<Vec<_>>() } else { channels(&p.channels, total, "linear_defect")? };
    let line =
        LineDefect { p0: (x0, y0), p1: (x1, y1), mid, thickness: p.thickness, feather: p.feather, opacity: p.opacity, full_line: p.full };
    let mut touched = 0;
    for c in sel.iter().copied() {
        if let Some(plane) = img.plane_mut(c) {
            touched = touched.max(remove_line_defect_plane(plane, w, h, &line));
        }
    }
    Ok(Outcome {
        messages: vec![format!("Linear defect healed on {} channel(s), {touched} pixel(s)", sel.len())],
        data: Some(json!({ "channels": crate::parx::map_collect(&sel[..], |c| c + 1), "pixels": touched })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "banding_reduction",
            aliases: &[],
            usage: "banding_reduction [-amount=1] [-noprotect] [-sigma=3] [-axis=h] [-channels=1,2,3]",
            summary: "Banding Blaster: subtract the row (or column) medians of every channel from the global median",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: true,
            parse: parse_banding,
            exec: exec_banding,
            params: &[],
        },
        CommandSpec {
            name: "linear_defect",
            aliases: &[],
            usage: "linear_defect -p0=x,y -p1=x,y [-mid=x,y] [-thickness=6] [-feather=0.5] [-opacity=1] [-full] [-channels=1,2,3]",
            summary: "Linear Blaster: heal a straight or bent defect from the parallel lines around it",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: true,
            parse: parse_line,
            exec: exec_line,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn engine(tag: &str, w: usize, h: usize, channels: usize, value: f32) -> Engine {
        let dir = std::env::temp_dir().join(format!("astrot-blemish-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let mut e = Engine::new();
        e.cwd = dir;
        e.image = Some(Image::filled(w, h, channels, value).expect("the frame"));
        e
    }

    #[test]
    fn the_banding_of_a_frame_is_reduced() {
        let mut e = engine("band", 32, 16, 3, 0.0);
        if let Some(img) = e.image.as_mut() {
            for c in 0..3 {
                for y in 0..16 {
                    for x in 0..32 {
                        let _ = img.set(x, y, c, 0.2 + 0.02 * y as f32);
                    }
                }
            }
        }
        let out = e.exec_line("banding_reduction -noprotect").expect("the banding command");
        assert!(out.messages[0].contains("rows"), "{}", out.messages[0]);
        let img = e.image().expect("the frame");
        let first = img.plane(0).map(|p| p[0]).unwrap_or(0.0);
        let last = img.plane(0).map(|p| p[15 * 32]).unwrap_or(0.0);
        assert!((first - last).abs() < 1e-5, "{first} {last}");
    }

    #[test]
    fn the_ranges_of_the_line_are_checked() {
        let mut e = engine("ranges", 16, 16, 1, 0.5);
        assert!(e.exec_line("banding_reduction -amount=5").is_err());
        assert!(e.exec_line("banding_reduction -axis=diagonal").is_err());
        assert!(e.exec_line("linear_defect -p0=1,1").is_err());
        assert!(e.exec_line("linear_defect -p0=1,1 -p1=2,2 -thickness=0").is_err());
        assert!(e.exec_line("linear_defect -p0=1,1 -p1=2,2 -opacity=2").is_err());
    }

    #[test]
    fn a_defect_is_healed_on_every_channel() {
        let mut e = engine("line", 32, 32, 3, 0.2);
        if let Some(img) = e.image.as_mut() {
            for c in 0..3 {
                for x in 0..32 {
                    let _ = img.set(x, 16, c, 0.95);
                }
            }
        }
        let out = e.exec_line("linear_defect -p0=0,16 -p1=31,16 -thickness=4").expect("the heal");
        assert!(out.messages[0].contains("pixel(s)"), "{}", out.messages[0]);
        let img = e.image().expect("the frame");
        let v = img.plane(0).map(|p| p[16 * 32 + 12]).unwrap_or(1.0);
        assert!((v - 0.2).abs() < 0.02, "{v}");
    }
}
