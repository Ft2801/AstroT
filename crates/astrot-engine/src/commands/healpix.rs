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

//! `healpix`: list the NESTED HEALPix pixels (level 1, Nside=2 and level 8, Nside=256)
//! overlapping the currently loaded plate-solved image footprint.

use std::collections::BTreeMap;

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Result};
use astrot_ops::healpix::{Sky, footprint_nest_pixels};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

fn parse(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("healpix"));
    }
    Ok(json!({}))
}

fn exec(e: &mut Engine, _v: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let wcs = Wcs::from_meta(&img.meta).ok_or_else(|| Error::param("healpix", "This command only works on plate solved images"))?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err(Error::param("healpix", "Image has no usable dimensions"));
    }
    let px = [1.0, w as f64, w as f64, 1.0];
    let py = [1.0, 1.0, h as f64, h as f64];
    let mut corners = Vec::with_capacity(4);
    for i in 0..4 {
        let Some([ra, dec]) = wcs.pixel_to_world([px[i], py[i]]) else {
            return Err(Error::param(
                "healpix",
                format!("Failed to project image corner ({:.0}, {:.0}) to world coordinates", px[i], py[i]),
            ));
        };
        if !ra.is_finite() || !dec.is_finite() {
            return Err(Error::param(
                "healpix",
                format!("Failed to project image corner ({:.0}, {:.0}) to world coordinates", px[i], py[i]),
            ));
        }
        corners.push(Sky::new(ra.to_radians(), dec.to_radians()));
    }

    let (low_pixels, high_pixels) = footprint_nest_pixels(&corners).ok_or_else(|| Error::param("healpix", "HEALPix query failed"))?;

    // In NESTED ordering, the level-1 parent of a level-8 pixel is obtained by shifting right by
    // 2 * (8 - 1) = 14 bits.
    let mut grouped: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for p in &high_pixels {
        grouped.entry(p >> 14).or_default().push(*p);
    }
    for p in &low_pixels {
        grouped.entry(*p).or_default();
    }

    let mut messages = vec![
        "HEALPix coverage for image footprint (NESTED ordering)".to_string(),
        format!("Level 1 (Nside=2): {} pixel(s); level 8 (Nside=256): {} pixel(s)", grouped.len(), high_pixels.len()),
    ];
    for (parent, children) in &grouped {
        messages.push(format!("  Level 1 pixel {parent} ({} level 8 children):", children.len()));
        for chunk in children.chunks(8) {
            let line = chunk.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
            messages.push(format!("    {line}"));
        }
    }

    Ok(Outcome {
        messages,
        data: Some(json!({
            "ordering": "NESTED",
            "nside_low": 2,
            "nside_high": 256,
            "level1": grouped.keys().copied().collect::<Vec<_>>(),
            "level8": high_pixels,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "healpix",
        aliases: &[],
        usage: "healpix",
        summary: "Pipeline healpix: list NESTED HEALPix pixels (level 1 and 8) covering the solved image",
        origins: &[Origin::Engine],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use astrot_core::{CardValue, Image};

    use super::*;

    fn solved_frame(w: usize, h: usize, ra: f64, dec: f64) -> Image {
        let mut img = Image::new(w, h, 1).expect("image");
        img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
        img.meta.set("CRPIX1", CardValue::Real(w as f64 / 2.0 + 0.5), "");
        img.meta.set("CRPIX2", CardValue::Real(h as f64 / 2.0 + 0.5), "");
        img.meta.set("CRVAL1", CardValue::Real(ra), "");
        img.meta.set("CRVAL2", CardValue::Real(dec), "");
        img.meta.set("CDELT1", CardValue::Real(-1.0 / 3600.0), "");
        img.meta.set("CDELT2", CardValue::Real(1.0 / 3600.0), "");
        img
    }

    #[test]
    fn healpix_requires_solved_image_and_reports_level1_and_level8_cells() {
        let mut e = Engine::new();
        e.image = Some(Image::new(32, 32, 1).expect("unsolved"));
        let err = e.exec_line("healpix").expect_err("unsolved image refused");
        assert!(err.to_string().contains("plate solved"), "{err}");

        let err = e.exec_line("healpix extra").expect_err("unexpected argument");
        assert!(err.to_string().contains("healpix"), "{err}");

        e.image = Some(solved_frame(1200, 1200, 45.0, 41.810314895779));
        let out = e.exec_line("healpix").expect("healpix runs");
        assert!(out.messages.iter().any(|m| m.contains("Level 1 (Nside=2)")));
        assert!(out.messages.iter().any(|m| m.contains("level 8 (Nside=256)")));
        let data = out.data.expect("structured data");
        let l1 = data["level1"].as_array().expect("level1 array");
        let l8 = data["level8"].as_array().expect("level8 array");
        assert!(!l1.is_empty());
        assert!(!l8.is_empty());
    }
}
