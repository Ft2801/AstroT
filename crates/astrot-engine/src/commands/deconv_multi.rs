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

/// What the combination of the frames does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combine {
    Mean,
    Median,
}

/// A Gaussian kernel of the given sigma, normalised to one.
fn gaussian_kernel(sigma: f64) -> (Vec<f32>, usize) {
    let sigma = sigma.clamp(0.3, 32.0);
    let radius = (3.0 * sigma).round().max(1.0) as usize;
    let size = 2 * radius + 1;
    let mut kernel = Vec::with_capacity(size * size);
    let mut sum = 0.0_f64;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f64 - radius as f64;
            let dy = y as f64 - radius as f64;
            let v = (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp();
            kernel.push(v as f32);
            sum += v;
        }
    }
    crate::parx::each_mut(&mut kernel[..], |v| {
        *v = (*v as f64 / sum) as f32;
    });
    (kernel, size)
}

/// The median FWHM of the stars of a frame, in pixels, or `None` when the frame holds no star.
fn median_fwhm(img: &Image) -> Option<f64> {
    // The stars of Siril's findstar, with its default settings.
    let threads = std::thread::available_parallelism().map(std::num::NonZeroUsize::get).unwrap_or(1);
    let stars = super::stars::findstar_hq(img, None, &astrot_register::FinderParams::default(), threads);
    let mut widths: Vec<f64> = stars.iter().map(|s| f64::from(s.radius) * 2.0).filter(|v| *v > 0.5).collect();
    if widths.is_empty() {
        return None;
    }
    crate::parx::sort_stable(&mut widths[..], |a, b| crate::parx::cmp_nan_last(a, b));
    Some(widths[widths.len() / 2])
}

/// Deconvolve one frame with the kernel, in place.
fn deconvolve(img: &mut Image, kernel: &[f32], size: usize, iters: usize) -> Result<()> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    // Multiplicative Richardson-Lucy: the additive variants advance by `stepsize` per iteration
    // and would need thousands of iterations to converge on a wide seeing profile.
    let options = astrot_ops::deconvolution::IterativeOptions {
        max_iter: iters.max(1),
        regtype: astrot_ops::deconvolution::RegType::NoneMult,
        ..Default::default()
    };
    let mut planes = Vec::with_capacity(c);
    for channel in 0..c {
        let plane = img
            .plane(channel)
            .ok_or_else(|| Error::Internal { op: "mfdeconv".into(), message: format!("channel {channel} is missing") })?;
        planes.push(astrot_ops::deconvolution::rl_plane(plane, w, h, kernel, size, &options)?);
    }
    for (channel, plane) in planes.into_iter().enumerate() {
        if let Some(dst) = img.plane_mut(channel) {
            dst.copy_from_slice(&plane);
        }
    }
    Ok(())
}

/// The frames of a sequence, as file paths: the `-seq` positional or an explicit list.
fn frames_of(e: &Engine, words_in: &[String]) -> Result<(Vec<std::path::PathBuf>, Option<String>)> {
    let mut files = Vec::new();
    let mut sequence: Option<String> = None;
    for word in words_in {
        let path = e.resolve(word);
        if path.is_file() && path.extension().map(|x| x.eq_ignore_ascii_case("seq")).unwrap_or(false) {
            sequence = Some(path.display().to_string());
            let seq = astrot_seq::seqfile::Sequence::read(&path)?;
            for i in 0..seq.number.max(0) as usize {
                if seq.imgparam.get(i).is_some_and(|p| !p.incl) {
                    continue;
                }
                if let Some(p) = seq.image_path(i) {
                    files.push(p);
                }
            }
        } else if path.is_file() {
            files.push(path);
        } else {
            return Err(Error::param("mfdeconv", format!("{word} is neither a frame nor a sequence")));
        }
    }
    if files.is_empty() {
        return Err(Error::param("mfdeconv", "no frame to deconvolve"));
    }
    Ok((files, sequence))
}

