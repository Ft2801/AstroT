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

use astrot_core::{Error, Image, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin, Param, ParamKind};
use crate::words;
use crate::{Annotation, Engine, Outcome};

/// The annotations of the session, as items of the renderer.
pub fn items_of(list: &[Annotation], size: f64) -> Vec<astrot_ops::annot::Item> {
    use astrot_ops::annot::{Anchor, Item, Shape};
    let mut items = Vec::with_capacity(list.len());
    for a in list {
        let anchor = Anchor::world(a.ra, a.dec);
        let mut item = match (&a.world_end, a.kind.as_deref()) {
            (Some((ra2, dec2)), _) => Item::new(anchor, Shape::Line(Anchor::world(*ra2, *dec2))),
            (None, Some("constellation-line")) => continue,
            (None, _) => Item::new(anchor, Shape::Marker),
        };
        item.size = size;
        items.push(item);
        if let Some(diameter) = a.diameter_arcmin
            && diameter > 0.0
        {
            let mut circle = Item::new(anchor, Shape::Circle { radius_arcsec: Some(diameter * 30.0), radius_fraction: 0.0 });
            circle.size = size;
            items.push(circle);
        }
        if !a.name.is_empty() {
            let mut label = Item::new(anchor, Shape::Text(a.name.clone()));
            label.size = size;
            items.push(label);
        }
    }
    items
}

/// The options of a burn, shared by the command and by the save path.
#[derive(Debug, Clone, Copy)]
pub struct BurnOptions {
    /// Size of the text, as a fraction of the shorter side of the frame.
    pub font: f64,
    /// The equatorial grid and its step in degrees.
    pub grid: Option<f64>,
    /// The north and east arrows.
    pub compass: bool,
    /// The length of the scale bar in arcseconds (`None` uses a fifth of the width).
    pub scalebar: Option<f64>,
    pub scalebar_on: bool,
    /// The reticle of the frame.
    pub reticle: bool,
}

impl Default for BurnOptions {
    fn default() -> Self {
        Self { font: 0.02, grid: None, compass: false, scalebar: None, scalebar_on: false, reticle: false }
    }
}

/// Burn the annotations of the session and the requested overlays into an image, returning a new
/// image (the frame of the caller is left alone).
pub fn burn(image: &Image, list: &[Annotation], opts: &BurnOptions) -> Result<Image> {
    use astrot_ops::annot::{Anchor, Item, Shape};
    let mut out = image.clone();
    let mut items = items_of(list, opts.font);
    if let Some(step) = opts.grid {
        items.push(Item::new(Anchor::relative(0.0, 0.0), Shape::Grid { step_deg: step }).with_color([120, 170, 255, 200]));
    }
    if opts.compass {
        items.push(Item::new(Anchor::relative(0.92, 0.08), Shape::Compass).with_color([255, 235, 120, 235]));
    }
    if opts.scalebar_on {
        let arcsec = opts.scalebar.unwrap_or_else(|| {
            let wcs = astrot_core::wcs::Wcs::from_meta(&image.meta);
            let scale = wcs.as_ref().map(|w| w.pixel_scale()).map(|[x, y]| (x.abs() + y.abs()) * 0.5).unwrap_or(1.0);
            (image.width() as f64 / 5.0) * scale
        });
        items.push(Item::new(Anchor::relative(0.05, 0.92), Shape::ScaleBar { arcsec }).with_color([255, 255, 255, 235]));
    }
    if opts.reticle {
        items.push(Item::new(Anchor::relative(0.0, 0.0), Shape::Reticle).with_color([200, 200, 200, 160]));
    }
    astrot_ops::annot::render(&mut out, &items)?;
    Ok(out)
}

fn parse(args: &[String]) -> Result<Value> {
    let scalebar = match words::opt(args, "scalebar") {
        None => json!("off"),
        Some(v) => {
            let text = v.to_ascii_lowercase();
            if text == "off" || text == "none" || text == "no" {
                json!("off")
            } else if text == "on" || text == "auto" || text == "yes" {
                json!("auto")
            } else {
                json!(words::num(v, "scalebar")?.to_string())
            }
        }
    };
    let mut v = json!({
        "grid": match words::opt(args, "grid") { Some(x) => words::boolean(x, "grid")?, None => false },
        "grid_step": words::opt(args, "grid_step").map(|x| words::num(x, "grid_step")).transpose()?.unwrap_or(0.0),
        "compass": match words::opt(args, "compass") { Some(x) => words::boolean(x, "compass")?, None => false },
        "reticle": match words::opt(args, "reticle") { Some(x) => words::boolean(x, "reticle")?, None => false },
        "font": words::opt(args, "font").map(|x| words::num(x, "font")).transpose()?.unwrap_or(0.02),
        "scalebar": scalebar,
    });
    if let Some(out) = words::opt(args, "out").or_else(|| words::opt(args, "o"))
        && let Some(obj) = v.as_object_mut()
    {
        obj.insert("out".into(), json!(out));
    }
    for a in args {
        let key = a.trim_start_matches('-').split('=').next().unwrap_or_default().to_ascii_lowercase();
        if !matches!(key.as_str(), "out" | "o" | "grid" | "grid_step" | "compass" | "scalebar" | "reticle" | "font") {
            return Err(Error::param(&key, "unknown parameter"));
        }
    }
    Ok(v)
}

