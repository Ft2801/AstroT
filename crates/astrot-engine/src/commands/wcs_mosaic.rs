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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use astrot_core::wcs::Wcs;
use astrot_core::{CardValue, Error, Image, Result};
use astrot_ops::mosaic::{MosaicInput, build_anchored_mosaic, build_mosaic};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MosaicParams {
    files: Vec<String>,
    out: String,
    /// The frame the mosaic is projected on (TStar `WCSMosaicDialog`), an index into `files`.
    #[serde(default)]
    reference: Option<usize>,
    /// Feathering distance of the frame edges, in pixels.
    #[serde(default)]
    feather: Option<usize>,
}

fn parse(args: &[String]) -> Result<Value> {
    let mut files = Vec::new();
    let mut out = "mosaic.fit".to_string();
    let (mut reference, mut feather) = (None, None);
    for a in args {
        if let Some(value) = a.strip_prefix("-out=") {
            out = value.to_string();
        } else if let Some(value) = a.strip_prefix("-reference=") {
            reference = Some(crate::words::uint(value, "reference")? as usize);
        } else if let Some(value) = a.strip_prefix("-feather=") {
            feather = Some(crate::words::uint(value, "feather")? as usize);
        } else if !a.starts_with('-') {
            files.push(a.clone());
        } else {
            return Err(Error::param("wcs_mosaic_builder", format!("unknown parameter {a}, aborting.")));
        }
    }
    if files.len() < 2 {
        return Err(Error::param("wcs_mosaic_builder", "at least two plate-solved FITS images are required"));
    }
    ser(&MosaicParams { files, out, reference, feather })
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MosaicParams = de(v)?;
    let mut inputs = Vec::with_capacity(p.files.len());
    for name in &p.files {
        let path = e.resolve(name);
        let img = astrot_io::load(&path)
            .map_err(|err| Error::param("wcs_mosaic_builder", format!("could not load {}: {err}", path.display())))?;
        let wcs = Wcs::from_meta(&img.meta)
            .ok_or_else(|| Error::param("wcs_mosaic_builder", format!("{} has no valid WCS; plate-solve it first", path.display())))?;
        let (w, h, ch) = (img.width(), img.height(), img.channels());
        let data: Vec<f32> = img.data().to_vec();
        inputs.push(MosaicInput { data, width: w, height: h, channels: ch, wcs });
    }
    // With a reference or a feathering distance the mosaic is TStar's, on the plane of the
    // reference frame; otherwise the frames are averaged on a plane centred on the field.
    let output = if p.reference.is_some() || p.feather.is_some() {
        build_anchored_mosaic(&inputs, p.reference.unwrap_or(0), p.feather.unwrap_or(100))?
    } else {
        build_mosaic(&inputs)?
    };
    let mut mosaic_img = Image::new(output.width, output.height, output.channels)?;
    mosaic_img.data_mut().copy_from_slice(&output.data);
    // Write the WCS of the mosaic into the metadata.
    mosaic_img.meta.set("CRVAL1", CardValue::Real(output.wcs.crval[0]), "");
    mosaic_img.meta.set("CRVAL2", CardValue::Real(output.wcs.crval[1]), "");
    mosaic_img.meta.set("CRPIX1", CardValue::Real(output.wcs.crpix[0]), "");
    mosaic_img.meta.set("CRPIX2", CardValue::Real(output.wcs.crpix[1]), "");
    mosaic_img.meta.set("CD1_1", CardValue::Real(output.wcs.cd[0]), "");
    mosaic_img.meta.set("CD1_2", CardValue::Real(output.wcs.cd[1]), "");
    mosaic_img.meta.set("CD2_1", CardValue::Real(output.wcs.cd[2]), "");
    mosaic_img.meta.set("CD2_2", CardValue::Real(output.wcs.cd[3]), "");
    mosaic_img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
    mosaic_img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
    let out_path = e.resolve(&p.out);
    astrot_io::save(&out_path, &mosaic_img, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })?;
    let covered = inputs.len();
    Ok(Outcome::msg(format!(
        "WCS mosaic: {} frames combined into {} ({}x{}, {} channels)",
        covered,
        out_path.display(),
        output.width,
        output.height,
        output.channels,
    )))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "wcs_mosaic_builder",
        // the mosaic tools of the suites are this one
        aliases: &["mosaic", "build_mosaic", "mosaicmaster", "surfacemosaic"],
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
        // both values are in the output: one frame on one side, the other on the other, the
        // shared part is their mean
        let values: Vec<f32> = mosaic.data().to_vec();
        assert!(values.iter().any(|v| (*v - 0.2).abs() < 1e-4), "the first frame is in");
        assert!(values.iter().any(|v| (*v - 0.6).abs() < 1e-4), "the second frame is in");
        assert!(values.iter().any(|v| (*v - 0.4).abs() < 1e-4), "the overlap is their mean");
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
}
