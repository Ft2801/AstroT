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

use std::time::Duration;

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The transfer timeout of the reference (`setTransferTimeout(60000)`).
const TIMEOUT: Duration = Duration::from_secs(60);
/// `CBEDialog::onHiPSImageReady`: the cap on the grid of the reprojection.
const MAX_ALIGN_DIM: usize = 2048;

const USAGE: &str = "hips_fetch -hips=<survey> -out=<file>";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct HipsParams {
    /// The survey: an identifier of `astrot_net::hips::survey` or its label in the combo.
    hips: String,
    /// Where the aligned reference is written.
    out: String,
}

/// The identifier of a survey, accepting the label of the combo as the dialog stores it.
fn survey_id(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(id) = astrot_net::hips::survey::id_of(text) {
        return Some(id.to_string());
    }
    let known = astrot_net::hips::survey::ALL.iter().any(|(_, id)| *id == text);
    known.then(|| text.to_string())
}

fn parse_hips_fetch(args: &[String]) -> Result<Value> {
    let mut p = HipsParams::default();
    for a in args {
        let Some(opt) = a.strip_prefix('-') else {
            return Err(Error::param("arguments", format!("Unexpected argument {a}, aborting.")));
        };
        let Some((key, val)) = opt.split_once('=') else {
            return Err(Error::param("arguments", format!("{a} needs a value, aborting.")));
        };
        match key {
            "hips" => p.hips = val.to_string(),
            "out" => p.out = val.to_string(),
            _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if p.hips.trim().is_empty() {
        return Err(words::usage_err(USAGE));
    }
    ser(&p)
}

/// The position angle of the solution, in degrees east of north, normalized to (-180, 180], as
/// `WCSUtils::positionAngle` computes it: the angle of the image `Y` axis, which is `atan2` of the
/// second column of the matrix. The reference keeps its own matrix with the `Y` column negated and
/// restores the FITS signs before the angle, so the two agree on the same data.
fn position_angle(wcs: &Wcs) -> f64 {
    let pa = wcs.cd[1].atan2(wcs.cd[3]).to_degrees();
    let mut pa = pa;
    while pa > 180.0 {
        pa -= 360.0;
    }
    while pa <= -180.0 {
        pa += 360.0;
    }
    pa
}

/// Whether the frame is mirrored in the sense of `WCSUtils::isParityFlipped`: the reference
/// stores the matrix with the `Y` column negated, so the sign of the determinant it tests is the
/// opposite of the FITS one, and a positive determinant here is a mirrored frame.
fn parity_flipped(wcs: &Wcs) -> bool {
    wcs.cd[0] * wcs.cd[3] - wcs.cd[1] * wcs.cd[2] > 0.0
}

/// The average pixel scale of the solution, in arc seconds per pixel (`WCSUtils::pixelScale`).
fn average_scale(wcs: &Wcs) -> f64 {
    let first = wcs.cd[0].hypot(wcs.cd[2]);
    let second = wcs.cd[1].hypot(wcs.cd[3]);
    (first + second) / 2.0 * 3600.0
}

/// The reference of the field of the active frame: downloaded, checked and reprojected onto the
/// grid of the target. The messages the dialog logs come back with the image.
pub(super) fn reference_for(e: &Engine, survey: &str) -> Result<(Image, Vec<String>)> {
    let target = e.image()?;
    let wcs = Wcs::from_meta(&target.meta)
        .ok_or_else(|| Error::param("hips_fetch", "Image must be Plate Solved before using Catalog Background Extraction."))?;
    let det = wcs.cd[0] * wcs.cd[3] - wcs.cd[1] * wcs.cd[2];
    if !det.is_finite() || det.abs() <= 1e-20 {
        return Err(Error::param("hips_fetch", "the CD matrix of the image is degenerate, plate solve it again"));
    }
    let scale = average_scale(&wcs);
    let fov_x = target.width() as f64 * scale / 3600.0;
    let fov_y = target.height() as f64 * scale / 3600.0;
    let angle = position_angle(&wcs);
    let flipped = parity_flipped(&wcs);
    let (cutout, warning) =
        astrot_net::hips::Cutout::for_field(survey, wcs.crval[0], wcs.crval[1], fov_x, fov_y, target.width(), target.height(), angle);
    let mut messages = vec!["Requesting reference survey from HiPS...".to_string()];
    if survey == astrot_net::hips::survey::NSNS_CONTINUUM {
        messages.push("Northern Sky Narrowband Survey DR0.2 by Stefan Ziegenbalg, CC BY-NC-SA 4.0 (non-commercial use)".to_string());
    }
    messages.push(format!(
        "HiPS request: {}x{} px, FoV={:.4} deg ({:.4} degx{:.4} deg), rot={:.1} deg, parity={}",
        cutout.width,
        cutout.height,
        cutout.fov,
        fov_x,
        fov_y,
        angle,
        if flipped { "flipped" } else { "normal" }
    ));
    if flipped || angle.abs() > 10.0 {
        messages.push("  (non-standard orientation -- ensure image has been recently plate-solved)".to_string());
    }
    if let Some(warning) = warning {
        messages.push(warning);
    }
    // The session may redirect the service and the folder of the cache: a mirror of hips2fits for
    // an institution that serves one, and a folder on a disk that is not the home directory. The
    // tests of the command point both at the loopback server and at a temporary folder.
    let endpoint =
        e.prefs.get("hips.endpoint").filter(|v| !v.trim().is_empty()).map(String::as_str).unwrap_or(astrot_net::hips::ENDPOINT).to_string();
    let cache_dir = e
        .prefs
        .get("hips.cache_dir")
        .filter(|v| !v.trim().is_empty())
        .map_or_else(astrot_net::hips::Cache::default_dir, std::path::PathBuf::from);
    let cache = astrot_net::hips::Cache::new(cache_dir);
    let path = cache.file_from(&endpoint, &cutout, TIMEOUT).map_err(|err| Error::param("hips_fetch", err))?;
    let reference = match astrot_io::load(&path) {
        Ok(image) => image,
        Err(err) => {
            // The answer on disk is not a FITS: drop it so the next run downloads it again.
            cache.forget(&cutout);
            return Err(Error::param("hips_fetch", format!("Failed to parse downloaded FITS: {err}")));
        }
    };
    messages.push(format!(
        "Reference received ({}x{}, {}ch). Aligning reference image exactly to target WCS...",
        reference.width(),
        reference.height(),
        reference.channels()
    ));
    let reference_wcs = Wcs::from_meta(&reference.meta)
        .ok_or_else(|| Error::param("hips_fetch", "the downloaded cutout carries no solution, the survey cannot be aligned"))?;
    let aligned = astrot_ops::cbe::align_reference_to_target(target, &wcs, &reference, &reference_wcs, MAX_ALIGN_DIM)?;
    messages.push(format!("Reference aligned to {}x{}", aligned.width(), aligned.height()));
    Ok((aligned, messages))
}

fn exec_hips_fetch(e: &mut Engine, v: &Value) -> Result<Outcome> {
    e.require_online("hips_fetch")?;
    let p: HipsParams = de(v)?;
    let survey = survey_id(&p.hips).ok_or_else(|| Error::param("hips", format!("-hips={}, it is one of {}", p.hips, labels())))?;
    if p.out.trim().is_empty() {
        return Err(Error::param("out", "no output file selected, aborting."));
    }
    let (reference, messages) = reference_for(e, &survey)?;
    let path = e.resolve(&p.out);
    astrot_io::save(&path, &reference, &astrot_io::SaveOptions { sample: e.save_format, ..Default::default() })?;
    let mut outcome = Outcome::default();
    outcome.messages.extend(messages);
    outcome.messages.push(format!("Survey reference written to {}", path.display()));
    Ok(outcome)
}

/// The labels of the combo, for the refusal message.
fn labels() -> String {
    astrot_net::hips::survey::ALL.iter().map(|(label, _)| *label).collect::<Vec<_>>().join(", ")
}

/// The parameters of the command, with the combo of the dialog.
pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "hips_fetch",
            aliases: &["hips"],
            usage: USAGE,
            summary: "CBE: download a HiPS survey cutout of the field and align it to the active frame",
            origins: &[Origin::Application],
            needs_image: true,
            records_history: false,
            parse: parse_hips_fetch,
            exec: exec_hips_fetch,
            params: &[],
        },
        CommandSpec {
            name: "hips_clear_cache",
            aliases: &["clear_hips_cache"],
            usage: "hips_clear_cache",
            summary: "Empty the folder of the HiPS reference images, as the Clear Cache button of the CBE dialog does",
            origins: &[Origin::Application],
            needs_image: false,
            records_history: false,
            parse: |_| Ok(serde_json::json!({})),
            exec: exec_hips_clear_cache,
            params: &[],
        },
    ]
}

