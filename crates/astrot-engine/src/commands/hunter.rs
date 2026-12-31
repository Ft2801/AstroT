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
// -----------------------------------------------------------------------------

//! Supernova and Asteroid Hunter: the pipeline of the reference window. Every frame is loaded and
//! binned, optionally cleaned of hot pixels, the search frames are star-aligned on the reference,
//! the background of every frame is removed, each search frame is put on the photometric system
//! of the reference by the flux ratio of its stars, and the difference is searched with a filter
//! matched to the PSF, the stars of the reference masked out.

use astrot_core::{Error, Image, Result};
use astrot_ops::hunter::{DetectParams, Detection, bin_image, cosmetic_correction, detect_on_diff, grayscale, make_diff, star_mask};
use astrot_register::atpmatch::Transformation;
use serde_json::{Value, json};

use super::process_dialogs::{align_to_reference, deinterleave, interleave, load_aux};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

const USAGE: &str = "supernova_scan -ref=<file> [<file> ...] [-search=<file,...>] [-cosmetic] [-noalign] [-noadbe] [-adbe_degree=2] \
[-norbf] [-sigma=5] [-minarea=5] [-maxdim=200] [-border=5] [-bin=2] [-psf=1.5] [-grow=4] [-csv=<file>] [-diff=<file>]";

fn parse_hunter(args: &[String]) -> Result<Value> {
    let mut v = json!({
        "ref_image": "", "search": "", "cosmetic": false, "align": true, "adbe": true, "adbe_degree": 2,
        "adbe_rbf": true, "k_sigma": 5.0, "min_area": 5, "max_dim": 200, "border": 5.0, "bin": 2,
        "psf_sigma": 1.5, "star_grow": 4, "csv": "", "diff": "",
    });
    let mut search: Vec<String> = Vec::new();
    for a in args {
        let num = |s: &str, k: &str| -> Result<f64> {
            s.trim().parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| Error::param(k, format!("{s} is not a number, aborting.")))
        };
        match a.as_str() {
            "-cosmetic" => v["cosmetic"] = json!(true),
            "-noalign" => v["align"] = json!(false),
            "-noadbe" => v["adbe"] = json!(false),
            "-norbf" => v["adbe_rbf"] = json!(false),
            _ => {
                if let Some((key, value)) = a.strip_prefix('-').and_then(|s| s.split_once('=')) {
                    match key {
                        "ref" => {
                            if value.is_empty() {
                                return Err(Error::param("ref", "the reference frame path cannot be empty, aborting."));
                            }
                            v["ref_image"] = json!(value);
                        }
                        "search" => {
                            for p in value.split(',') {
                                let p = p.trim();
                                if p.is_empty() {
                                    return Err(Error::param("search", "an empty search frame path has no meaning, aborting."));
                                }
                                search.push(p.to_string());
                            }
                        }
                        "adbe_degree" => v["adbe_degree"] = json!(num(value, key)?.round().clamp(1.0, 6.0) as i64),
                        "sigma" => v["k_sigma"] = json!(num(value, key)?.clamp(1.0, 50.0)),
                        "minarea" => v["min_area"] = json!(num(value, key)?.round().clamp(1.0, 1000.0) as i64),
                        "maxdim" => v["max_dim"] = json!(num(value, key)?.round().clamp(1.0, 5000.0) as i64),
                        "border" => v["border"] = json!(num(value, key)?.clamp(0.0, 25.0)),
                        "bin" => v["bin"] = json!(num(value, key)?.round().clamp(1.0, 8.0) as i64),
                        "psf" => v["psf_sigma"] = json!(num(value, key)?.clamp(0.0, 10.0)),
                        "grow" => v["star_grow"] = json!(num(value, key)?.round().clamp(0.0, 50.0) as i64),
                        "csv" => v["csv"] = json!(value),
                        "diff" => v["diff"] = json!(value),
                        _ => return Err(Error::param("option", format!("unknown option {a}, aborting."))),
                    }
                } else if a.starts_with('-') {
                    return Err(Error::param("option", format!("unknown option {a}, aborting.")));
                } else {
                    search.push(a.clone());
                }
            }
        }
    }
    v["search"] = json!(search.join(","));
    Ok(v)
}

