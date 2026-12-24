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

use astrot_core::{Error, Result};
use astrot_ops::heal::{HealMethod, HealParams, remove_blemish};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

fn parse_channels(s: &str) -> Result<[bool; 3]> {
    let mut c = [false; 3];
    let t = s.trim().to_ascii_lowercase();
    if t == "rgb" || t == "all" {
        return Ok([true, true, true]);
    }
    for ch in t.chars() {
        match ch {
            'r' => c[0] = true,
            'g' => c[1] = true,
            'b' => c[2] = true,
            ',' | ' ' => {}
            _ => return Err(Error::param("channels", format!("unknown channel {ch}, use r, g, b or rgb, aborting."))),
        }
    }
    Ok(c)
}

/// A point written `x,y` (the clone stamp of the reference names its places so).
fn point(val: &str, key: &str) -> Result<[usize; 2]> {
    let (x, y) = val.split_once(',').ok_or_else(|| Error::param(key, format!("{val} is not x,y, aborting.")))?;
    Ok([words::uint(x.trim(), key)? as usize, words::uint(y.trim(), key)? as usize])
}

fn parse_heal(args: &[String]) -> Result<Value> {
    let mut p = HealParams { radius: 12, method: HealMethod::ContentAware, ..HealParams::default() };
    for a in args {
        // The words of the old clone stamp (`spot_heal`, `clone_stamp`): `-mode=stamp` and the
        // target as `-target=x,y`.
        if a == "-mode=stamp" || a == "-mode=clone" {
            p.method = HealMethod::Clone;
            continue;
        }
        if a == "-mode=heal" {
            continue;
        }
        let Some(opt) = a.strip_prefix('-') else {
            return Err(Error::param("arguments", format!("Unexpected argument {a}, aborting.")));
        };
        let (key, val) = opt.split_once('=').ok_or_else(|| Error::param("arguments", format!("{a} needs a value, aborting.")))?;
        match key {
            "x" => p.x = words::uint(val, key)? as usize,
            "y" => p.y = words::uint(val, key)? as usize,
            "radius" => {
                let r = words::uint(val, key)?;
                if !(1..=200).contains(&r) {
                    return Err(Error::param("radius", "the brush radius runs from 1 to 200 pixels, aborting."));
                }
                p.radius = r as usize;
            }
            "feather" => {
                let v = words::num(val, key)?;
                if !(0.0..=1.0).contains(&v) {
                    return Err(Error::param("feather", "feather runs from 0 to 1, aborting."));
                }
                p.feather = v as f32;
            }
            "opacity" => {
                let v = words::num(val, key)?;
                if !(0.0..=1.0).contains(&v) {
                    return Err(Error::param("opacity", "opacity runs from 0 to 1, aborting."));
                }
                p.opacity = v as f32;
            }
            "channels" => p.channels = parse_channels(val)?,
            "method" => {
                p.method = match val.to_ascii_lowercase().as_str() {
                    "standard" | "median" => HealMethod::Standard,
                    "contentaware" | "content-aware" => HealMethod::ContentAware,
                    "clone" | "stamp" => HealMethod::Clone,
                    _ => return Err(Error::param("method", format!("unknown method {val}, aborting."))),
                };
            }
            "source" => {
                p.source = Some(point(val, key)?);
                p.method = HealMethod::Clone;
            }
            "target" => [p.x, p.y] = point(val, key)?,
            _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
        }
    }
    // A clone without its source is refused when it runs (`remove_blemish`).
    ser(&p)
}

fn exec_heal(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: HealParams = de(v)?;
    remove_blemish(e.image_mut()?, &p)?;
    Ok(Outcome::msg(match p.source {
        Some([sx, sy]) if p.method == HealMethod::Clone => {
            format!("Correction brush (clone) applied at ({}, {}) from ({sx}, {sy}) with radius {}", p.x, p.y, p.radius)
        }
        _ => format!("Correction brush applied at ({}, {}) with radius {}", p.x, p.y, p.radius),
    }))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "correction_brush",
        // The clone stamp of the reference (spot_heal, clone_stamp, clone_dab) is the Clone method.
        aliases: &["heal", "blemish", "spot_heal", "clone_stamp", "clone_dab"],
        usage: "correction_brush -x= -y= [-radius=12] [-feather=0.5] [-opacity=1] [-channels=rgb] [-method=contentaware|standard|clone] [-source=x,y]",
        summary: "Correction Brush: fill a blemish with a median of nearby patches, a content aware patch, or a clone of another point",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_heal,
        exec: exec_heal,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_brush_surface() {
        let args: Vec<String> =
            ["-x=10", "-y=12", "-radius=5", "-feather=0.25", "-channels=rb", "-method=standard"].iter().map(|s| s.to_string()).collect();
        let v = parse_heal(&args).unwrap();
        let p: HealParams = serde_json::from_value(v).unwrap();
        assert_eq!((p.x, p.y, p.radius), (10, 12, 5));
        assert_eq!(p.channels, [true, false, true]);
        assert_eq!(p.method, HealMethod::Standard);
    }

    #[test]
    fn the_clone_method_takes_a_source() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let p: HealParams = serde_json::from_value(parse_heal(&args(&["-x=20", "-y=21", "-source=7,8"])).unwrap()).unwrap();
        assert_eq!((p.method, p.source), (HealMethod::Clone, Some([7, 8])));
        // The words of the old clone stamp.
        let p: HealParams =
            serde_json::from_value(parse_heal(&args(&["-target=20,21", "-source=7,8", "-mode=stamp", "-radius=4"])).unwrap()).unwrap();
        assert_eq!((p.x, p.y, p.radius, p.source), (20, 21, 4, Some([7, 8])));
        assert!(parse_heal(&args(&["-source=7"])).is_err());

        let mut e = crate::Engine::new();
        e.image = Some(astrot_core::Image::filled(32, 32, 1, 0.1).unwrap());
        if let Some(img) = e.image.as_mut() {
            for y in 4..10 {
                for x in 4..10 {
                    let _ = img.set(x, y, 0, 0.9);
                }
            }
        }
        assert!(e.exec_line("correction_brush -x=20 -y=20 -method=clone").is_err(), "a clone needs its source");
        e.exec_line("clone_stamp -target=20,20 -source=7,7 -radius=3 -feather=0").unwrap();
        assert!((e.image.as_ref().unwrap().plane(0).unwrap()[20 * 32 + 20] - 0.9).abs() < 1e-6);
    }

    #[test]
    fn rejects_bad_arguments() {
        assert!(parse_heal(&["-radius=0".to_string()]).is_err());
        assert!(parse_heal(&["-feather=2".to_string()]).is_err());
        assert!(parse_heal(&["-channels=z".to_string()]).is_err());
        assert!(parse_heal(&["-method=magic".to_string()]).is_err());
        assert!(parse_heal(&["stray".to_string()]).is_err());
    }
}