fn exec_hips_clear_cache(e: &mut Engine, _: &Value) -> Result<Outcome> {
    let cache_dir = e
        .prefs
        .get("hips.cache_dir")
        .filter(|v| !v.trim().is_empty())
        .map_or_else(astrot_net::hips::Cache::default_dir, std::path::PathBuf::from);
    let cache = astrot_net::hips::Cache::new(cache_dir);
    let entries = cache.entries().len();
    cache.clear();
    Ok(Outcome::msg(format!("Reference image cache emptied: {entries} file(s) removed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_combo_identifiers_and_labels_are_both_accepted() {
        assert_eq!(survey_id("DSS2 red").as_deref(), Some(astrot_net::hips::survey::DSS2_RED));
        assert_eq!(survey_id("CDS/P/DSS2/red").as_deref(), Some(astrot_net::hips::survey::DSS2_RED));
        assert_eq!(survey_id("CDS/P/unknown"), None);
        assert_eq!(survey_id(""), None);
    }

    #[test]
    fn the_angle_and_the_parity_follow_the_reference_utilities() {
        let scale = 1.0 / 3600.0;
        // North up, east left: the Y axis points north, so the position angle is zero.
        let north_up = Wcs {
            crval: [10.0, 20.0],
            crpix: [1.0, 1.0],
            cd: [-scale, 0.0, 0.0, scale],
            sip_a: vec![],
            sip_b: vec![],
            sip_ap: vec![],
            sip_bp: vec![],
        };
        assert_eq!(position_angle(&north_up), 0.0);
        assert!(!parity_flipped(&north_up), "the standard orientation is not mirrored");
        assert!((average_scale(&north_up) - 1.0).abs() < 1e-9);
        // A quarter turn: the Y axis points east, so the angle is a right angle east of north.
        let turned = Wcs { cd: [0.0, scale, scale, 0.0], ..north_up.clone() };
        assert!((position_angle(&turned) - 90.0).abs() < 1e-9, "{}", position_angle(&turned));
        // The mirrored frame has the opposite determinant.
        let mirrored = Wcs { cd: [scale, 0.0, 0.0, scale], ..north_up.clone() };
        assert!(parity_flipped(&mirrored));
    }

    fn wcs_frame(w: usize, h: usize, level: f32) -> Image {
        let mut img = Image::filled(w, h, 1, level).expect("a frame");
        let s = 1.0 / 3600.0;
        img.meta.set("CTYPE1", astrot_core::CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", astrot_core::CardValue::Str("DEC--TAN".into()), "");
        img.meta.set("CRPIX1", astrot_core::CardValue::Real(w as f64 / 2.0 + 0.5), "");
        img.meta.set("CRPIX2", astrot_core::CardValue::Real(h as f64 / 2.0 + 0.5), "");
        img.meta.set("CRVAL1", astrot_core::CardValue::Real(180.0), "");
        img.meta.set("CRVAL2", astrot_core::CardValue::Real(45.0), "");
        img.meta.set("CD1_1", astrot_core::CardValue::Real(-s), "");
        img.meta.set("CD1_2", astrot_core::CardValue::Real(0.0), "");
        img.meta.set("CD2_1", astrot_core::CardValue::Real(0.0), "");
        img.meta.set("CD2_2", astrot_core::CardValue::Real(s), "");
        img
    }

    /// One TCP answer with `body`, and the endpoint the engine should ask for it.
    fn serve_once(body: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("the address").port();
        let handle = std::thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request);
                let mut response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/fits\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                response.extend_from_slice(&body);
                let _ = socket.write_all(&response);
            }
        });
        (format!("http://127.0.0.1:{port}/hips2fits"), handle)
    }

    fn fits_bytes(img: &Image, dir: &std::path::Path, name: &str) -> Vec<u8> {
        let path = dir.join(name);
        astrot_io::save(&path, img, &astrot_io::SaveOptions::default()).expect("the sample FITS");
        std::fs::read(&path).expect("the bytes of the sample")
    }

    #[test]
    fn the_leftover_survey_of_the_dialog_is_downloaded_aligned_and_written() {
        let dir = std::env::temp_dir().join(format!("astrot_hips_cmd_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cache")).expect("the folder");
        let (w, h) = (24usize, 16usize);
        let target = wcs_frame(w, h, 0.2);
        let cutout = wcs_frame(w, h, 0.5);
        let body = fits_bytes(&cutout, &dir, "cutout.fit");
        let (endpoint, server) = serve_once(body);
        let mut e = Engine::new();
        e.online = true; // the test serves the survey from a local endpoint, not from the internet
        e.cwd = dir.clone();
        e.image = Some(target);
        e.prefs.insert("hips.endpoint".into(), endpoint);
        e.prefs.insert("hips.cache_dir".into(), dir.join("cache").to_string_lossy().into_owned());
        let out = exec_hips_fetch(&mut e, &json!({ "hips": "DSS2 red", "out": "ref.fit" })).expect("the reference");
        server.join().expect("the server thread");
        let request = out.messages.iter().find(|m| m.starts_with("HiPS request:")).expect("the request line");
        assert!(request.contains("48x32 px"), "{request}");
        assert!(request.contains("parity=normal"), "{request}");
        assert!(out.messages.iter().any(|m| m.starts_with("Reference received (24x16")));
        let written = astrot_io::load(dir.join("ref.fit")).expect("the written reference");
        assert_eq!((written.width(), written.height()), (w, h));
        let centre = written.get(w / 2, h / 2, 0).unwrap_or(f32::NAN);
        assert!((centre - 0.5).abs() < 1e-6, "the cutout is reprojected as it is: {centre}");
        let wcs = Wcs::from_meta(&written.meta).expect("the grid of the target");
        assert_eq!(wcs.crval, [180.0, 45.0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cbe_command_takes_the_reference_from_the_survey() {
        let dir = std::env::temp_dir().join(format!("astrot_hips_cbe_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cache")).expect("the folder");
        let (w, h) = (20usize, 12usize);
        let mut target = wcs_frame(w, h, 0.0);
        for y in 0..h {
            for x in 0..w {
                let _ = target.set(x, y, 0, 0.1 + 0.01 * x as f32);
            }
        }
        let cutout = wcs_frame(w, h, 0.4);
        let body = fits_bytes(&cutout, &dir, "cutout.fit");
        let (endpoint, server) = serve_once(body);
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(target);
        e.prefs.insert("hips.endpoint".into(), endpoint);
        e.prefs.insert("hips.cache_dir".into(), dir.join("cache").to_string_lossy().into_owned());
        let out = super::super::cbe::exec_cbe_for_test(
            &mut e,
            &json!({ "reference": "", "survey": "CDS/P/DSS2/red", "gradient": false, "protect_stars": false, "flip_h": false, "flip_v": false, "rotate": 0.0 }),
        )
        .expect("the extraction against the survey");
        server.join().expect("the server thread");
        assert!(out.messages.iter().any(|m| m.contains("Requesting reference survey")), "{:?}", out.messages);
        assert!(out.messages.iter().any(|m| m.contains("the CDS/P/DSS2/red survey")), "{:?}", out.messages);
        let img = e.image().expect("the image");
        let left = img.get(0, 0, 0).unwrap_or(f32::NAN);
        let right = img.get(w - 1, 0, 0).unwrap_or(f32::NAN);
        assert!((right - left).abs() < 0.05, "the linear gradient is flattened: {left} against {right}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_command_needs_a_survey_and_an_output() {
        assert!(parse_hips_fetch(&args(&[])).is_err());
        assert!(parse_hips_fetch(&args(&["-hips=DSS2 red"])).is_ok());
        let v = parse_hips_fetch(&args(&["-hips=DSS2 red", "-out=ref.fit"])).unwrap_or_default();
        assert_eq!(v["out"], "ref.fit");
        assert!(parse_hips_fetch(&args(&["-hips=DSS2 red", "-bogus=1"])).is_err());
        assert!(parse_hips_fetch(&args(&["DSS2 red"])).is_err());
        // The executor refuses an empty output and an unknown survey before touching the network.
        let mut e = Engine::new();
        assert!(exec_hips_fetch(&mut e, &json!({ "hips": "DSS2 red", "out": "" })).is_err());
        assert!(exec_hips_fetch(&mut e, &json!({ "hips": "CDS/P/none", "out": "ref.fit" })).is_err());
        // No image at all: the reference cannot be shaped.
        assert!(exec_hips_fetch(&mut e, &json!({ "hips": "DSS2 red", "out": "ref.fit" })).is_err());
    }
}
