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

use astrot_core::{Error, Image, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin, Param, ParamKind};
use crate::words;
use crate::{Engine, Outcome};

/// The luminance of a frame, channel by channel, so a colour frame measures its stars on the
/// green channel the detector sees best.
fn luminance(img: &Image) -> (Vec<f32>, usize, usize) {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let mut out = vec![0.0f32; w * h];
    crate::parx::each_mut_enum(&mut (out)[..], |i, value| {
        *value = if c >= 3 {
            0.2126 * img.get(i % w, i / w, 0).unwrap_or(0.0)
                + 0.7152 * img.get(i % w, i / w, 1).unwrap_or(0.0)
                + 0.0722 * img.get(i % w, i / w, 2).unwrap_or(0.0)
        } else {
            img.get(i % w, i / w, 0).unwrap_or(0.0)
        };
    });
    (out, w, h)
}

/// The median of a list, which for an even count is the mean of the two middle values.
fn median(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    crate::parx::sort_stable(&mut values[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let n = values.len();
    if n % 2 == 1 { values[n / 2] } else { 0.5 * (values[n / 2 - 1] + values[n / 2]) }
}

/// One square patch of the frame centred on a star, background subtracted and shifted so the flux
/// centroid sits on the middle sample.
fn patch(plane: &[f32], w: usize, h: usize, star: &astrot_ops::stars::HqStar, size: usize) -> Option<Vec<f32>> {
    let half = (size / 2) as i64;
    let (cx, cy) = (star.x.round() as i64, star.y.round() as i64);
    if cx - half < 0 || cy - half < 0 || cx + half >= w as i64 || cy + half >= h as i64 {
        return None;
    }
    let mut data = Vec::with_capacity(size * size);
    let mut border = Vec::with_capacity(4 * size);
    for row in 0..size {
        for column in 0..size {
            let x = cx - half + column as i64;
            let y = cy - half + row as i64;
            let value = plane[y as usize * w + x as usize];
            data.push(value);
            if row == 0 || row == size - 1 || column == 0 || column == size - 1 {
                border.push(value);
            }
        }
    }
    let background = median(&mut border);
    crate::parx::each_mut(&mut data[..], |value| {
        *value -= background;
    });
    // Flux-weighted centroid of the positive samples of the patch.
    let (mut sx, mut sy, mut total) = (0.0f64, 0.0f64, 0.0f64);
    for row in 0..size {
        for column in 0..size {
            let value = data[row * size + column].max(0.0) as f64;
            sx += value * column as f64;
            sy += value * row as f64;
            total += value;
        }
    }
    if total <= 0.0 {
        return None;
    }
    let (fx, fy) = (sx / total - half as f64, sy / total - half as f64);
    // A centroid more than a pixel away is not a star this patch can centre.
    if fx.abs() > 1.0 || fy.abs() > 1.0 {
        return None;
    }
    // The patch is shifted by the fractional part with a bilinear interpolation of the samples.
    let mut shifted = vec![0.0f32; size * size];
    crate::parx::chunks_mut_enum(&mut (shifted)[..], size, |row, row_out| {
        if row >= size {
            return;
        }
        for column in 0..size {
            let x = column as f64 - fx;
            let y = row as f64 - fy;
            let x0 = x.floor() as i64;
            let y0 = y.floor() as i64;
            let (tx, ty) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
            let sample = |xo: i64, yo: i64| -> f32 {
                if xo < 0 || yo < 0 || xo >= size as i64 || yo >= size as i64 { 0.0 } else { data[yo as usize * size + xo as usize] }
            };
            let top = sample(x0, y0) * (1.0 - tx) + sample(x0 + 1, y0) * tx;
            let bottom = sample(x0, y0 + 1) * (1.0 - tx) + sample(x0 + 1, y0 + 1) * tx;
            row_out[column] = top * (1.0 - ty) + bottom * ty;
        }
    });
    Some(shifted)
}

fn parse(args: &[String]) -> Result<Value> {
    let number = |key: &str| -> Result<Option<f64>> { words::opt(args, key).map(|v| words::num(v, key)).transpose() };
    let stars = number("stars")?.unwrap_or(60.0);
    if stars < 1.0 {
        return Err(Error::param("stars", "at least one star is needed"));
    }
    Ok(json!({
        "stars": stars as usize,
        "size": number("size")?.unwrap_or(0.0) as usize,
        "out": words::opt(args, "out").unwrap_or("psf.fit"),
    }))
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let max_stars = p.get("stars").and_then(Value::as_u64).unwrap_or(60).max(1) as usize;
    let requested = p.get("size").and_then(Value::as_u64).unwrap_or(0) as usize;
    let (plane, w, h) = luminance(e.image()?);
    // The stars of Siril's findstar.
    let stars = super::stars::findstar_hq(e.image()?, None, &e.starfinder, e.max_threads());
    if stars.is_empty() {
        return Err(Error::param("psf_viewer", "no star was found in the frame"));
    }
    let mut widths: Vec<f32> = stars.iter().map(|s| s.radius * 2.0).filter(|v| *v > 0.5).collect();
    let fwhm = if widths.is_empty() { 3.0 } else { median(&mut widths) };
    let sigma = fwhm / 2.354_82;
    let size = if requested == 0 { (2.0 * (3.0 * f64::from(sigma)).ceil() + 1.0).clamp(9.0, 33.0) as usize } else { requested | 1 };
    // Brightest first, as the viewer lists them.
    let mut order: Vec<usize> = (0..stars.len()).collect();
    crate::parx::sort_stable(&mut order[..], |&a, &b| crate::parx::cmp_nan_last(stars[b].brightness, stars[a].brightness));
    let mut patches: Vec<Vec<f32>> = Vec::new();
    for index in order {
        if patches.len() >= max_stars {
            break;
        }
        if let Some(values) = patch(&plane, w, h, &stars[index], size) {
            patches.push(values);
        }
    }
    if patches.is_empty() {
        return Err(Error::param("psf_viewer", "no star of the frame fits a patch of this size"));
    }
    // Median combination of the patches, sample by sample.
    let mut combined = vec![0.0f32; size * size];
    let mut samples: Vec<f32> = Vec::with_capacity(patches.len());
    for i in 0..size * size {
        samples.clear();
        samples.extend(patches.iter().map(|p| p[i]));
        combined[i] = median(&mut samples);
    }
    let total: f32 = combined.iter().sum();
    if total <= 0.0 {
        return Err(Error::param("psf_viewer", "the combined patch carries no flux"));
    }
    crate::parx::each_mut(&mut combined[..], |value| {
        *value /= total;
    });
    // The FWHM of the combination from its second moment: sigma^2 = sum(I r^2) / sum(I).
    let center = (size as f64 - 1.0) / 2.0;
    let mut moment = 0.0f64;
    for row in 0..size {
        for column in 0..size {
            let (dx, dy) = (column as f64 - center, row as f64 - center);
            moment += f64::from(combined[row * size + column].max(0.0)) * (dx * dx + dy * dy);
        }
    }
    let sigma_psf = (moment / 2.0).max(0.0).sqrt();
    let fwhm_psf = 2.354_82 * sigma_psf;
    let mut psf = Image::from_planar(size, size, 1, combined.clone())?;
    psf.meta.set("BUNIT", astrot_core::CardValue::Str("normalised".into()), "sum of the samples is one");
    let out = e.resolve(p.get("out").and_then(Value::as_str).unwrap_or("psf.fit"));
    astrot_io::save(&out, &psf, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })?;
    // The brightest sample sits on the middle of the patch, which is what a centred PSF means.
    let peak_index = combined.iter().enumerate().max_by(|a, b| crate::parx::cmp_nan_last(a.1, b.1)).map(|(i, _)| i).unwrap_or(0);
    let peak_at_center = peak_index == (size / 2) * size + size / 2;
    let mut outcome = Outcome::msg(format!(
        "psf_viewer: {} stars combined out of {} detected, patch {size}x{size}, median FWHM {fwhm:.2} px, FWHM of the combination {fwhm_psf:.2} px, written to {}",
        patches.len(),
        stars.len(),
        out.display()
    ));
    if !peak_at_center {
        outcome.messages.push("psf_viewer: the peak of the combination is off centre, the stars were not aligned".into());
    }
    outcome.data = Some(json!({
        "detected": stars.len(),
        "combined": patches.len(),
        "size": size,
        "fwhm": fwhm_psf,
        "fwhm_median": fwhm,
        "peak_at_center": peak_at_center,
        "path": out.display().to_string(),
    }));
    Ok(outcome)
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "stars",
            label: "Stars",
            kind: ParamKind::Int { min: 1, max: 500, default: 60 },
            tooltip: "How many of the brightest stars the combination keeps",
        },
        Param {
            key: "size",
            label: "Patch",
            kind: ParamKind::Int { min: 0, max: 65, default: 0 },
            tooltip: "Side of the square patch in pixels; 0 follows the measured size of the stars",
        },
        Param {
            key: "out",
            label: "Output file",
            kind: ParamKind::Path { optional: false },
            tooltip: "Where the normalised point spread function is written",
        },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "psf_viewer",
        aliases: &[],
        usage: "psf_viewer [-stars=60] [-size=0] [-out=psf.fit]",
        summary: "The point spread function of the frame: the median of the centred star patches, normalised",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: params(),
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn stars_frame(size: usize, sigma: f64, positions: &[(usize, usize)]) -> Image {
        let mut img = Image::filled(size, size, 1, 0.02).unwrap();
        for &(cx, cy) in positions {
            for y in 0..size {
                for x in 0..size {
                    let dx = x as f64 - cx as f64;
                    let dy = y as f64 - cy as f64;
                    let value = (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp() * 0.8;
                    let old = img.get(x, y, 0).unwrap_or(0.0);
                    let _ = img.set(x, y, 0, (f64::from(old) + value) as f32);
                }
            }
        }
        img
    }

    #[test]
    fn the_psf_of_a_gaussian_star_is_a_centred_gaussian() {
        let dir = std::env::temp_dir().join(format!("astrot_psf_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(stars_frame(64, 1.5, &[(16, 16), (48, 20), (24, 44), (44, 46), (32, 32)]));
        let out = e.exec_line("psf_viewer -stars=5 -out=psf.fit").expect("the viewer runs");
        let data = out.data.expect("a result");
        let fwhm = data["fwhm"].as_f64().unwrap();
        // A Gaussian of sigma 1.5 px has a FWHM of 3.53 px.
        assert!((fwhm - 3.53).abs() < 0.35, "FWHM {fwhm}");
        assert_eq!(data["peak_at_center"], json!(true));
        let psf = astrot_io::load(dir.join("psf.fit")).expect("the PSF file");
        let total: f32 = psf.data().iter().sum();
        assert!((total - 1.0).abs() < 1e-4, "{total}");
        let peak = psf.data().iter().copied().fold(0.0f32, f32::max);
        let middle = psf.get(psf.width() / 2, psf.height() / 2, 0).unwrap_or(0.0);
        assert!((peak - middle).abs() < 1e-6, "the peak is the middle sample");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_without_stars_is_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(32, 32, 1, 0.1).unwrap());
        assert!(e.exec_line("psf_viewer").is_err());
        assert!(e.exec_line("psf_viewer -stars=0").is_err());
    }
}