fn options(p: &Value) -> BurnOptions {
    let font = p.get("font").and_then(Value::as_f64).unwrap_or(0.02).clamp(0.005, 0.2);
    let grid = p.get("grid").and_then(Value::as_bool).unwrap_or(false);
    let grid_step = p.get("grid_step").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 90.0);
    let scalebar = p.get("scalebar").and_then(Value::as_str).unwrap_or("off").to_string();
    let (scalebar_on, scalebar_value) = match scalebar.as_str() {
        "off" | "none" | "no" => (false, None),
        "auto" | "on" | "yes" => (true, None),
        other => (true, other.parse::<f64>().ok()),
    };
    BurnOptions {
        font,
        grid: grid.then_some(grid_step),
        compass: p.get("compass").and_then(Value::as_bool).unwrap_or(false),
        scalebar: scalebar_value,
        scalebar_on,
        reticle: p.get("reticle").and_then(Value::as_bool).unwrap_or(false),
    }
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let opts = options(p);
    let list = e.annotations.clone();
    let out_path = p.get("out").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string);
    let img = e.image()?;
    let burned = burn(img, &list, &opts)?;
    let drawn = list.len();
    match out_path {
        Some(path) => {
            let path = e.resolve(&path);
            // a name without a known extension is a FITS
            let known = path.extension().and_then(|x| x.to_str()).and_then(astrot_io::FileFormat::from_extension);
            let save = astrot_io::SaveOptions { format: known.or(Some(astrot_io::FileFormat::Fits)), ..Default::default() };
            astrot_io::save_as_shown(&path, &burned, &save)?;
            Ok(Outcome::msg(format!("annotate: {drawn} objects burnt into {}", path.display())))
        }
        None => {
            let target = e.image_mut()?;
            *target = burned;
            Ok(Outcome::msg(format!("annotate: {drawn} objects burnt into the image")))
        }
    }
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "grid",
            label: "Equatorial grid",
            kind: ParamKind::Bool { default: false },
            tooltip: "Draw the right ascension and declination grid",
        },
        Param {
            key: "grid_step",
            label: "Grid step (deg)",
            kind: ParamKind::Float { min: 0.0, max: 90.0, default: 0.0, step: 0.5, decimals: 2 },
            tooltip: "Spacing of the grid lines, 0 to choose it from the field",
        },
        Param {
            key: "compass",
            label: "Compass",
            kind: ParamKind::Bool { default: false },
            tooltip: "North and east arrows, oriented with the world solution of the frame",
        },
        Param {
            key: "scalebar",
            label: "Scale bar",
            kind: ParamKind::Text { default: "off", multiline: false },
            tooltip: "off, auto or a length in arcseconds",
        },
        Param { key: "reticle", label: "Reticle", kind: ParamKind::Bool { default: false }, tooltip: "Axes and thirds of the frame" },
        Param {
            key: "font",
            label: "Text size",
            kind: ParamKind::Float { min: 0.005, max: 0.2, default: 0.02, step: 0.001, decimals: 3 },
            tooltip: "Height of the labels as a fraction of the shorter side of the frame",
        },
        Param {
            key: "out",
            label: "Output file",
            kind: ParamKind::Path { optional: true },
            tooltip: "Write the annotated frame to this file instead of replacing the image",
        },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "annotate",
        aliases: &["annotator", "draw_annotations"],
        usage: "annotate [-grid=on|off] [-grid_step=deg] [-compass=on|off] [-scalebar=off|auto|arcsec] [-reticle=on|off] [-font=f] [-out=file]",
        summary: "Image Annotator: burn the catalogue labels, the grid, the compass and the scale bar into the frame at its own resolution",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: params(),
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Annotation;

    fn solved(w: usize, h: usize) -> Image {
        let mut img = Image::filled(w, h, 3, 0.0).unwrap();
        let scale = 2.0 / w.max(h) as f64;
        img.meta.set("CTYPE1", astrot_core::CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", astrot_core::CardValue::Str("DEC--TAN".into()), "");
        img.meta.set("CRPIX1", astrot_core::CardValue::Real(w as f64 / 2.0 + 0.5), "");
        img.meta.set("CRPIX2", astrot_core::CardValue::Real(h as f64 / 2.0 + 0.5), "");
        img.meta.set("CRVAL1", astrot_core::CardValue::Real(180.0), "");
        img.meta.set("CRVAL2", astrot_core::CardValue::Real(45.0), "");
        img.meta.set("CDELT1", astrot_core::CardValue::Real(-scale), "");
        img.meta.set("CDELT2", astrot_core::CardValue::Real(-scale), "");
        img
    }

    fn object(name: &str, ra: f64, dec: f64) -> Annotation {
        Annotation {
            name: name.into(),
            ra,
            dec,
            mag: None,
            kind: None,
            diameter_arcmin: None,
            world_end: None,
            end_position: None,
            position: None,
        }
    }

    fn ink(img: &Image) -> usize {
        let mut n = 0;
        for y in 0..img.height() {
            for x in 0..img.width() {
                if (0..img.channels()).any(|c| img.get(x, y, c).unwrap_or(0.0) > 0.05) {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn the_burn_lands_on_the_same_sky_position_at_the_preview_size_and_at_the_full_size() {
        let list = [object("M42", 180.1, 45.1)];
        let opts = BurnOptions { font: 0.03, ..BurnOptions::default() };
        let preview = burn(&solved(200, 200), &list, &opts).unwrap();
        let full = burn(&solved(800, 800), &list, &opts).unwrap();
        // The object is at three quarters of the frame from the centre in both cases: find the
        // label and check it is in the same corner of the picture.
        let centroid = |img: &Image| {
            let (mut sx, mut sy, mut n) = (0.0_f64, 0.0_f64, 0.0_f64);
            for y in 0..img.height() {
                for x in 0..img.width() {
                    if (0..img.channels()).any(|c| img.get(x, y, c).unwrap_or(0.0) > 0.05) {
                        sx += x as f64;
                        sy += y as f64;
                        n += 1.0;
                    }
                }
            }
            (sx / n, sy / n)
        };
        let (px, py) = centroid(&preview);
        let (fx, fy) = centroid(&full);
        assert!((px / 200.0 - fx / 800.0).abs() < 0.03, "x {px} against {fx}");
        assert!((py / 200.0 - fy / 800.0).abs() < 0.03, "y {py} against {fy}");
    }

    #[test]
    fn an_empty_list_draws_nothing_and_the_overlays_do() {
        let frame = solved(128, 128);
        let clean = burn(&frame, &[], &BurnOptions::default()).unwrap();
        assert_eq!(ink(&clean), 0, "no annotation, no ink");
        let with_grid = burn(&frame, &[], &BurnOptions { grid: Some(0.2), ..BurnOptions::default() }).unwrap();
        assert!(ink(&with_grid) > 100, "the grid draws the frame");
        let with_scale = burn(&frame, &[], &BurnOptions { scalebar_on: true, ..BurnOptions::default() }).unwrap();
        assert!(ink(&with_scale) > 0, "the scale bar is drawn");
        let with_compass = burn(&frame, &[], &BurnOptions { compass: true, ..BurnOptions::default() }).unwrap();
        assert!(ink(&with_compass) > 0, "the compass is drawn");
        let with_reticle = burn(&frame, &[], &BurnOptions { reticle: true, ..BurnOptions::default() }).unwrap();
        assert!(ink(&with_reticle) > 0, "the reticle is drawn");
    }

    #[test]
    fn the_burn_leaves_the_frame_it_reads_untouched() {
        let frame = solved(64, 64);
        let list = [object("Vega", 180.0, 45.0)];
        let burned = burn(&frame, &list, &BurnOptions::default()).unwrap();
        assert_eq!(ink(&frame), 0);
        assert!(ink(&burned) > 0);
        assert_eq!((burned.width(), burned.height(), burned.channels()), (frame.width(), frame.height(), frame.channels()));
    }

    #[test]
    fn the_command_parses_its_options() {
        let args: Vec<String> = ["-grid=on", "-grid_step=5", "-compass=on", "-scalebar=auto", "-font=0.03", "-out=shot.fit"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let v = parse(&args).unwrap();
        let o = options(&v);
        assert_eq!(o.grid, Some(5.0));
        assert!(o.compass);
        assert!(o.scalebar_on);
        assert!(o.scalebar.is_none());
        assert!((o.font - 0.03).abs() < 1e-9);
        assert!(!o.reticle);
        let args: Vec<String> = ["-scalebar=600"].iter().map(|s| s.to_string()).collect();
        let o = options(&parse(&args).unwrap());
        assert_eq!(o.scalebar, Some(600.0));
        let args: Vec<String> = ["-scalebar=off"].iter().map(|s| s.to_string()).collect();
        assert!(!options(&parse(&args).unwrap()).scalebar_on);
        let args: Vec<String> = vec!["-not_an_option=1".to_string()];
        assert!(parse(&args).is_err());
    }

    #[test]
    fn a_line_of_the_catalogue_is_burnt_between_its_two_ends() {
        let mut line = object("", 179.9, 45.0);
        line.world_end = Some((180.1, 45.0));
        let burned = burn(&solved(200, 200), &[line], &BurnOptions::default()).unwrap();
        // Twenty pixels of segment across the middle of the frame, at the scale of the solution.
        assert!(ink(&burned) >= 15, "the segment is drawn: {} pixels", ink(&burned));
        assert!(burned.get(100, 100, 1).unwrap_or(0.0) > 0.05, "the segment crosses the centre");
    }
}