fn get_f(p: &Value, k: &str, d: f64) -> f64 {
    p.get(k).and_then(Value::as_f64).unwrap_or(d)
}

fn get_b(p: &Value, k: &str, d: bool) -> bool {
    p.get(k).and_then(Value::as_bool).unwrap_or(d)
}

/// Background removal of one frame with the automatic extraction of the suite.
fn remove_background(img: &Image, degree: i32, rbf: bool) -> Result<Image> {
    let opts = astrot_ops::AbeOptions { degree, samples: 20, down: 4, patch: 5, rbf, smooth: 1.0, normalize: true, show_background: false };
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let mut data = interleave(img);
    if !astrot_ops::abe_with(&mut data, w, h, c, &opts, &[]) {
        return Ok(img.clone());
    }
    img.with_data(w, h, c, deinterleave(&data, w * h, c))
}

fn csv_of(rows: &[(String, Vec<Detection>)]) -> String {
    let mut s = String::from("image,min_x,min_y,max_x,max_y,area,cx,cy,peak_sigma,raw_sigma\n");
    for (name, dets) in rows {
        for d in dets {
            s.push_str(&format!(
                "{name},{},{},{},{},{},{},{},{},{}\n",
                d.min_x, d.min_y, d.max_x, d.max_y, d.area, d.cx, d.cy, d.peak_sigma, d.raw_sigma
            ));
        }
    }
    s
}

