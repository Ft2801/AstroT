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
// The interpolation follows SciPy (`scipy.ndimage.map_coordinates`).
// -----------------------------------------------------------------------------

use astrot_core::wcs::Wcs;
use astrot_core::{CardValue, Error, Result};
use astrot_ops::unwarp::{UnwarpOrder, compute_geometry, unwarp_plane};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UnwarpParams {
    expand: bool,
    order: u32,
    fill: f64,
}

fn parse_unwarp(args: &[String]) -> Result<Value> {
    let allowed = ["expand", "noexpand", "order", "fill"];
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !allowed.contains(&key) {
                return Err(Error::param("unwarp", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    let mut p = UnwarpParams { expand: true, order: 3, fill: 0.0 };
    if args.iter().any(|a| a == "-noexpand") {
        p.expand = false;
    }
    if args.iter().any(|a| a == "-expand") {
        p.expand = true;
    }
    if let Some(v) = words::opt(args, "order") {
        p.order = words::num(v, "order")? as u32;
    }
    if let Some(v) = words::opt(args, "fill") {
        p.fill = words::num(v, "fill")?;
    }
    if UnwarpOrder::from_order(p.order).is_none() {
        return Err(Error::param("unwarp", "the order is 0, 1 or 3"));
    }
    ser(&p)
}

/// The cards the reference takes away before writing the linear solution: the distortion and
/// every keyword of the old world coordinate system, the size of the array included.
fn is_old_wcs_key(key: &str) -> bool {
    let k = key.to_ascii_uppercase();
    let prefixed = ["A_", "B_", "AP_", "BP_"]
        .iter()
        .any(|p| k.starts_with(p) && k.len() > p.len() && k[p.len()..].chars().all(|c| c.is_ascii_digit() || c == '_'));
    if prefixed {
        return true;
    }
    k == "WCSAXES"
        || k == "LONPOLE"
        || k == "LATPOLE"
        || k == "NAXIS1"
        || k == "NAXIS2"
        || k == "UNWRPSIP"
        || ((k.starts_with("CTYPE")
            || k.starts_with("CUNIT")
            || k.starts_with("CRPIX")
            || k.starts_with("CRVAL")
            || k.starts_with("CDELT")
            || k.starts_with("CROTA")
            || k.starts_with("PC")
            || k.starts_with("PV"))
            && k.len() > 2
            && k[2..].chars().all(|c| c.is_ascii_digit() || c == '_'))
        || (k.starts_with("CD") && k.len() == 5 && k[2..].chars().all(|c| c.is_ascii_digit() || c == '_'))
}

fn exec_unwarp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: UnwarpParams = de(v)?;
    let order = UnwarpOrder::from_order(p.order).ok_or_else(|| Error::param("unwarp", "the order is 0, 1 or 3"))?;
    let img = e.image()?;
    let wcs = Wcs::from_meta(&img.meta).ok_or_else(|| Error::param("unwarp", "The frame has no astrometric solution, aborting."))?;
    if !wcs.has_distortion() {
        return Err(Error::param("unwarp", "This WCS has no SIP distortion - nothing to unwarp."));
    }
    let (w, h) = (img.width(), img.height());
    let geometry =
        compute_geometry(&wcs, w, h, p.expand).ok_or_else(|| Error::param("unwarp", "The solution has no usable matrix, aborting."))?;
    let channels = img.channels();
    let mut planes = Vec::with_capacity(channels);
    for c in 0..channels {
        let Some(plane) = img.plane(c) else {
            return Err(Error::Internal { op: "unwarp".into(), message: "plane missing".into() });
        };
        let out = unwarp_plane(plane, w, h, &wcs, &geometry, order, p.fill as f32)
            .ok_or_else(|| Error::Internal { op: "unwarp".into(), message: "the sampling failed".into() })?;
        planes.push(out);
    }
    let mut out = astrot_core::Image::filled(geometry.out_w, geometry.out_h, channels, 0.0)?;
    for (c, plane) in planes.iter().enumerate() {
        for (i, value) in plane.iter().enumerate() {
            let _ = out.set(i % geometry.out_w, i / geometry.out_w, c, *value);
        }
    }
    // The header of the reference: the old world coordinate system goes away, the linear one
    // takes its place with the reference pixel moved by the canvas, and the size is written.
    let mut meta = img.meta.clone();
    let keys: Vec<String> = crate::parx::map_collect(&meta.cards[..], |c| c.key.clone());
    for key in keys {
        if is_old_wcs_key(&key) {
            meta.remove(&key);
        }
    }
    meta.set("CRVAL1", CardValue::Real(wcs.crval[0]), "right ascension of the reference point");
    meta.set("CRVAL2", CardValue::Real(wcs.crval[1]), "declination of the reference point");
    meta.set("CRPIX1", CardValue::Real(wcs.crpix[0] - geometry.x0 as f64), "reference pixel along x");
    meta.set("CRPIX2", CardValue::Real(wcs.crpix[1] - geometry.y0 as f64), "reference pixel along y");
    meta.set("CD1_1", CardValue::Real(wcs.cd[0]), "matrix of the tangent plane");
    meta.set("CD1_2", CardValue::Real(wcs.cd[1]), "");
    meta.set("CD2_1", CardValue::Real(wcs.cd[2]), "");
    meta.set("CD2_2", CardValue::Real(wcs.cd[3]), "");
    let ctype1 = meta.get_str("CTYPE1").unwrap_or("RA---TAN").trim_end_matches("-SIP").to_string();
    let ctype2 = meta.get_str("CTYPE2").unwrap_or("DEC--TAN").trim_end_matches("-SIP").to_string();
    meta.set("CTYPE1", CardValue::Str(ctype1), "gnomonic projection");
    meta.set("CTYPE2", CardValue::Str(ctype2), "");
    meta.set("NAXIS1", CardValue::Int(geometry.out_w as i64), "");
    meta.set("NAXIS2", CardValue::Int(geometry.out_h as i64), "");
    meta.set("UNWRPSIP", CardValue::Logical(true), "SIP distortion removed by Unwarp");
    out.meta = meta;
    e.image = Some(out);
    Ok(Outcome {
        messages: vec![format!(
            "Unwarped {w}x{h} to {}x{} (max shift {:.2} px, median {:.2} px)",
            geometry.out_w, geometry.out_h, geometry.max_shift, geometry.med_shift
        )],
        data: Some(json!({
            "width": geometry.out_w,
            "height": geometry.out_h,
            "x0": geometry.x0,
            "y0": geometry.y0,
            "growth": geometry.growth,
            "max_shift": geometry.max_shift,
            "med_shift": geometry.med_shift,
        })),
    })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "unwarp",
        aliases: &[],
        usage: "unwarp [-noexpand] [-order=0|1|3] [-fill=0]",
        summary: "Unwarp: draw the frame again on the tangent plane, removing the SIP distortion",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse: parse_unwarp,
        exec: exec_unwarp,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn frame() -> Image {
        let mut img = Image::filled(24, 20, 3, 0.0).expect("the frame");
        for y in 0..20 {
            for x in 0..24 {
                let v = ((x * 5 + y * 3) % 13) as f32 / 13.0;
                for c in 0..3 {
                    let _ = img.set(x, y, c, v);
                }
            }
        }
        img.meta.set("CRVAL1", CardValue::Real(10.0), "");
        img.meta.set("CRVAL2", CardValue::Real(41.0), "");
        img.meta.set("CRPIX1", CardValue::Real(12.0), "");
        img.meta.set("CRPIX2", CardValue::Real(10.0), "");
        img.meta.set("CD1_1", CardValue::Real(-7e-5), "");
        img.meta.set("CD1_2", CardValue::Real(0.0), "");
        img.meta.set("CD2_1", CardValue::Real(0.0), "");
        img.meta.set("CD2_2", CardValue::Real(7e-5), "");
        img.meta.set("CTYPE1", CardValue::Str("RA---TAN-SIP".into()), "");
        img.meta.set("CTYPE2", CardValue::Str("DEC--TAN-SIP".into()), "");
        img
    }

    fn engine(with_sip: bool, tag: &str) -> Engine {
        let dir = std::env::temp_dir().join(format!("astrot_unwarp_{tag}_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut e = Engine::new();
        e.cwd = dir;
        let mut img = frame();
        if with_sip {
            img.meta.set("A_ORDER", CardValue::Int(2), "");
            img.meta.set("A_2_0", CardValue::Real(2e-4), "");
            img.meta.set("A_0_2", CardValue::Real(1e-4), "");
            img.meta.set("B_ORDER", CardValue::Int(2), "");
            img.meta.set("B_1_1", CardValue::Real(-1.5e-4), "");
        }
        e.image = Some(img);
        e
    }

    #[test]
    fn a_frame_without_sip_is_refused() {
        let mut e = engine(false, "nosip");
        let err = e.exec_line("unwarp").unwrap_err().to_string();
        assert!(err.contains("no SIP distortion"), "{err}");
        let mut e2 = Engine::new();
        e2.image = Some(Image::filled(8, 8, 1, 0.0).expect("the frame"));
        let err = e2.exec_line("unwarp").unwrap_err().to_string();
        assert!(err.contains("no astrometric solution"), "{err}");
    }

    #[test]
    fn the_orders_are_the_three_of_the_dialog() {
        assert!(parse_unwarp(&["-order=2".into()]).is_err());
        assert!(parse_unwarp(&["-order=3".into()]).is_ok());
        assert!(parse_unwarp(&["-order=1".into()]).is_ok());
        assert!(parse_unwarp(&["-order=0".into()]).is_ok());
    }

    #[test]
    fn the_frame_grows_and_the_header_loses_its_distortion() {
        let mut e = engine(true, "run");
        let out = e.exec_line("unwarp").expect("the unwarp");
        assert!(out.messages[0].contains("Unwarped"), "{}", out.messages[0]);
        let img = e.image().expect("the frame");
        let data = out.data.expect("the report");
        assert_eq!(img.width(), data["width"].as_u64().unwrap() as usize);
        assert!(img.width() >= 24 && img.height() >= 20);
        assert!(img.meta.card("A_2_0").is_none(), "the SIP cards are gone");
        assert_eq!(img.meta.get_str("CTYPE1"), Some("RA---TAN"));
        assert_eq!(img.meta.get_i64("NAXIS1"), Some(img.width() as i64));
        assert_eq!(img.meta.card("UNWRPSIP").and_then(|c| c.value.as_bool()), Some(true));
    }

    #[test]
    fn without_expanding_the_canvas_stays_the_frame() {
        let mut e = engine(true, "same");
        let out = e.exec_line("unwarp -noexpand").expect("the unwarp");
        let img = e.image().expect("the frame");
        assert_eq!((img.width(), img.height()), (24, 20));
        assert_eq!(out.data.expect("the report")["x0"].as_i64(), Some(0));
    }
}
