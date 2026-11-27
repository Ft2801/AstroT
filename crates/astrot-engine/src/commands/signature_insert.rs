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

use astrot_core::{Error, Image, Result};
use astrot_io::load_rgba;
use astrot_ops::signature_insert::{Anchor, SignaturePlacement, composite, place};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SigParams {
    image: String,
    anchor: String,
    margin: String,
    scale: f64,
    rotation: f64,
    opacity: f64,
}

fn parse_margin(v: &str) -> Result<(f64, f64)> {
    let (a, b) = v.split_once(',').ok_or_else(|| Error::param("signature_insert", "-margin takes two numbers separated by a comma"))?;
    let x = a.trim().parse::<f64>().map_err(|_| Error::param("signature_insert", "Bad first number in -margin"))?;
    let y = b.trim().parse::<f64>().map_err(|_| Error::param("signature_insert", "Bad second number in -margin"))?;
    if x < 0.0 || y < 0.0 || !x.is_finite() || !y.is_finite() {
        return Err(Error::param("signature_insert", "-margin must not be negative"));
    }
    Ok((x, y))
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = SigParams {
        image: String::new(),
        anchor: "bottom_right".into(),
        margin: "20,20".into(),
        scale: 100.0,
        rotation: 0.0,
        opacity: 100.0,
    };
    for a in args {
        if !a.starts_with('-') {
            continue;
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "image" | "signature" => {
                p.image = words::opt(args, key).unwrap_or("").to_string();
            }
            "anchor" | "position" => {
                p.anchor = words::opt(args, key).unwrap_or("").to_string();
            }
            "margin" => {
                let v = words::opt(args, "margin").unwrap_or("20,20");
                let _ = parse_margin(v)?;
                p.margin = v.to_string();
            }
            "scale" => {
                p.scale = words::num(words::opt(args, "scale").unwrap_or("100"), "scale")?;
            }
            "rotation" | "angle" => {
                p.rotation = words::num(words::opt(args, key).unwrap_or("0"), "rotation")?;
            }
            "opacity" => {
                p.opacity = words::num(words::opt(args, "opacity").unwrap_or("100"), "opacity")?;
            }
            _ => return Err(Error::param("signature_insert", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if p.image.is_empty() {
        return Err(Error::param("signature_insert", "The raster of the signature is required: -image=file.png"));
    }
    if Anchor::parse(&p.anchor).is_none() {
        return Err(Error::param("signature_insert", format!("-anchor is one of {}, got {}", Anchor::NAMES.join(", "), p.anchor)));
    }
    if !(1.0..=1000.0).contains(&p.scale) {
        return Err(Error::param("signature_insert", "-scale runs from 1 to 1000 per cent"));
    }
    if !p.rotation.is_finite() || p.rotation.abs() > 360.0 {
        return Err(Error::param("signature_insert", "-rotation runs from -360 to 360 degrees"));
    }
    if !(0.0..=100.0).contains(&p.opacity) {
        return Err(Error::param("signature_insert", "-opacity runs from 0 to 100 per cent"));
    }
    ser(&p)
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SigParams = de(v)?;
    let anchor = Anchor::parse(&p.anchor).ok_or_else(|| Error::param("signature_insert", "Unknown anchor"))?;
    let (mx, my) = parse_margin(&p.margin)?;
    let path = e.resolve(&p.image);
    let (iw, ih, src) = load_rgba(&path)?;
    let (w, h) = {
        let img = e.image_mut()?;
        (img.width(), img.height())
    };
    let placement = SignaturePlacement { anchor, margin: (mx, my), scale: p.scale, rotation: p.rotation, opacity: p.opacity };
    let placed = place(w, h, iw, ih, &placement)
        .ok_or_else(|| Error::param("signature_insert", "The preset cannot be applied to this frame and raster"))?;
    let img = e.image_mut()?;
    if img.channels() == 1 {
        let plane = img.plane(0).map(<[f32]>::to_vec).unwrap_or_default();
        let mut data = Vec::with_capacity(w * h * 3);
        for _ in 0..3 {
            data.extend_from_slice(&plane);
        }
        let meta = img.meta.clone();
        *img = Image::from_planar(w, h, 3, data)?;
        img.meta = meta;
    }
    let channels = img.channels();
    let report = composite(img.data_mut(), w, h, channels, &src, iw, ih, &placed.transform, p.opacity / 100.0);
    Ok(Outcome {
        messages: vec![format!(
            "Signature {}x{} inserted at {}, anchor {}, {} pixel(s) blended",
            iw,
            ih,
            format!("({}, {})", report.left, report.top),
            anchor.name(),
            report.covered
        )],
        data: Some(json!({
            "left": report.left,
            "top": report.top,
            "width": report.width,
            "height": report.height,
            "covered": report.covered,
            "anchor": anchor.name(),
            "channels": channels,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "signature_insert",
        aliases: &["apply_signature"],
        usage: "signature_insert -image=file.png [-anchor=bottom_right] [-margin=20,20] [-scale=100] [-rotation=0] [-opacity=100]",
        summary: "Signature Insert: scale, rotate and place a raster with alpha on an anchor of the frame",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn engine(tag: &str, w: usize, h: usize, channels: usize, value: f32) -> Engine {
        let dir = std::env::temp_dir().join(format!("astrot-signature-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let mut e = Engine::new();
        e.cwd = dir;
        e.image = Some(Image::filled(w, h, channels, value).expect("the frame"));
        e
    }

    fn write_insert(e: &Engine, name: &str, w: usize, h: usize, rgba: [f32; 4]) {
        let data: Vec<f32> = rgba.iter().copied().cycle().take(w * h * 4).collect();
        astrot_io::write_png_rgba(e.cwd.join(name), w, h, &data).expect("the signature raster");
    }

    #[test]
    fn the_signature_lands_on_the_bottom_right() {
        let mut e = engine("place", 40, 30, 3, 0.2);
        write_insert(&e, "sig.png", 4, 2, [0.9, 0.1, 0.1, 1.0]);
        let out = e.exec_line("signature_insert -image=sig.png -anchor=bottom_right -margin=20,20").expect("the insert");
        assert!(out.messages[0].contains("4x2"), "{}", out.messages[0]);
        let img = e.image().expect("the frame");
        // a frame held bottom up: the eighth row of the picture from the top, counted from below
        let i = (30 - 1 - 8) * 40 + 16;
        assert!((img.data()[i] - 0.9).abs() < 0.01, "{}", img.data()[i]);
        assert!((img.data()[40 * 30 + i] - 0.1).abs() < 0.01);
        assert!((img.data()[0] - 0.2).abs() < 1e-9);
    }

    #[test]
    fn a_mono_frame_becomes_rgb() {
        let mut e = engine("mono", 20, 20, 1, 0.1);
        write_insert(&e, "sig.png", 2, 2, [0.5, 0.5, 0.5, 1.0]);
        e.exec_line("signature_insert -image=sig.png -margin=0,0 -anchor=top_left").expect("the insert");
        let img = e.image().expect("the frame");
        assert_eq!(img.channels(), 3);
        let top_left = 19 * 20;
        assert!((img.data()[top_left] - 0.5).abs() < 0.01, "{}", img.data()[top_left]);
        assert!(!img.meta.display_top_down, "the frame keeps its orientation");
    }

    #[test]
    fn the_signature_is_upright_on_both_orientations() {
        for top_down in [false, true] {
            let mut e = engine("upright", 10, 10, 3, 0.0);
            e.image_mut().expect("the frame").meta.display_top_down = top_down;
            // a raster whose first row is white and second black
            let data: Vec<f32> = [[1.0, 1.0, 1.0, 1.0]; 2].iter().chain(&[[0.0, 0.0, 0.0, 1.0]; 2]).flatten().copied().collect();
            astrot_io::write_png_rgba(e.cwd.join("two.png"), 2, 2, &data).expect("the raster");
            e.exec_line("signature_insert -image=two.png -margin=0,0 -anchor=top_left").expect("the insert");
            let img = e.image().expect("the frame");
            let row = |y: usize| if top_down { y } else { 9 - y };
            assert!((img.data()[row(0) * 10] - 1.0).abs() < 0.01, "top row, top down {top_down}");
            assert!(img.data()[row(1) * 10].abs() < 0.01, "second row, top down {top_down}");
        }
    }

    #[test]
    fn the_arguments_of_the_preset_are_checked() {
        let mut e = engine("args", 16, 16, 3, 0.5);
        write_insert(&e, "sig.png", 2, 2, [1.0, 0.0, 0.0, 1.0]);
        assert!(e.exec_line("signature_insert -image=sig.png -anchor=top").is_err());
        assert!(e.exec_line("signature_insert -image=sig.png -scale=0").is_err());
        assert!(e.exec_line("signature_insert -image=sig.png -opacity=200").is_err());
        assert!(e.exec_line("signature_insert -image=sig.png -rotation=400").is_err());
        assert!(e.exec_line("signature_insert -image=sig.png -margin=bad").is_err());
        assert!(e.exec_line("signature_insert -image=sig.png -depth=8").is_err());
        assert!(e.exec_line("signature_insert").is_err());
    }

    #[test]
    fn the_rotation_turns_the_signature_clockwise() {
        let mut e = engine("rot", 60, 60, 3, 0.0);
        write_insert(&e, "sig.png", 10, 3, [1.0, 1.0, 1.0, 1.0]);
        let out = e.exec_line("signature_insert -image=sig.png -anchor=top_left -margin=0,0 -rotation=90").expect("the insert");
        let data = out.data.clone().unwrap_or(Value::Null);
        assert_eq!(data["height"], json!(10));
        let width = data["width"].as_u64().unwrap_or(0);
        assert!((3..=4).contains(&width), "width {width}");
    }
}