fn exec_hunter(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let ref_path = p.get("ref_image").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    if ref_path.is_empty() {
        return Err(Error::param("ref", "the reference frame must be given with -ref=<file>, aborting."));
    }
    let names: Vec<String> = p
        .get("search")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    let bin = get_f(p, "bin", 2.0).max(1.0) as usize;
    let cosmetic = get_b(p, "cosmetic", false);
    // the reference reads every frame top down; places and the difference go back to the rows of
    // the reference frame
    let prep = |mut img: Image| -> Image {
        if !img.meta.display_top_down && super::top_down::reference_flips(&img) {
            super::top_down::enter(&mut img, None);
        }
        let mut out = bin_image(&img, bin);
        if cosmetic {
            cosmetic_correction(&mut out, 5.0, 5.0, 5.0);
        }
        out
    };
    let reference = load_aux(e, &ref_path)?;
    let bottom_up = !reference.meta.display_top_down && super::top_down::reference_flips(&reference);
    let mut reference = prep(reference);
    // Without search files the current image is the frame searched.
    let mut frames: Vec<(String, Image)> = Vec::new();
    if names.is_empty() {
        frames.push(("(current image)".to_string(), prep(e.image()?.clone())));
    } else {
        for (n, frame) in names.iter().zip(crate::parx::tasks(&names, |n| load_aux(e, n).map(prep))) {
            frames.push((n.clone(), frame?));
        }
    }
    let mut lines = vec!["Supernova and Asteroid Hunter".to_string(), format!("Reference: {ref_path}")];
    if get_b(p, "align", true) {
        for (name, img) in frames.iter_mut() {
            let (aligned, _, _) = align_to_reference(e, &reference, img, Transformation::Similarity, 1.0, "supernova_scan")
                .map_err(|err| Error::message(format!("{name}: star alignment failed: {err}")))?;
            *img = aligned;
        }
    }
    if get_b(p, "adbe", true) {
        let degree = get_f(p, "adbe_degree", 2.0) as i32;
        let rbf = get_b(p, "adbe_rbf", true);
        reference = remove_background(&reference, degree, rbf)?;
        let flat = crate::parx::tasks(&frames, |(_, img)| remove_background(img, degree, rbf));
        for ((_, img), flat) in frames.iter_mut().zip(flat) {
            *img = flat?;
        }
    }
    let (w, h) = (reference.width(), reference.height());
    let ref_gray = grayscale(&reference);
    let stars = star_mask(&ref_gray, 10.0);
    let aperture = ((6.0 / bin as f64).round_ties_even() as i64).max(3);
    let params = DetectParams {
        k_sigma: get_f(p, "k_sigma", 5.0),
        min_area: get_f(p, "min_area", 5.0) as usize,
        max_dim: get_f(p, "max_dim", 200.0) as usize,
        border_frac: (get_f(p, "border", 5.0) / 100.0).max(0.0),
        star_grow_px: get_f(p, "star_grow", 4.0) as usize,
        psf_sigma: get_f(p, "psf_sigma", 1.5),
    };
    let mut rows: Vec<(String, Vec<Detection>)> = Vec::new();
    let mut total = 0usize;
    let diff_out = p.get("diff").and_then(Value::as_str).unwrap_or_default().to_string();
    for (k, (name, img)) in frames.iter().enumerate() {
        if img.width() != w || img.height() != h {
            return Err(Error::message(format!(
                "{name}: frame size {}x{} does not match the reference {w}x{h}: enable the alignment, aborting.",
                img.width(),
                img.height()
            )));
        }
        let gray = grayscale(img);
        let (diff, valid, sigma, info) = make_diff(&gray, &ref_gray, w, h, aperture);
        if k == 0 && !diff_out.is_empty() {
            let mut d = Image::from_planar(w, h, 1, diff.clone())?;
            if bottom_up {
                astrot_ops::mirror_x(&mut d);
                d.meta.display_top_down = false;
                d.meta.set("ROWORDER", astrot_core::CardValue::Str("BOTTOM-UP".into()), "Order of the rows in image array");
            }
            let mut path = e.resolve(&diff_out);
            if path.extension().is_none() {
                path.set_extension(&e.fits_ext);
            }
            astrot_io::save_as_shown(path, &d, &astrot_io::SaveOptions::default())?;
        }
        let mut dets = detect_on_diff(&diff, &valid, sigma, &stars, w, h, &params);
        if bottom_up {
            for d in &mut dets {
                let (lo, hi) = (d.min_y, d.max_y);
                d.cy = h as f64 - 1.0 - d.cy;
                d.min_y = h - 1 - hi;
                d.max_y = h - 1 - lo;
            }
        }
        total += dets.len();
        lines.push(format!(
            "Image: {name}  gain={:.4} ({}, {} stars)  sigma_diff={:.3e}  detections: {}",
            info.gain,
            info.method,
            info.n_stars,
            sigma,
            dets.len()
        ));
        for d in &dets {
            lines.push(format!(
                "  ({:.1}, {:.1})  box ({}, {})-({}, {})  area {}  peak {:.1} sigma",
                d.cx, d.cy, d.min_x, d.min_y, d.max_x, d.max_y, d.area, d.peak_sigma
            ));
        }
        rows.push((name.clone(), dets));
    }
    let csv = p.get("csv").and_then(Value::as_str).unwrap_or_default();
    if !csv.is_empty() {
        let path = e.resolve(csv);
        astrot_core::atomic::save(&path, csv_of(&rows)).map_err(|err| Error::Io { path, source: err })?;
    }
    lines.push(format!("Supernova and Asteroid Hunter: {total} detection(s) over {} search frame(s)", rows.len()));
    Ok(Outcome { messages: lines, data: None })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "supernova_scan",
        aliases: &["supernova_hunter", "supernovahunter"],
        usage: USAGE,
        summary: "Supernova and Asteroid Hunter: transient and moving objects in the difference of search frames and a reference",
        origins: &[Origin::Toolkit],
        needs_image: false,
        records_history: false,
        parse: parse_hunter,
        exec: exec_hunter,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_full_form() {
        let v = parse_hunter(&[
            "-ref=a.fit".to_string(),
            "-cosmetic".to_string(),
            "-noalign".to_string(),
            "-sigma=4".to_string(),
            "-bin=1".to_string(),
            "b.fit".to_string(),
            "-search=c.fit,d.fit".to_string(),
        ])
        .unwrap();
        assert_eq!(v["ref_image"], json!("a.fit"));
        assert_eq!(v["cosmetic"], json!(true));
        assert_eq!(v["align"], json!(false));
        assert_eq!(v["k_sigma"], json!(4.0));
        assert_eq!(v["bin"], json!(1));
        assert_eq!(v["search"], json!("b.fit,c.fit,d.fit"));
    }

    #[test]
    fn rejects_bad_arguments() {
        assert!(parse_hunter(&["-ref=".to_string()]).is_err());
        assert!(parse_hunter(&["-sigma=nope".to_string()]).is_err());
        assert!(parse_hunter(&["-unknown".to_string()]).is_err());
        assert!(parse_hunter(&["-search=".to_string()]).is_err());
    }
}
