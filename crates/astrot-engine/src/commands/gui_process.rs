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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::{Engine, Outcome, words};

/// Gaussian PSF of sigma `sigma`, radius 3*sigma, normalised to unit sum.
pub(crate) fn gaussian_psf(sigma: f64) -> (Vec<f32>, usize) {
    let r = (3.0 * sigma).ceil().max(1.0) as i32;
    let size = (2 * r + 1) as usize;
    let mut psf = vec![0.0f32; size * size];
    let mut sum = 0.0f64;
    for y in -r..=r {
        for x in -r..=r {
            let v = (-((x * x + y * y) as f64) / (2.0 * sigma * sigma)).exp();
            psf[((y + r) as usize) * size + (x + r) as usize] = v as f32;
            sum += v;
        }
    }
    crate::parx::each_mut(&mut psf[..], |v| {
        *v = (*v as f64 / sum) as f32;
    });
    (psf, size)
}

/// Shared Richardson-Lucy deconvolution with a Gaussian PSF (`iters` iterations per plane).
pub(crate) fn rl_deconv_gaussian(img: &mut astrot_core::Image, iters: usize, sigma: f64) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let (psf, ksize) = gaussian_psf(sigma);
    let options = astrot_ops::deconvolution::IterativeOptions { max_iter: iters.max(1), ..Default::default() };
    let mut out = Vec::with_capacity(img.data().len());
    for c in 0..img.channels() {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "deconvolution".into(), message: format!("channel {c} missing") })?;
        let filtered = astrot_ops::deconvolution::rl_plane(plane, w, h, &psf, ksize, &options)?;
        out.extend_from_slice(&filtered);
    }
    img.data_mut().copy_from_slice(&out);
    img.meta.plan_float = true;
    Ok(())
}

// ------------------------------------------------------------------ deconvolution (TStar)
pub(crate) fn parse_deconvolution(args: &[String]) -> Result<Value> {
    let mut iters = 10i64;
    let mut sigma = 2.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-iters=") {
            iters = words::int(v, "iters")?;
        } else if let Some(v) = a.strip_prefix("-iterations=") {
            iters = words::int(v, "iterations")?;
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = words::num(v, "sigma")?;
        } else {
            return Err(Error::param("deconvolution", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "iters": iters, "sigma": sigma }))
}

pub(crate) fn exec_deconvolution(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let iters = p.get("iters").and_then(Value::as_u64).unwrap_or(10) as usize;
    let sigma = p.get("sigma").and_then(Value::as_f64).unwrap_or(2.0);
    let img = e.image_mut()?;
    rl_deconv_gaussian(img, iters.clamp(1, 200), sigma.clamp(0.2, 20.0))?;
    Ok(Outcome::msg(format!("deconvolution: Richardson-Lucy, {iters} iterations, sigma {sigma:.2}")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn rgb_image(seed: usize) -> astrot_core::Image {
        let (w, h) = (8usize, 6usize);
        let data: Vec<f32> = (0..3 * w * h).map(|i| ((i * 37 + seed) % 101) as f32 / 120.0).collect();
        astrot_core::Image::from_planar(w, h, 3, data).unwrap()
    }

    #[test]
    fn magenta_correction_uses_the_tstar_kernel() {
        let mut e = Engine::new();
        e.image = Some(rgb_image(5));
        e.exec_line("magenta_correction -amount=1 -threshold=0.1").expect("the tool runs");
        let out = e.image.as_ref().unwrap().data().to_vec();
        let mut e2 = Engine::new();
        e2.image = Some(rgb_image(5));
        let mut pl: Vec<&mut [f32]> = e2.image.as_mut().unwrap().planes_mut().collect();
        astrot_color::color_math::magenta_correction(&mut pl, 1.0, 0.1);
        assert_eq!(out, e2.image.as_ref().unwrap().data());
    }

    /// TStar spelling now reaches the one asinh tool of the suite, which keeps the pixels
    /// inside the unit range and leaves a black frame black.
    #[test]
    fn the_arcsinh_spelling_reaches_the_one_asinh_tool() {
        let mut e = Engine::new();
        e.image = Some(rgb_image(9));
        e.exec_line("arcsinhstretch -stretch=20").expect("the alias parses");
        let img = e.image.as_ref().unwrap();
        assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn deconvolution_sharpens_a_point_spread() {
        // a sky background: on a black one the reference's naive solver divides zero by zero
        // and gives NaN, which the port reproduces
        let (w, h) = (32usize, 32usize);
        let mut img = astrot_core::Image::filled(w, h, 1, 0.05).unwrap();
        assert!(img.set(16, 16, 0, 1.0));
        assert!(img.set(15, 16, 0, 0.4));
        assert!(img.set(17, 16, 0, 0.4));
        let mut e = Engine::new();
        e.image = Some(img.clone());
        exec_deconvolution(&mut e, &json!({ "iters": 5, "sigma": 2.0 })).unwrap();
        let out = e.image.as_ref().unwrap();
        assert!((out.data()[16 * 32 + 16] - 1.0).abs() < 0.05, "centre survives, got {}", out.data()[16 * 32 + 16]);
    }

    /// A mono frame becomes the three channels through the one composition tool: either the
    /// TStar spelling `mono_to_rgb` or the absorbed `combinechannels` with no file names, whose
    /// empty form is the replication the old command did.
    #[test]
    fn the_composition_replicates_a_mono_frame() {
        let mut e = Engine::new();
        e.image = Some(astrot_core::Image::filled(4, 3, 1, 0.5).unwrap());
        e.exec_line("mono_to_rgb").expect("the replication runs");
        assert_eq!(e.image.as_ref().unwrap().channels(), 3);
    }

    /// The absorbed `extractchannels` spelling writes the three channels through `split`, and a
    /// mono frame gives back its single layer instead of a refusal.
    #[test]
    fn extractchannels_writes_one_file_per_channel() {
        let dir = std::env::temp_dir().join(format!("astrot_extractchannels_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(rgb_image(7));
        e.exec_line("extractchannels -prefix=image").expect("the channels are written");
        let mut mono = Engine::new();
        mono.cwd = dir.clone();
        mono.image = Some(astrot_core::Image::filled(4, 4, 1, 0.2).unwrap());
        mono.exec_line("extractchannels -prefix=mono").expect("the single layer is written");
        assert!(dir.join("image_R.fit").exists() && dir.join("image_G.fit").exists() && dir.join("image_B.fit").exists());
        assert!(dir.join("mono_R.fit").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
