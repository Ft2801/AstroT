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

use astrot_core::{Error, Image, Result};
use astrot_ops::convo::{LarsonOperator, larson_sekanina, psf_kernel_image, van_cittert};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PsfParams {
    radius: f64,
    kurtosis: f64,
    aspect: f64,
    rotation: f64,
    out: String,
}

fn parse_psf_kernel(args: &[String]) -> Result<Value> {
    let mut p = PsfParams { radius: 3.0, kurtosis: 2.0, aspect: 1.0, rotation: 0.0, out: String::new() };
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !matches!(key, "radius" | "kurtosis" | "aspect" | "rotation" | "out") {
                return Err(Error::param("psf_kernel", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    if let Some(v) = words::opt(args, "radius") {
        p.radius = v.parse().map_err(|_| Error::param("psf_kernel", "Bad value for -radius"))?;
    }
    if let Some(v) = words::opt(args, "kurtosis") {
        p.kurtosis = v.parse().map_err(|_| Error::param("psf_kernel", "Bad value for -kurtosis"))?;
    }
    if let Some(v) = words::opt(args, "aspect") {
        p.aspect = v.parse().map_err(|_| Error::param("psf_kernel", "Bad value for -aspect"))?;
    }
    if let Some(v) = words::opt(args, "rotation") {
        p.rotation = v.parse().map_err(|_| Error::param("psf_kernel", "Bad value for -rotation"))?;
    }
    p.out = words::opt(args, "out")
        .or_else(|| words::positionals(args).first().copied())
        .ok_or_else(|| Error::param("psf_kernel", "A name for the kernel is required: psf_kernel <psf.fit> [-radius=3]"))?
        .to_string();
    if p.radius <= 0.0 || p.aspect <= 0.0 || p.kurtosis <= 0.0 {
        return Err(Error::param("psf_kernel", "Radius, kurtosis and aspect must be positive, aborting."));
    }
    ser(&p)
}

fn exec_psf_kernel(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PsfParams = de(v)?;
    let img = psf_kernel_image(p.radius, p.kurtosis, p.aspect, p.rotation)?;
    let (psf, size) = (img.data(), img.width());
    let path = super::io::as_format(e.resolve(&p.out), astrot_io::FileFormat::Fits, &e.fits_ext);
    astrot_io::save(&path, &img, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })?;
    let total: f64 = psf.iter().map(|v| f64::from(*v)).sum();
    Ok(Outcome {
        messages: vec![format!("PSF kernel written: {} ({size} x {size}, sum {total:.6})", path.display())],
        data: Some(json!({"file": path.display().to_string(), "size": size, "sum": total, "radius": p.radius})),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VcParams {
    iterations: usize,
    relax: f64,
}

pub(crate) fn parse_vancittert(args: &[String]) -> Result<Value> {
    // Van Cittert adds `relax * (observed - blurred)` to the estimate every iteration, so a
    // relaxation of zero leaves the frame exactly as it came in: the default is the full step.
    let mut p = VcParams { iterations: 10, relax: 1.0 };
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !matches!(key, "iterations" | "relax") {
                return Err(Error::param("vancittert", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    if let Some(v) = words::opt(args, "iterations") {
        p.iterations = v.parse().map_err(|_| Error::param("vancittert", "Bad value for -iterations"))?;
    }
    if let Some(v) = words::opt(args, "relax") {
        p.relax = v.parse().map_err(|_| Error::param("vancittert", "Bad value for -relax"))?;
    }
    if p.iterations == 0 || !(p.relax > 0.0 && p.relax <= 1.0) {
        return Err(Error::param("vancittert", "The iterations must be at least one and the relaxation within 0 and 1, aborting."));
    }
    ser(&p)
}

pub(crate) fn exec_vancittert(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: VcParams = de(v)?;
    // The restoration follows the PSF the frame carries: the kernel the tool was given, the one
    // of the stars of the frame, or the fixed Gaussian of the plain kernel when there is none.
    if e.kernel.is_some() || !e.stars.is_empty() {
        let (kernel, mut messages) = super::sequence_tools::oriented_kernel_public(e, None, None)?;
        super::sequence_tools::apply_deconvolution_public(e, &kernel, "vancittert", |plane, width, height, psf, size| {
            astrot_ops::deconvolution::vancittert_plane(plane, width, height, psf, size, p.iterations, p.relax)
        })?;
        e.kernel = Some(kernel);
        messages.push(format!("Van Cittert restoration: {} iterations, relaxation {:.2}, with the PSF of the tool", p.iterations, p.relax));
        let mut out = Outcome::default();
        out.messages.extend(messages);
        out.data = Some(json!({ "iterations": p.iterations, "relax": p.relax }));
        return Ok(out);
    }
    let img = e.image()?.clone();
    let out = van_cittert(&img, p.iterations, p.relax)?;
    *e.image_mut()? = out;
    Ok(Outcome {
        messages: vec![format!("Van Cittert restoration: {} iterations, relaxation {:.2}", p.iterations, p.relax)],
        data: Some(json!({"iterations": p.iterations, "relax": p.relax})),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LarsonParams {
    center: Option<(f64, f64)>,
    radial: f64,
    angular: f64,
    divide: bool,
    /// How the gradient meets the image: `softlight`, `screen` or `none` (the gradient alone)
    #[serde(default = "softlight")]
    blend: String,
    #[serde(default = "full")]
    strength: f64,
}

fn softlight() -> String {
    "softlight".into()
}

fn full() -> f64 {
    1.0
}

/// The Strength of the window: the share of the result over the frame it started from.
pub(super) fn apply_strength(img: &mut Image, before: &[f32], strength: f64) {
    if strength >= 1.0 || img.data().len() != before.len() {
        return;
    }
    let (s, k) = (strength.max(0.0) as f32, (1.0 - strength.max(0.0)) as f32);
    crate::parx::each_mut_zip(img.data_mut(), before, |v, b| *v = *v * s + k * *b);
}

fn parse_larsen(args: &[String]) -> Result<Value> {
    let mut p = LarsonParams { center: None, radial: 0.0, angular: 1.0, divide: false, blend: softlight(), strength: 1.0 };
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !matches!(key, "center" | "radial" | "angular" | "divide" | "blend" | "strength") {
                return Err(Error::param("larsen", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    if let Some(v) = words::opt(args, "center") {
        let (a, b) = v.split_once(',').ok_or_else(|| Error::param("larsen", "-center takes two values separated by a comma"))?;
        p.center = Some((
            a.trim().parse().map_err(|_| Error::param("larsen", "Bad number in -center"))?,
            b.trim().parse().map_err(|_| Error::param("larsen", "Bad number in -center"))?,
        ));
    }
    if let Some(v) = words::opt(args, "radial") {
        p.radial = v.parse().map_err(|_| Error::param("larsen", "Bad value for -radial"))?;
    }
    if let Some(v) = words::opt(args, "angular") {
        p.angular = v.parse().map_err(|_| Error::param("larsen", "Bad value for -angular"))?;
    }
    p.divide = words::flag(args, "divide");
    if let Some(v) = words::opt(args, "blend") {
        p.blend = match v.to_ascii_lowercase().as_str() {
            b @ ("softlight" | "screen" | "none") => b.to_string(),
            other => return Err(Error::param("blend", format!("unknown blend {other} (softlight, screen, none)"))),
        };
    }
    if let Some(v) = words::opt(args, "strength") {
        p.strength = words::num(v, "strength")?;
    }
    if p.angular <= 0.0 || p.angular > 360.0 {
        return Err(Error::param("larsen", "The angular step must be within 0 and 360 degrees, aborting."));
    }
    ser(&p)
}

pub(super) fn exec_larsen(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: LarsonParams = de(v)?;
    let img = e.image()?.clone();
    // The command takes the centre as x, y; the gradient kernel of the reference works with
    // (y, x). Without one the middle of the frame is used, as the dialog starts.
    // `0,0` is the start value of the window and stands for the middle too.
    let (cx, cy) = p.center.filter(|c| *c != (0.0, 0.0)).unwrap_or((img.width() as f64 / 2.0, img.height() as f64 / 2.0));
    let center = (cy, cx);
    let operator = if p.divide { LarsonOperator::Divide } else { LarsonOperator::Subtract };
    let out = larson_sekanina(&img, center, if p.radial > 0.0 { Some(p.radial) } else { None }, p.angular, operator)?;
    if p.blend == "none" {
        *e.image_mut()? = out;
    } else {
        // The gradient of the luminance over every channel of the image.
        let grad = out.plane(0).unwrap_or(&[]).to_vec();
        let screen = p.blend == "screen";
        let dst = e.image_mut()?;
        for plane in dst.planes_mut() {
            crate::parx::each_mut_zip(plane, &grad[..], |a, b| {
                let c = if screen { *a + *b - *a * *b } else { (1.0 - 2.0 * *b) * (*a * *a) + 2.0 * *b * *a };
                *a = c.clamp(0.0, 1.0);
            });
        }
        apply_strength(dst, img.data(), p.strength);
    }
    Ok(Outcome {
        messages: vec![format!(
            "Larson-Sekanina gradient: center ({:.1}, {:.1}), step {:.2} deg, radial {:.2} px, {}",
            center.0,
            center.1,
            p.angular,
            p.radial,
            if p.divide { "divide" } else { "subtract" }
        )],
        data: Some(json!({"center": [center.0, center.1], "angular": p.angular, "radial": p.radial, "divide": p.divide})),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "psf_kernel",
            aliases: &["gaussian_psf"],
            usage: "psf_kernel <psf.fit> [-radius=3] [-kurtosis=2] [-aspect=1] [-rotation=0]",
            summary: "convo/deconvo: writes the elliptical Gaussian point spread function as a FITS kernel",
            origins: &[Origin::Toolkit],
            needs_image: false,
            records_history: false,
            parse: parse_psf_kernel,
            exec: exec_psf_kernel,
            params: &[],
        },
        CommandSpec {
            name: "larsen",
            aliases: &["larson_sekanina"],
            usage: "larsen [-center=x,y] [-radial=0] [-angular=1] [-divide] [-blend=softlight|screen|none] [-strength=1]",
            summary: "convo/deconvo: Larson-Sekanina rotational gradient about a center",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: true,
            parse: parse_larsen,
            exec: exec_larsen,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-convo-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_psf_kernel_is_written_as_a_fits_image() {
        let dir = scratch("psf");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("psf_kernel psf.fit -radius=2 -kurtosis=2 -aspect=1").expect("the kernel");
        let data = out.data.clone().expect("the data");
        assert_eq!(data["size"], 13);
        let img = astrot_io::load(dir.join("psf.fit")).expect("the kernel file");
        assert_eq!(img.width(), 13);
        let sum: f64 = img.data().iter().map(|v| f64::from(*v)).sum();
        assert!((sum - 1.0).abs() < 1e-4, "{sum}");
        assert!(e.exec_line("psf_kernel -radius=0 psf.fit").is_err());
        assert!(e.exec_line("psf_kernel").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_restoration_and_the_gradient_change_the_frame() {
        let dir = scratch("restore");
        let (w, h) = (32usize, 32usize);
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let mut img = Image::new(w, h, 1).expect("the frame");
        for y in 0..h {
            for x in 0..w {
                let d2 = (x as f64 - 16.0).powi(2) + (y as f64 - 16.0).powi(2);
                let _ = img.set(x, y, 0, (-d2 / 18.0).exp() as f32);
            }
        }
        e.image = Some(img.clone());
        let out = e.exec_line("vancittert -iterations=3 -relax=0.5").expect("the restoration");
        assert!(out.messages[0].contains("3 iterations"));
        assert!(e.image().expect("an image").data().iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(e.exec_line("vancittert -iterations=0").is_err());
        assert!(e.exec_line("vancittert -relax=2").is_err());
        assert!(e.exec_line("vancittert -model=rl").is_err());
        let out = e.exec_line("larsen -center=16,16 -angular=10").expect("the gradient");
        assert!(out.messages[0].contains("Larson-Sekanina"));
        assert_eq!(e.image().expect("an image").channels(), 1);
        assert!(e.exec_line("larsen -angular=0").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