fn parse(args: &[String]) -> Result<Value> {
    let positionals: Vec<String> = args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    if positionals.is_empty() {
        return Err(words::usage_err("mfdeconv sequence [-iters=20] [-psf=auto|sigma] [-combine=mean|median] [-out=file]"));
    }
    let iters = words::opt(args, "iters").map(|v| words::num(v, "iters")).transpose()?.unwrap_or(20.0);
    let psf = words::opt(args, "psf").unwrap_or("auto").to_string();
    let combine = words::opt(args, "combine").unwrap_or("mean").to_ascii_lowercase();
    if !matches!(combine.as_str(), "mean" | "median") {
        return Err(Error::param("combine", format!("unknown combination `{combine}`")));
    }
    Ok(json!({
        "frames": positionals,
        "iters": iters,
        "psf": psf,
        "combine": combine,
        "out": words::opt(args, "out").filter(|s| !s.is_empty()).unwrap_or("mfdeconv"),
    }))
}

/// `(pixel, value)` pairs of a stack of frames at one pixel.
fn combine_pixels(values: &mut [f32], how: Combine) -> f32 {
    match how {
        Combine::Mean => values.iter().sum::<f32>() / values.len().max(1) as f32,
        Combine::Median => {
            crate::parx::sort_stable(&mut values[..], |a, b| crate::parx::cmp_nan_last(a, b));
            let n = values.len();
            if n % 2 == 1 { values[n / 2] } else { 0.5 * (values[n / 2 - 1] + values[n / 2]) }
        }
    }
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let list: Vec<String> = p
        .get("frames")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if list.is_empty() {
        return Err(Error::param("mfdeconv", "no frame to deconvolve"));
    }
    let iters = p.get("iters").and_then(Value::as_f64).unwrap_or(20.0).clamp(1.0, 500.0) as usize;
    let combine = if p.get("combine").and_then(Value::as_str) == Some("median") { Combine::Median } else { Combine::Mean };
    let psf_word = p.get("psf").and_then(Value::as_str).unwrap_or("auto").to_string();
    let (files, sequence) = frames_of(e, &list)?;

    let mut kernel: Option<(Vec<f32>, usize)> = None;
    if psf_word != "auto" {
        let path = e.resolve(&psf_word);
        if path.is_file() {
            let k = astrot_io::load(&path)?;
            let size = k.width().max(k.height());
            let data = k.to_interleaved();
            if data.len() != size * size {
                return Err(Error::param("psf", "the kernel file is not a square kernel"));
            }
            kernel = Some((data, size));
        } else {
            let sigma = words::num(&psf_word, "psf")?;
            kernel = Some(gaussian_kernel(sigma));
        }
    }

    let mut acc: Option<Vec<f32>> = None;
    let mut shape = (0usize, 0usize, 0usize);
    let mut sigmas = Vec::new();
    let mut used = 0usize;
    for file in &files {
        let mut img = astrot_io::load(file)?;
        let (w, h, c) = (img.width(), img.height(), img.channels());
        if acc.is_none() {
            shape = (w, h, c);
            acc = Some(Vec::new());
        } else if (w, h, c) != shape {
            return Err(Error::param("mfdeconv", format!("{} does not match the size of the sequence", file.display())));
        }
        let (k, size) = match &kernel {
            Some(k) => (k.0.clone(), k.1),
            None => {
                let fwhm = median_fwhm(&img).ok_or_else(|| {
                    Error::param("mfdeconv", format!("no star in {} to measure the point spread function", file.display()))
                })?;
                let sigma = (fwhm / 2.354_82).max(0.5);
                sigmas.push(sigma);
                gaussian_kernel(sigma)
            }
        };
        deconvolve(&mut img, &k, size, iters)?;
        let data = img.to_interleaved();
        let slot = acc.as_mut().ok_or_else(|| Error::Internal { op: "mfdeconv".into(), message: "no accumulator".into() })?;
        if slot.is_empty() {
            slot.resize(data.len(), 0.0);
        }
        // Frame by frame the combination is recomputed from the values already gathered, so the
        // accumulator holds a running sum (mean) or the whole sample list (median) per pixel.
        if combine == Combine::Mean {
            let n = used as f32;
            crate::parx::each_mut_zip(&mut (slot)[..], &(data)[..], |a, v| {
                *a = (*a * n + v) / (n + 1.0);
            });
        } else {
            slot.extend_from_slice(&data);
        }
        used += 1;
    }
    let (w, h, c) = shape;
    let acc = acc.ok_or_else(|| Error::param("mfdeconv", "no frame to deconvolve"))?;
    let out_data = if combine == Combine::Median {
        let mut out = vec![0.0_f32; w * h * c];
        let mut samples = Vec::with_capacity(used);
        for i in 0..out.len() {
            samples.clear();
            for f in 0..used {
                samples.push(acc[f * w * h * c + i]);
            }
            out[i] = combine_pixels(&mut samples, combine);
        }
        out
    } else {
        acc
    };
    // Richardson-Lucy concentrates the flux of every star, so the combined frame normally reaches
    // past one. The engine works on [0, 1] samples, and the reader scales a float frame whose
    // maximum looks like ADU, so a frame left above one would come back divided by 255: the
    // result is scaled by its maximum instead, and the factor is reported.
    let mut out_data = out_data;
    let maximum = out_data.iter().copied().fold(0.0_f32, f32::max);
    let gain = if maximum > 1.0 { maximum } else { 1.0 };
    if gain > 1.0 {
        crate::parx::each_mut(&mut out_data[..], |value| {
            *value /= gain;
        });
    }
    let out_img = Image::from_interleaved(w, h, c, &out_data)?;
    let out_word = p.get("out").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("mfdeconv");
    let out_path = e.resolve(out_word);
    astrot_io::save(&out_path, &out_img, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })?;
    let sigma_text = if sigmas.is_empty() {
        "the given kernel".to_string()
    } else {
        let mean = sigmas.iter().sum::<f64>() / sigmas.len() as f64;
        format!("median star FWHM {:.2} px, sigma {:.2} px", mean * 2.354_82, mean)
    };
    let scaled = if gain > 1.0 { format!(", rescaled by 1/{gain:.3}") } else { String::new() };
    let mut outcome = Outcome::msg(format!(
        "mfdeconv: {used} frames deconvolved ({iters} iterations, {sigma_text}, {} combination){scaled}, written to {}",
        if combine == Combine::Median { "median" } else { "mean" },
        out_path.display()
    ));
    outcome.data = Some(json!({ "frames": used, "path": out_path.display().to_string(), "sequence": sequence, "gain": gain }));
    Ok(outcome)
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "frames",
            label: "Sequence or frames",
            kind: ParamKind::Text { default: "", multiline: false },
            tooltip: "The sequence to deconvolve, or the list of frames",
        },
        Param {
            key: "iters",
            label: "Iterations",
            kind: ParamKind::Int { min: 1, max: 500, default: 20 },
            tooltip: "Richardson-Lucy iterations of every frame",
        },
        Param {
            key: "psf",
            label: "Point spread function",
            kind: ParamKind::Text { default: "auto", multiline: false },
            tooltip: "auto measures the median star of every frame; a number is a Gaussian sigma in pixels; a file name is a kernel",
        },
        Param {
            key: "combine",
            label: "Combination",
            kind: ParamKind::Choice { options: &[("mean", "Mean"), ("median", "Median")], default: "mean" },
            tooltip: "How the deconvolved frames are combined",
        },
        Param {
            key: "out",
            label: "Output file",
            kind: ParamKind::Path { optional: false },
            tooltip: "Where the combined result is written",
        },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "mfdeconv",
        aliases: &[],
        usage: "mfdeconv sequence [-iters=20] [-psf=auto|sigma|kernel] [-combine=mean|median] [-out=file]",
        summary: "Multi-frame deconvolution: deconvolve every frame of a sequence with the same point spread function and combine the results",
        origins: &[Origin::Engine],
        needs_image: false,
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

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_mfdeconv_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A frame with one Gaussian star on a noisy background; `seed` moves the noise.
    fn frame(size: usize, sigma: f64, noise: f32, seed: u32) -> Image {
        let mut state = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut img = Image::filled(size, size, 1, 0.0).unwrap();
        let centre = size as f64 / 2.0;
        for y in 0..size {
            for x in 0..size {
                let dx = x as f64 - centre;
                let dy = y as f64 - centre;
                let star = (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp() as f32;
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let r = ((state >> 8) as f32 / 16_777_216.0) - 0.5;
                let _ = img.set(x, y, 0, (0.05 + 0.5 * star + noise * r).clamp(0.0, 1.0));
            }
        }
        img
    }

    fn peak(img: &Image) -> f32 {
        img.data().iter().copied().fold(f32::MIN, f32::max)
    }

    /// Number of samples above half maximum along the row through the brightest sample.
    fn width_at_half(img: &Image) -> usize {
        let (w, h) = (img.width(), img.height());
        let mut best = (0usize, 0usize, f32::MIN);
        for y in 0..h {
            for x in 0..w {
                let v = img.get(x, y, 0).unwrap_or(0.0);
                if v > best.2 {
                    best = (x, y, v);
                }
            }
        }
        let half = best.2 * 0.5;
        (0..w).filter(|&x| img.get(x, best.1, 0).unwrap_or(0.0) >= half).count()
    }

    #[test]
    fn the_deconvolution_sharpens_the_stars_of_the_combined_frame() {
        let dir = scratch("sharpen");
        let mut paths = Vec::new();
        for (i, sig) in [2.0_f64, 2.2, 1.9].iter().enumerate() {
            let path = dir.join(format!("f{i:03}.fit"));
            astrot_io::save(&path, &frame(64, *sig, 0.0, 7 + i as u32), &astrot_io::SaveOptions::default()).unwrap();
            paths.push(path);
        }
        let mut e = Engine::new();
        let args: Vec<String> = std::iter::once("mfdeconv".to_string())
            .chain(paths.iter().map(|p| p.display().to_string()))
            .chain(["-iters=25".to_string(), "-psf=2".to_string(), format!("-out={}", dir.join("out.fit").display())])
            .collect();
        let out = e.exec_words(&args).expect("mfdeconv runs");
        let result = astrot_io::load(dir.join("out.fit")).expect("the result");
        let input = astrot_io::load(&paths[0]).expect("the input");
        assert!(peak(&result) > peak(&input) * 1.5, "the star is sharper: {} against {}", peak(&result), peak(&input));
        // The deconvolution concentrates the flux: the profile is also narrower at half maximum.
        assert!(
            (width_at_half(&result) as f32) < width_at_half(&input) as f32 * 0.8,
            "the star is narrower: {} against {}",
            width_at_half(&result),
            width_at_half(&input)
        );
        assert!(out.messages.iter().any(|m| m.contains("3 frames")), "{:?}", out.messages);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn several_noisy_frames_give_a_cleaner_result_than_one() {
        let dir = scratch("noise");
        let mut paths = Vec::new();
        for i in 0..4u32 {
            let path = dir.join(format!("n{i:03}.fit"));
            astrot_io::save(&path, &frame(48, 2.0, 0.05, 11 + i), &astrot_io::SaveOptions::default()).unwrap();
            paths.push(path);
        }
        let mut e = Engine::new();
        let args: Vec<String> = std::iter::once("mfdeconv".to_string())
            .chain(paths.iter().map(|p| p.display().to_string()))
            .chain(["-iters=10".to_string(), "-psf=2".to_string(), format!("-out={}", dir.join("out.fit").display())])
            .collect();
        e.exec_words(&args).expect("mfdeconv runs");
        let result = astrot_io::load(dir.join("out.fit")).expect("the result");
        let single = astrot_io::load(&paths[0]).expect("the input");
        // The background corners carry the noise: their spread is smaller after the combination.
        let spread = |img: &Image| {
            let mut values = Vec::new();
            for y in 0..6 {
                for x in 0..6 {
                    values.push(img.get(x, y, 0).unwrap_or(0.0));
                }
            }
            let mean = values.iter().sum::<f32>() / values.len() as f32;
            (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / values.len() as f32).sqrt()
        };
        assert!(spread(&result) < spread(&single), "{} against {}", spread(&result), spread(&single));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sequence_file_supplies_the_frames_and_the_options_are_validated() {
        let dir = scratch("sequence");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        for i in 0..2u32 {
            let path = dir.join(format!("s_{:05}.fit", i));
            astrot_io::save(&path, &frame(32, 2.0, 0.0, 3 + i), &astrot_io::SaveOptions::default()).unwrap();
        }
        let mut seq = astrot_seq::seqfile::Sequence::new_regular(dir.clone(), "s_", 0, 2, 5);
        seq.imgparam = vec![astrot_seq::seqfile::ImgParam { filenum: 0, incl: true, rx: 0, ry: 0 }; 2];
        seq.write().unwrap();
        let args: Vec<String> =
            ["mfdeconv", "s_.seq", "-iters=5", "-psf=1.5", "-combine=median", "-out=stacked.fit"].iter().map(|s| s.to_string()).collect();
        let out = e.exec_words(&args).expect("the sequence deconvolves");
        assert!(out.messages[0].contains("2 frames"), "{:?}", out.messages);
        assert!(dir.join("stacked.fit").is_file());
        let bad: Vec<String> = ["mfdeconv", "s_.seq", "-combine=geometric"].iter().map(|s| s.to_string()).collect();
        assert!(e.exec_words(&bad).is_err(), "an unknown combination is refused");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
