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

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Image, Result};
use astrot_ops::mosaic::{Match, MosaicInput, build_mosaic};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MosaicParams {
    #[serde(default)]
    files: Vec<String>,
    #[serde(default = "default_out")]
    out: String,
    /// The frame the mosaic is projected on (`WCSMosaicDialog`), an index into `files`.
    #[serde(default)]
    reference: usize,
    /// Feathering distance of the frame edges, in pixels.
    #[serde(default = "default_feather")]
    feather: usize,
}

fn default_out() -> String {
    "mosaic.fit".into()
}

fn default_feather() -> usize {
    100
}

fn parse(args: &[String]) -> Result<Value> {
    let mut files = Vec::new();
    let mut out = default_out();
    let (mut reference, mut feather) = (0, default_feather());
    for a in args {
        if let Some(value) = a.strip_prefix("-out=") {
            out = value.to_string();
        } else if let Some(value) = a.strip_prefix("-reference=") {
            reference = crate::words::uint(value, "reference")? as usize;
        } else if let Some(value) = a.strip_prefix("-feather=") {
            feather = crate::words::uint(value, "feather")? as usize;
        } else if !a.starts_with('-') {
            files.push(a.clone());
        } else {
            return Err(Error::param("wcs_mosaic_builder", format!("unknown parameter {a}, aborting.")));
        }
    }
    if files.len() < 2 {
        return Err(Error::param("wcs_mosaic_builder", "at least two plate-solved FITS images are required"));
    }
    if reference >= files.len() {
        return Err(Error::param("wcs_mosaic_builder", format!("there is no frame {reference} to be the reference, aborting.")));
    }
    ser(&MosaicParams { files, out, reference, feather })
}

pub(super) fn is_wcs_card(key: &str) -> bool {
    let k = key.trim().to_ascii_uppercase();
    matches!(
        k.as_str(),
        "CRVAL1"
            | "CRVAL2"
            | "CRPIX1"
            | "CRPIX2"
            | "CD1_1"
            | "CD1_2"
            | "CD2_1"
            | "CD2_2"
            | "CDELT1"
            | "CDELT2"
            | "PC1_1"
            | "PC1_2"
            | "PC2_1"
            | "PC2_2"
            | "CROTA1"
            | "CROTA2"
            | "CTYPE1"
            | "CTYPE2"
            | "CUNIT1"
            | "CUNIT2"
            | "A_ORDER"
            | "B_ORDER"
            | "AP_ORDER"
            | "BP_ORDER"
    ) || k.starts_with("A_")
        || k.starts_with("B_")
        || k.starts_with("AP_")
        || k.starts_with("BP_")
}

