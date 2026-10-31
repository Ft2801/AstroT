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
//
// The resampling is the bicubic interpolation of OpenCV (`cv::remap`).
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use astrot_ops::derotate::{DerotateParams, derotate_lonshift};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DerotateArgs {
    cx: f64,
    cy: f64,
    r: f64,
    dlon: f64,
    pole: f64,
    sublat: f64,
    border: f64,
}

fn parse_derotate(args: &[String]) -> Result<Value> {
    let allowed = ["cx", "cy", "r", "dlon", "pole", "sublat", "border"];
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !allowed.contains(&key) {
                return Err(Error::param("derotate", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    let num = |key: &str, default: f64| -> Result<f64> {
        match words::opt(args, key) {
            Some(v) => words::num(v, key),
            None => Ok(default),
        }
    };
    let p = DerotateArgs {
        cx: num("cx", 0.0)?,
        cy: num("cy", 0.0)?,
        r: num("r", 1.0)?,
        dlon: num("dlon", 0.0)?,
        pole: num("pole", 0.0)?,
        sublat: num("sublat", 0.0)?,
        border: num("border", 0.0)?,
    };
    if p.r <= 0.0 {
        return Err(Error::param("derotate", "-r must be positive"));
    }
    ser(&p)
}

fn exec_derotate(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: DerotateArgs = de(v)?;
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let params = DerotateParams {
        cx: p.cx as f32,
        cy: p.cy as f32,
        r: p.r as f32,
        dlon: (p.dlon as f32).to_radians(),
        pole: (p.pole as f32).to_radians(),
        sublat: (p.sublat as f32).to_radians(),
        border: p.border as f32,
    };
    let channels = img.channels();
    let mut planes = Vec::with_capacity(channels);
    for c in 0..channels {
        let Some(plane) = img.plane(c) else {
            return Err(Error::Internal { op: "derotate".into(), message: "plane missing".into() });
        };
        planes.push(derotate_lonshift(plane, w, h, &params));
    }
    for (c, plane) in planes.iter().enumerate() {
        for (i, value) in plane.iter().enumerate() {
            let _ = img.set(i % w, i / w, c, *value);
        }
    }
    Ok(Outcome {
        messages: vec![format!(
            "Derotated {w}x{h} disc at ({:.1}, {:.1}) radius {:.1}, longitude shift {:.3} degrees",
            p.cx, p.cy, p.r, p.dlon
        )],
        data: Some(json!({ "width": w, "height": h, "dlon": p.dlon })),
    })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "derotate",
        aliases: &[],
        usage: "derotate -cx=X -cy=Y -r=R [-dlon=deg] [-pole=deg] [-sublat=deg] [-border=0]",
        summary: "planetary derotation: turn a planet or lunar disc about its own axis by a longitude shift",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse: parse_derotate,
        exec: exec_derotate,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn engine(tag: &str, w: usize, h: usize) -> Engine {
        let dir = std::env::temp_dir().join(format!("astrot_derotate_{tag}_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut e = Engine::new();
        e.cwd = dir;
        let mut img = Image::filled(w, h, 3, 0.2).expect("the frame");
        for y in 0..h {
            for x in 0..w {
                let v = 0.2 + 0.5 * ((x * 7 + y * 3) % 11) as f32 / 11.0;
                for c in 0..3 {
                    let _ = img.set(x, y, c, v);
                }
            }
        }
        e.image = Some(img);
        e
    }

    #[test]
    fn the_radius_must_be_positive() {
        let mut e = engine("req", 16, 16);
        let err = e.exec_line("derotate -cx=8 -cy=8 -r=0").unwrap_err().to_string();
        assert!(err.contains("-r must be positive"), "{err}");
    }

    #[test]
    fn an_unknown_parameter_is_refused() {
        let mut e = engine("unk", 16, 16);
        assert!(e.exec_line("derotate -cx=8 -cy=8 -r=6 -angle=3").is_err());
    }

    #[test]
    fn the_disc_turns_and_the_outside_is_the_border() {
        let mut e = engine("turn", 32, 32);
        let before: Vec<f32> = e.image().expect("the frame").plane(0).expect("plane").to_vec();
        let out = e.exec_line("derotate -cx=16 -cy=16 -r=12 -dlon=12 -border=0.5").expect("the rotation");
        assert!(out.messages[0].contains("Derotated"), "{}", out.messages[0]);
        let img = e.image().expect("the frame");
        let plane = img.plane(0).expect("plane");
        assert_eq!(plane[0], 0.5);
        assert_ne!(plane[16 * 32 + 16], before[16 * 32 + 16]);
        // A rotation of nothing over a disc with no tilt is the identity.
        let mut e2 = engine("identity", 32, 32);
        let _ = e2.exec_line("derotate -cx=16 -cy=16 -r=12");
        let after = e2.image().expect("the frame").plane(0).expect("plane").to_vec();
        for y in 8..24 {
            for x in 8..24 {
                assert!((after[y * 32 + x] - before[y * 32 + x]).abs() < 1e-5, "{x},{y}");
            }
        }
    }
}