/// The line of a frame: the gain of its channels and what was added to them, in units of 1/65535.
fn match_line(name: &str, m: &Match) -> String {
    let list = |of: fn(&[f64; 4]) -> String| m.channels.iter().map(of).collect::<Vec<_>>().join(" ");
    if m.overlaps == 0 {
        return format!("{name}: no overlap with the other frames, its level is left as it is");
    }
    let (gain, offset) = (list(|c| format!("{:.3}", c[0])), list(|c| format!("{:+.1}", c[1] * 65535.0)));
    format!("{name}: matched to the reference, gain {gain}, offset {offset}")
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MosaicParams = de(v)?;
    let wrong = |text: String| Error::param("wcs_mosaic_builder", text);
    let open = std::mem::take(&mut e.mosaic_frames);
    let from_files = open.is_empty();
    let (names, images): (Vec<String>, Vec<Image>) = if from_files {
        let paths: Vec<_> = p.files.iter().map(|name| e.image_path(name)).collect();
        let name = |p: &std::path::PathBuf| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
        let images = paths
            .iter()
            .zip(crate::parx::tasks(&paths, |path| astrot_io::load(path)))
            .map(|(path, read)| read.map_err(|err| wrong(format!("could not load {}: {err}", path.display()))))
            .collect::<Result<_>>()?;
        (paths.iter().map(name).collect(), images)
    } else {
        // the names the window gave them
        (p.files.clone(), open)
    };
    let inputs: Vec<MosaicInput> = names
        .iter()
        .zip(images)
        .map(|(name, image)| {
            let wcs = Wcs::from_meta(&image.meta).ok_or_else(|| wrong(format!("{name} has no valid WCS; plate-solve it first")))?;
            Ok(MosaicInput { image, wcs })
        })
        .collect::<Result<_>>()?;
    let output = build_mosaic(&inputs, p.reference, p.feather)?;
    let mut mosaic = output.image;
    // the header of the reference, with the solution of the mosaic
    if let Some(reference) = inputs.get(p.reference) {
        mosaic.meta.cards = reference.image.meta.cards.iter().filter(|c| !is_wcs_card(&c.key)).cloned().collect();
        mosaic.meta.row_order = reference.image.meta.row_order;
    }
    let count = inputs.len();
    drop(inputs);
    astrot_core::wcs::write(&mut mosaic.meta, &output.wcs);
    let mut out = Outcome::default();
    out.messages
        .extend(names.iter().zip(&output.matches).enumerate().filter(|(k, _)| *k != p.reference).map(|(_, (name, m))| match_line(name, m)));
    let (w, h, channels) = (mosaic.width(), mosaic.height(), mosaic.channels());
    if from_files {
        let path = super::io::as_format(e.resolve(&p.out), astrot_io::FileFormat::Fits, &e.fits_ext);
        astrot_io::save(&path, &mosaic, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })?;
        out.messages.push(format!("WCS mosaic: {count} frames combined into {} ({w}x{h}, {channels} channels)", path.display()));
    } else {
        out.messages.push(format!("WCS mosaic: {count} frames combined ({w}x{h}, {channels} channels)"));
        e.image = Some(mosaic);
    }
    Ok(out)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "wcs_mosaic_builder",
        // the mosaic tools of the suites are this one
        aliases: &["mosaic", "build_mosaic", "mosaicmaster"],
        usage: "wcs_mosaic_builder file1.fit file2.fit [...] [-out=mosaic.fit] [-reference=0] [-feather=100]",
        summary: "Combine plate-solved images into one sky-correct mosaic FITS",
        origins: &[Origin::Engine, Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::needless_borrows_for_generic_args)] // the assertions read the fixtures field by field
mod tests {
    use super::*;
    use astrot_core::CardValue;

    #[test]
    fn the_builder_requires_at_least_two_files() {
        let mut e = Engine::new();
        let err = e.exec_line("wcs_mosaic_builder only_one.fit").expect_err("needs two");
        assert!(err.to_string().contains("at least two"), "{err}");
    }

    /// Two flat frames of the same size, plate solved a few arc seconds apart.
    fn write_frames(dir: &std::path::Path, width: usize, height: usize) -> (String, String) {
        let mut names = Vec::new();
        for (name, value, shift) in [("a.fit", 0.2_f32, 0.0_f64), ("b.fit", 0.6, -8.0)] {
            let mut img = astrot_core::Image::filled(width, height, 1, value).unwrap();
            img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
            img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
            img.meta.set("CRVAL1", CardValue::Real(10.0 + shift / 3600.0), "");
            img.meta.set("CRVAL2", CardValue::Real(0.0), "");
            img.meta.set("CRPIX1", CardValue::Real(width as f64 / 2.0), "");
            img.meta.set("CRPIX2", CardValue::Real(height as f64 / 2.0), "");
            img.meta.set("CD1_1", CardValue::Real(-1.0 / 3600.0), "");
            img.meta.set("CD1_2", CardValue::Real(0.0), "");
            img.meta.set("CD2_1", CardValue::Real(0.0), "");
            img.meta.set("CD2_2", CardValue::Real(1.0 / 3600.0), "");
            astrot_io::save(
                dir.join(name),
                &img,
                &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() },
            )
            .unwrap();
            names.push(name.to_string());
        }
        (names[0].clone(), names[1].clone())
    }

    #[test]
    fn two_plate_solved_frames_are_combined_into_one_mosaic_file() {
        let dir = std::env::temp_dir().join(format!("astrot-mosaic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = write_frames(&dir, 16, 16);
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let outcome = e.exec_line(&format!("wcs_mosaic_builder {a} {b} -out=mosaic.fit")).unwrap();
        assert!(outcome.messages.iter().any(|m| m.contains("2 frames combined")), "{:?}", outcome.messages);
        let mosaic = astrot_io::load(&dir.join("mosaic.fit")).unwrap();
        assert_eq!(mosaic.channels(), 1);
        assert!(mosaic.width() > 16, "the mosaic spans both frames: {}", mosaic.width());
        assert_eq!(mosaic.height(), 16);
        assert_eq!(mosaic.meta.get_str("CTYPE1"), Some("RA---TAN"));
        assert!(Wcs::from_meta(&mosaic.meta).is_some(), "the mosaic is plate solved itself");
        // one frame on one side, the other on the other, and they fade into each other between
        let values: Vec<f32> = mosaic.data().to_vec();
        assert!(values.iter().any(|v| (*v - 0.2).abs() < 1e-4), "the first frame is in");
        assert!(values.iter().any(|v| (*v - 0.6).abs() < 1e-4), "the second frame is in");
        assert!(values.iter().any(|v| (*v - 0.4).abs() < 0.1), "the overlap is between them");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_without_a_plate_solve_is_refused() {
        let dir = std::env::temp_dir().join(format!("astrot-mosaic-wcs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut blind = astrot_core::Image::filled(8, 8, 1, 0.5).unwrap();
        astrot_io::save(
            dir.join("blind.fit"),
            &blind,
            &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() },
        )
        .unwrap();
        blind.meta = astrot_core::Metadata::default();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let err = e.exec_line("wcs_mosaic_builder blind.fit blind.fit").expect_err("no WCS").to_string();
        assert!(err.contains("no valid WCS"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_options_are_refused() {
        let mut e = Engine::new();
        let err = e.exec_line("wcs_mosaic_builder a.fit b.fit -bogus=1").expect_err("unknown");
        assert!(err.to_string().contains("unknown parameter"), "{err}");
    }

    #[test]
    fn the_mosaic_has_the_header_of_the_reference_and_a_plane_solution() {
        let dir = std::env::temp_dir().join(format!("astrot-mosaic-sip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = write_frames(&dir, 32, 32);
        let mut img_b = astrot_io::load(&dir.join(&b)).unwrap();
        img_b.meta.set("OBJECT", CardValue::Str("M42".into()), "");
        img_b.meta.set("CTYPE1", CardValue::Str("RA---TAN-SIP".into()), "");
        img_b.meta.set("CTYPE2", CardValue::Str("DEC--TAN-SIP".into()), "");
        img_b.meta.set("A_ORDER", CardValue::Int(2), "");
        img_b.meta.set("A_2_0", CardValue::Real(0.001), "");
        img_b.meta.set("B_ORDER", CardValue::Int(2), "");
        img_b.meta.set("B_0_2", CardValue::Real(-0.001), "");
        astrot_io::save(dir.join(&b), &img_b, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })
            .unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.exec_line(&format!("wcs_mosaic_builder {a} {b} -reference=1 -feather=8 -out=mosaic_sip.fit")).unwrap();
        let mosaic = astrot_io::load(&dir.join("mosaic_sip.fit")).unwrap();
        assert_eq!(mosaic.meta.get_str("OBJECT"), Some("M42"));
        assert_eq!(mosaic.meta.get_str("CTYPE1").map(str::trim), Some("RA---TAN"));
        assert_eq!(mosaic.meta.get_i64("A_ORDER"), None);
        assert!(mosaic.meta.get_f64("CD1_1").unwrap() < 0.0 && mosaic.meta.get_f64("CD2_2").unwrap() > 0.0, "not mirrored");
        let wcs = Wcs::from_meta(&mosaic.meta).unwrap();
        assert!(!wcs.has_distortion());
        // the open images are joined without files, and the mosaic is the current image
        e.mosaic_frames = [&a, &b].map(|n| astrot_io::load(dir.join(n)).unwrap()).to_vec();
        e.exec_json("wcs_mosaic_builder", &serde_json::json!({ "files": ["a", "b"], "reference": 1, "feather": 8 })).unwrap();
        assert!(e.mosaic_frames.is_empty());
        assert_eq!(e.image.as_ref().unwrap().data(), mosaic.data());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
