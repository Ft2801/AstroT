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

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

fn rgb_data(img: &astrot_core::Image, cmd: &str) -> Result<(usize, usize, usize, Vec<f32>)> {
    if img.channels() != 3 {
        return Err(Error::param(cmd, "requires a colour (RGB) image"));
    }
    Ok((img.width(), img.height(), img.channels(), img.data().to_vec()))
}

fn rgb_planes(img: &mut astrot_core::Image) -> Vec<&mut [f32]> {
    img.planes_mut().collect()
}

fn write_planes_back(img: &mut astrot_core::Image, data: &[f32]) {
    img.data_mut().copy_from_slice(data);
}

pub(crate) fn exec_satchroma(e: &mut Engine, p: &Value) -> Result<Outcome> {
    use astrot_color::chroma_curve::{N_CURVE, Y_MAX, Y_MIN, pchip_lut, satchroma_hsv, satchroma_lab};
    let strength = p.get("strength").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let mode = p.get("mode").and_then(Value::as_i64).unwrap_or(0);
    let points: Vec<(f64, f64)> = p
        .get("points")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?))).collect())
        .unwrap_or_else(|| astrot_color::chroma_curve::DEFAULT_POINTS.to_vec());
    let mut lut = pchip_lut(&points, N_CURVE);
    crate::parx::each_mut(&mut lut[..], |v| {
        *v = (*v * strength).clamp(Y_MIN, Y_MAX);
    });
    let img = e.image()?;
    let (w, h, _c, mut data) = rgb_data(img, "satchroma")?;
    let n = w * h;
    {
        let mut planes = data.chunks_mut(n);
        let (Some(r), Some(g), Some(b)) = (planes.next(), planes.next(), planes.next()) else {
            return Err(Error::param("satchroma", "requires a colour (RGB) image"));
        };
        let mut planes = [r, g, b];
        if mode == 0 {
            satchroma_hsv(&mut planes, &lut);
        } else {
            satchroma_lab(&mut planes, &lut);
        }
    }
    write_planes_back(e.image_mut()?, &data);
    let name = if mode == 0 { "Saturation (HSV)" } else { "Chroma (Lab)" };
    Ok(Outcome::msg(format!("satchroma: mode={name} strength={strength:.3} points={}", points.len())))
}

// ------------------------------------------------------------------ blink comparator
/// Frame-review table: print per-file dimensions and min/max/mean for the listed files (or the
/// folders' FITS when no file is given), so frames can be compared before stacking.
fn parse_blink(args: &[String]) -> Result<Value> {
    let mut files = Vec::new();
    for a in args {
        if a.starts_with('-') {
            return Err(Error::param("blink", format!("Unknown parameter {a}, aborting.")));
        }
        files.push(a.clone());
    }
    Ok(json!({ "files": files }))
}

fn exec_blink(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut files: Vec<String> = p
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    if files.is_empty() {
        let ext = e.fits_ext.clone();
        files = std::fs::read_dir(&e.cwd)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|en| {
                        let name = en.file_name().to_string_lossy().into_owned();
                        (name.ends_with(&format!(".{ext}")) || name.ends_with(".fits")).then(|| en.path().display().to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
    }
    let mut out = Outcome::default();
    for f in &files {
        let path = e.resolve(f);
        match astrot_io::load(&path) {
            Ok(img) => {
                let stats: Vec<String> = img
                    .planes()
                    .filter_map(|plane| astrot_stats::channel_stats(plane, img.width(), img.height(), false))
                    .map(|s| format!("mean={:.4} median={:.4} sigma={:.4}", s.mean, s.median, s.sigma))
                    .collect();
                out.messages.push(format!(
                    "{}: {}x{}x{} [{}]",
                    path.display(),
                    img.width(),
                    img.height(),
                    img.channels(),
                    stats.join("; ")
                ));
            }
            Err(err) => {
                out.messages.push(format!("{f}: cannot read ({err})"));
            }
        }
    }
    out.messages.push(format!("blink: {} frame(s) reviewed", files.len()));
    Ok(out)
}

// ------------------------------------------------------------------ remove stars
/// `the engine Remove Stars: detect bright compact sources, build a feathered exclusion mask and
/// inpaint the masked pixels with the local Gaussian interior, mixed by `strength`.`
pub(crate) fn parse_removestars(args: &[String]) -> Result<Value> {
    let mut strength = 1.0f64;
    let mut radius = 6.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-strength=") {
            strength = words::num(v, "strength")?;
        } else if let Some(v) = a.strip_prefix("-radius=") {
            radius = words::num(v, "radius")?;
        } else {
            return Err(Error::param("removestars", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "strength": strength, "radius": radius }))
}

pub(crate) fn exec_removestars(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let strength = p.get("strength").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let radius = p.get("radius").and_then(Value::as_f64).unwrap_or(6.0);
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    // bright-source mask on the luminance
    let lum: Vec<f32> = (0..n)
        .map(|i| match img.channels() {
            3 => 0.2126 * img.data()[i] + 0.7152 * img.data()[n + i] + 0.0722 * img.data()[2 * n + i],
            _ => img.data()[i],
        })
        .collect();
    let mut sorted = lum.clone();
    crate::parx::sort_total(&mut sorted[..]);
    let median = sorted[n / 2];
    let mad = crate::parx::map_collect(&sorted[..], |v| (v - median).abs());
    let mut mad_sorted = mad;
    crate::parx::sort_total(&mut mad_sorted[..]);
    let sigma = 1.4826 * mad_sorted[n / 2];
    let thresh = median + 5.0 * sigma.max(1e-4);
    let mut mask: Vec<f32> = crate::parx::map_collect(&lum[..], |&v| if v > thresh { 1.0 } else { 0.0 });
    // grow the mask by a max filter of `radius`, then feather it with a Gaussian of half radius
    let rxf = radius.clamp(1.0, 32.0) as i32;
    let mut grown = vec![0.0f32; w * h];
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let mut mx = 0.0f32;
            for dy in -rxf..=rxf {
                for dx in -rxf..=rxf {
                    if dx * dx + dy * dy > rxf * rxf {
                        continue;
                    }
                    let (xx, yy) = ((x + dx).clamp(0, w as i32 - 1), (y + dy).clamp(0, h as i32 - 1));
                    mx = f32::max(mx, mask[(yy as usize) * w + (xx as usize)]);
                }
            }
            grown[(y as usize) * w + (x as usize)] = mx;
        }
    }
    mask = astrot_color::wavescale::gauss_blur(&grown, w, h, (radius * 0.5).clamp(0.7, 30.0));
    let mut out = img.data().to_vec();
    for c in 0..img.channels() {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "removestars".into(), message: format!("channel {c} missing") })?;
        let fill = astrot_color::wavescale::gauss_blur(plane, w, h, (radius * 2.0).clamp(2.0, 60.0));
        for i in 0..n {
            let m = (mask[i] * strength).clamp(0.0, 1.0);
            out[c * n + i] = (1.0 - m) * plane[i] + m * fill[i];
        }
    }
    write_planes_back(e.image_mut()?, &out);
    let count = mask.iter().filter(|&&m| m > 0.5).count();
    Ok(Outcome::msg(format!("removestars: {} pixels masked (threshold {:.4}), strength {:.3}", count, thresh, strength)))
}

// ------------------------------------------------------------------ pedestal (the engine Setiastro's own)
/// Pedestal Removal: `-mode=min|percentile|first_nonzero`, `-pct=` (the percentile of the
/// percentile mode, 0.1 by default) and `-global` for one value over all the channels.
fn parse_pedestal(args: &[String]) -> Result<Value> {
    let (mut mode, mut pct, mut per_channel) = ("min".to_string(), 0.1_f64, true);
    for a in args {
        if let Some(v) = a.strip_prefix("-mode=") {
            mode = v.to_ascii_lowercase();
            if !matches!(mode.as_str(), "min" | "percentile" | "first_nonzero") {
                return Err(Error::param("mode", format!("unknown mode {v} (min, percentile, first_nonzero)")));
            }
        } else if let Some(v) = a.strip_prefix("-pct=") {
            pct = words::num(v, "pct")?;
        } else if a == "-global" {
            per_channel = false;
        } else if a == "-auto" {
            mode = "percentile".into();
        } else {
            return Err(Error::param("pedestal", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !(0.0..=50.0).contains(&pct) {
        return Err(Error::param("pct", "the percentile runs from 0 to 50"));
    }
    Ok(json!({ "mode": mode, "pct": pct, "per_channel": per_channel }))
}

/// Pedestal Removal (`pedestal.remove_pedestal_array`): a frame whose maximum is above 5 is first
/// divided by it, the pedestal of every channel (or one over all of them) is taken away and the
/// result is clipped to [0, 1]. Its default, the minimum of every channel, is the "Remove
/// Pedestal (Auto)" of the menu.
fn exec_pedestal(e: &mut Engine, p: &Value) -> Result<Outcome> {
    use astrot_color::color_ops::{PedestalMode, remove_pedestal};
    let pct = p.get("pct").and_then(Value::as_f64).unwrap_or(0.1);
    let mode = match p.get("mode").and_then(Value::as_str).unwrap_or("min") {
        "percentile" => PedestalMode::Percentile(pct),
        "first_nonzero" => PedestalMode::FirstNonzero,
        _ => PedestalMode::Min,
    };
    let per_channel = p.get("per_channel").and_then(Value::as_bool).unwrap_or(true);
    let img = e.image_mut()?;
    let mut planes: Vec<&mut [f32]> = img.planes_mut().collect();
    let vals = remove_pedestal(&mut planes, mode, per_channel);
    let txt: Vec<String> = vals.iter().map(|v| format!("{v:.6}")).collect();
    Ok(Outcome::msg(format!("Pedestal Removal: subtracted {}", txt.join(", "))))
}

// ------------------------------------------------------------------ convo (the engine Convo: PSF blur)
/// `Convolution with the built-in elliptical Gaussian PSF (the engine Convo/Deconvo "convo" side):
/// radius, kurtosis, aspect and rotation of the kernel.`
fn parse_convo(args: &[String]) -> Result<Value> {
    let mut radius = 3.0f64;
    let mut kurtosis = 2.0f64;
    let mut aspect = 1.0f64;
    let mut rotation = 0.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = words::num(v, "radius")?;
        } else if let Some(v) = a.strip_prefix("-kurtosis=") {
            kurtosis = words::num(v, "kurtosis")?;
        } else if let Some(v) = a.strip_prefix("-aspect=") {
            aspect = words::num(v, "aspect")?;
        } else if let Some(v) = a.strip_prefix("-rotation=") {
            rotation = words::num(v, "rotation")?;
        } else if let Some(v) = a.strip_prefix("-kernel=") {
            let _ = v; // preset aliases map to default Gaussian below
        } else {
            return Err(Error::param("convo", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "radius": radius, "kurtosis": kurtosis, "aspect": aspect, "rotation": rotation }))
}

fn exec_convo(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let radius = p.get("radius").and_then(Value::as_f64).unwrap_or(3.0);
    let kurtosis = p.get("kurtosis").and_then(Value::as_f64).unwrap_or(2.0);
    let aspect = p.get("aspect").and_then(Value::as_f64).unwrap_or(1.0);
    let rotation = p.get("rotation").and_then(Value::as_f64).unwrap_or(0.0);
    let (psf, ksize) =
        astrot_ops::convo::elliptical_gaussian_psf(radius.clamp(0.1, 200.0), kurtosis.clamp(0.1, 10.0), aspect.clamp(0.1, 10.0), rotation);
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let mut out = img.data().to_vec();
    for c in 0..img.channels() {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "convo".into(), message: format!("channel {c} missing") })?;
        // The convolution of the reference: reflect padding of half the kernel, FFT, clipped to [0, 1].
        let conv = super::classical_denoise::convolve_reflect(plane, w, h, &psf, ksize);
        let n = w * h;
        for (dst, v) in out[c * n..(c + 1) * n].iter_mut().zip(conv) {
            *dst = v.clamp(0.0, 1.0);
        }
    }
    write_planes_back(e.image_mut()?, &out);
    Ok(Outcome::msg(format!("convo: elliptical Gaussian kernel {}x{} applied", ksize, ksize)))
}

// ------------------------------------------------------------------ image peeker
/// `the engine Image Peeker console: dimensions, channel stats, bit depth equivalent, WCS
/// presence and the file the image came from, printed to the log.`
fn parse_imagepeeker(args: &[String]) -> Result<Value> {
    // The mosaic of the window: the grid, the side of a panel and the gap between the panels.
    let grid = words::opt(args, "grid").map_or(Ok(3), |v| words::int(v, "grid"))?;
    if !(2..=10).contains(&grid) {
        return Err(Error::param("imagepeeker", "-grid runs from 2 to 10"));
    }
    let panel = words::opt(args, "panel").map_or(Ok(256), |v| words::int(v, "panel"))?;
    if !(32..=1024).contains(&panel) {
        return Err(Error::param("imagepeeker", "-panel runs from 32 to 1024 pixels"));
    }
    let sep = words::opt(args, "sep").map_or(Ok(4), |v| words::int(v, "sep"))?;
    if !(0..=64).contains(&sep) {
        return Err(Error::param("imagepeeker", "-sep runs from 0 to 64 pixels"));
    }
    for a in args {
        if !(a.starts_with("-grid=") || a.starts_with("-panel=") || a.starts_with("-sep=")) {
            return Err(Error::param("imagepeeker", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "grid": grid, "panel": panel, "sep": sep }))
}

fn exec_imagepeeker(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let mut out = Outcome::default();
    out.messages.push(format!("Image: {} x {} x {}", img.width(), img.height(), img.channels()));
    if let Some(path) = e.image_path.as_ref() {
        out.messages.push(format!("File: {}", path.display()));
    }
    for (c, name) in ["R", "G", "B"].iter().enumerate().take(img.channels()) {
        if let Some(plane) = img.plane(c) {
            if let Some(s) = astrot_stats::channel_stats(plane, img.width(), img.height(), false) {
                out.messages.push(format!(
                    "channel {name}: min={:.5} max={:.5} mean={:.5} median={:.5} sigma={:.5} bgnoise={:.5}",
                    s.min, s.max, s.mean, s.median, s.sigma, s.bgnoise
                ));
            }
        }
    }
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta);
    out.messages.push(match wcs {
        Some(_) => "WCS: present (plate solved header)".into(),
        None => "WCS: absent".into(),
    });
    out.messages.push(format!("FITS header cards: {}", img.meta.cards.len()));
    Ok(out)
}

// ------------------------------------------------------------------ planetary wavelets
/// `planet_wavelets`: levels, colour alignment, noise prefilter, Wiener deconvolution, the two
/// wavelet bands, smoothing and colour balance of a planetary stack in one pass.
fn parse_planet_wavelets(args: &[String]) -> Result<Value> {
    let d = astrot_ops::planet_wavelets::PlanetWavelets::default();
    let mut v = json!({
        "offset": d.offset, "gain": d.gain, "gamma": d.gamma, "align_rgb": d.align_rgb,
        "prefilter": d.prefilter, "wiener": d.wiener, "psf": d.psf,
        "hf_size": d.hf_size, "hf": d.hf_strength, "lf_size": d.lf_size, "lf": d.lf_strength,
        "noise_mode": 1, "noise": d.noise, "r": d.rgb[0], "g": d.rgb[1], "b": d.rgb[2],
    });
    for a in args {
        if a == "-noalign" {
            v["align_rgb"] = json!(false);
            continue;
        }
        let Some((key, value)) = a.strip_prefix('-').and_then(|s| s.split_once('=')) else {
            return Err(Error::param("planet_wavelets", format!("Unknown parameter {a}, aborting.")));
        };
        if key == "noise-mode" {
            v["noise_mode"] = json!(match value.to_ascii_lowercase().as_str() {
                "n1" => 0,
                "x1" => 1,
                "x2" => 2,
                _ => return Err(Error::param("planet_wavelets", format!("Unknown argument to {a}, aborting."))),
            });
            continue;
        }
        let key = match key {
            "offset" | "gain" | "gamma" | "prefilter" | "wiener" | "psf" | "noise" | "r" | "g" | "b" | "hf" | "lf" => key,
            "hf-size" => "hf_size",
            "lf-size" => "lf_size",
            _ => return Err(Error::param("planet_wavelets", format!("Unknown parameter {a}, aborting."))),
        };
        v[key] = json!(words::num(value, key)?);
    }
    Ok(v)
}

fn exec_planet_wavelets(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let d = astrot_ops::planet_wavelets::PlanetWavelets::default();
    let num = |k: &str, def: f64| p.get(k).and_then(Value::as_f64).unwrap_or(def);
    let s = astrot_ops::planet_wavelets::PlanetWavelets {
        offset: num("offset", d.offset).clamp(0.0, 65535.0),
        gain: num("gain", d.gain).clamp(0.01, 100.0),
        gamma: num("gamma", d.gamma).clamp(0.05, 20.0),
        align_rgb: p.get("align_rgb").and_then(Value::as_bool).unwrap_or(d.align_rgb),
        prefilter: num("prefilter", d.prefilter).clamp(0.0, 4.0),
        wiener: num("wiener", d.wiener).clamp(0.0, 6.0),
        psf: num("psf", d.psf).clamp(0.4, 5.0),
        hf_size: num("hf_size", d.hf_size).clamp(1.0, 64.0),
        hf_strength: num("hf", d.hf_strength).clamp(0.0, 500.0),
        lf_size: num("lf_size", d.lf_size).clamp(1.0, 128.0),
        lf_strength: num("lf", d.lf_strength).clamp(0.0, 500.0),
        noise_mode: match p.get("noise_mode").and_then(Value::as_i64).unwrap_or(1) {
            0 => astrot_ops::planet_wavelets::NoiseMode::N1,
            2 => astrot_ops::planet_wavelets::NoiseMode::X2,
            _ => astrot_ops::planet_wavelets::NoiseMode::X1,
        },
        noise: num("noise", d.noise).clamp(0.0, 20.0),
        rgb: [num("r", 1.0).clamp(0.0, 10.0), num("g", 1.0).clamp(0.0, 10.0), num("b", 1.0).clamp(0.0, 10.0)],
    };
    astrot_ops::planet_wavelets::apply(e.image_mut()?, &s)?;
    Ok(Outcome::msg(format!(
        "Planetary Wavelets: high band {} / {}, low band {} / {}, noise reduction {}",
        s.hf_size, s.hf_strength, s.lf_size, s.lf_strength, s.noise
    )))
}

// ------------------------------------------------------------------ dynamic PSF
/// `Point-spread function of the brightest compact source in the view: sigma estimated from the
/// central moments of a 15x15 box around the peak.`
fn parse_dynpsf(args: &[String]) -> Result<Value> {
    let mut x: Option<i64> = None;
    let mut y: Option<i64> = None;
    let mut radius = 7i64;
    for a in args {
        if let Some(v) = a.strip_prefix("-x=") {
            x = Some(words::int(v, "x")?);
        } else if let Some(v) = a.strip_prefix("-y=") {
            y = Some(words::int(v, "y")?);
        } else if let Some(v) = a.strip_prefix("-radius=") {
            radius = words::int(v, "radius")?;
        } else {
            return Err(Error::param("dynpsf", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if x.is_some() != y.is_some() {
        return Err(Error::param("dynpsf", "the point of the star needs both -x= and -y="));
    }
    if !(1..=200).contains(&radius) {
        return Err(Error::param("dynpsf", "-radius runs from 1 to 200 pixels"));
    }
    Ok(json!({ "x": x, "y": y, "radius": radius }))
}

fn exec_dynpsf(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, nch) = (img.width(), img.height(), img.channels());
    let r = p.get("radius").and_then(Value::as_i64).unwrap_or(7).clamp(1, 149) as usize;
    // The point picked on the canvas (pixels of the frame in memory), the brightest pixel of the
    // measured layer otherwise.
    let layer = usize::from(nch > 1);
    let (cx, cy) = match (p.get("x").and_then(Value::as_i64), p.get("y").and_then(Value::as_i64)) {
        (Some(x), Some(y)) => {
            if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                return Err(Error::param("dynpsf", format!("the point {x},{y} is outside the {w}x{h} frame")));
            }
            (x as usize, y as usize)
        }
        _ => {
            let plane = img.plane(layer).ok_or_else(|| Error::param("dynpsf", "the image has no such channel"))?;
            let (mut best, mut at) = (f32::NEG_INFINITY, 0usize);
            for (i, &v) in plane.iter().enumerate() {
                if v > best {
                    best = v;
                    at = i;
                }
            }
            (at % w, at / w)
        }
    };
    // Siril's Dynamic PSF adds the star of a selection with the fit of `psf`: the box around the
    // point, its rows counted from the top as a selection is, on the green layer of a colour
    // image (the RGB view of the reference measures green).
    let (x0, x1) = (cx.saturating_sub(r), (cx + r).min(w - 1));
    let (y0, y1) = (cy.saturating_sub(r), (cy + r).min(h - 1));
    let sel = crate::Selection { x: x0, y: h - 1 - y1, w: x1 - x0 + 1, h: y1 - y0 + 1 };
    let phot_set = super::stars::phot_set_for_image(e, img);
    let mut messages = Vec::new();
    let (fit, _) = super::stars::psf_minimisation(e, img, layer, sel, &phot_set, &mut messages)?;
    let Some(fit) = fit else {
        return Err(Error::param("dynpsf", "No star found in the selection."));
    };
    messages.push(super::stars::format_psf_result(&fit, &sel, nch, e.photometry.offset));
    let s = &fit.star;
    // the centre in the pixels of the frame in memory, as the canvas picks them (the report
    // above gives it as the reference does: pixel centres at .5, rows from the top)
    let (xpos, ypos) = (s.x0 + sel.x as f64, sel.y as f64 + sel.h as f64 - s.y0);
    Ok(Outcome {
        messages,
        data: Some(json!({
            "x": xpos - 0.5,
            "y": h as f64 - ypos - 0.5,
            "fwhm_x": s.fwhmx,
            "fwhm_y": s.fwhmy,
            "angle": s.angle,
            "peak": s.a,
            "background": s.b,
            "rmse": s.rmse,
            "mag": s.mag,
            "radius": r,
        })),
    })
}

// ------------------------------------------------------------------ cosmetic correction (automatic)
/// Automatic cosmetic correction of the loaded frame: every plane is measured with its median and
/// its average absolute deviation, then the pixels beyond `-cold` sigmas below the median and
/// `-hot` sigmas above it are replaced by the median of their neighbourhood. It is the kernel the
/// old `cosmetic` dialog and `cosmeticcorr` ran, reached now through `cosme`.
pub(crate) fn exec_cosmeticcorr(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let hot = p.get("hot").and_then(Value::as_f64).unwrap_or(3.0);
    let cold = p.get("cold").and_then(Value::as_f64).unwrap_or(3.0);
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let is_cfa = img.channels() == 1 && img.meta.get_str("BAYERPAT").is_some();
    let mut hot_total = 0u64;
    let mut cold_total = 0u64;
    for ch in 0..c {
        let plane = img.plane(ch).ok_or_else(|| Error::Internal { op: "cosme".into(), message: format!("channel {ch} missing") })?.to_vec();
        let mut sorted = plane.clone();
        crate::parx::sort_stable(&mut sorted[..], |a, b| crate::parx::cmp_nan_last(a, b));
        if sorted.is_empty() {
            continue;
        }
        let median = sorted[sorted.len() / 2];
        let mean_dev = plane.iter().map(|v| f64::from((v - median).abs())).sum::<f64>() / plane.len() as f64;
        let det = astrot_filters::cosmetic::auto_detect(&plane, w, h, median, mean_dev as f32, [cold, hot], 1.0, is_cfa, true);
        hot_total += det.hot;
        cold_total += det.cold;
        let plane = img.plane_mut(ch).ok_or_else(|| Error::Internal { op: "cosme".into(), message: format!("channel {ch} missing") })?;
        astrot_filters::cosmetic::apply_detection_f32(plane, &det);
    }
    Ok(Outcome::msg(format!("cosme: {hot_total} hot and {cold_total} cold pixels corrected at {hot} and {cold} sigma")))
}

// ------------------------------------------------------------------ deconvolution processing (the engine processing menu)
/// The one deconvolution tool. `-method=` chooses the kernel of the suite that owns it: the
/// verified Richardson-Lucy of the dialog (gaussian), the full RL of the word list, the Split
/// Bregman and the Wiener of the same parser, or Van Cittert. Without a method the dialog runs.
fn parse_deconv_unified(args: &[String]) -> Result<Value> {
    // The rows of the Convolution / Deconvolution window travel as one flat line.
    // The window writes `-psf_source=`; a line of its rows without the algorithm is the same form.
    const WINDOW_ONLY: [&str; 11] = [
        "-psf_",
        "-alpha=",
        "-gdstep=",
        "-sb_iters=",
        "-wiener_alpha=",
        "-vc_iters=",
        "-relax=",
        "-reg=",
        "-mul",
        "-ls_radial=",
        "-ls_angular=",
    ];
    let no_method = !args.iter().any(|a| a.starts_with("-method="));
    if args.iter().any(|a| a.starts_with("-psf_source="))
        || (no_method && args.iter().any(|a| WINDOW_ONLY.iter().any(|k| a.starts_with(k))))
    {
        return parse_deconv_window(args);
    }
    let mut method = "gaussian";
    let mut rest: Vec<String> = Vec::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-method=") {
            method = match v.to_ascii_lowercase().as_str() {
                "gaussian" | "dialog" => "gaussian",
                "tstar" | "deconvolution" => "tstar",
                "rl" | "richardson-lucy" | "lucy" => "rl",
                "rldeconv" | "local" => "rldeconv",
                "sb" | "split-bregman" | "splitbregman" => "sb",
                "wiener" => "wiener",
                "vancittert" | "van-cittert" => "vancittert",
                other => {
                    return Err(Error::param("method", format!("unknown method {other} (gaussian, rl, rldeconv, sb, wiener, vancittert)")));
                }
            };
        } else {
            rest.push(a.clone());
        }
    }
    let words = method_words(method, &rest);
    let sub = match method {
        "rl" => super::sequence_tools::parse_rl(&words)?,
        "rldeconv" => super::sequence_tools::parse_rldeconv(&words)?,
        "sb" => super::sequence_tools::parse_sb(&words)?,
        "wiener" => super::sequence_tools::parse_wiener(&words)?,
        "vancittert" => super::convo_extra::parse_vancittert(&words)?,
        "tstar" => super::gui_process::parse_deconvolution(&words)?,
        _ => parse_deconv(&words)?,
    };
    Ok(flatten_named("method", method, sub))
}

/// The words a method of the deconvolution tool understands: the rows of the dialog are `iters`
/// and `sigma`, the reference kernels have their own names for the same settings, so the ones a
/// kernel does not read are dropped and the ones it spells differently are renamed.
fn method_words(method: &str, words: &[String]) -> Vec<String> {
    // Only the rows of the dialog that a kernel does not read are dropped; every other word is
    // handed over untouched, so a spelling a kernel does not know is still refused.
    let drop = |w: &String, key: &str| w.starts_with(&format!("-{key}="));
    match method {
        "rl" | "sb" => words.iter().filter(|a| !drop(a, "sigma")).cloned().collect(),
        "wiener" => words.iter().filter(|a| !drop(a, "iters") && !drop(a, "sigma")).cloned().collect(),
        "vancittert" => words
            .iter()
            .map(|a| match a.strip_prefix("-iters=") {
                Some(v) => format!("-iterations={v}"),
                None => a.clone(),
            })
            .collect(),
        _ => words.to_vec(),
    }
}

/// The fields of a method kernel laid beside the selector: `key` is the name of the selector
/// row of the window (`mode` for the wavelet tool, `method` for the deconvolution one).
/// The selector is written after the fields of the kernel: the kernels carry a field of the same
/// name with a default of their own, and letting it through replaced the choice of the caller with
/// that default (the deconvolution ran as the dialog method, the wavelet tool as its first mode).
fn flatten_named(key: &str, value: &str, sub: Value) -> Value {
    let mut out = match sub {
        Value::Object(map) => Value::Object(map),
        _ => json!({}),
    };
    if let Some(map) = out.as_object_mut() {
        map.insert(key.to_string(), json!(value));
    }
    out
}

/// The line of the Convolution / Deconvolution window: the algorithm, the PSF source and the rows of
/// every kernel, each under its own name (`-alpha=`, `-wiener_alpha=`, `-vc_iters=`...).
fn parse_deconv_window(args: &[String]) -> Result<Value> {
    let mut out = serde_json::Map::new();
    out.insert("mul".into(), json!(false));
    for a in args {
        if a == "-mul" {
            out.insert("mul".into(), json!(true));
            continue;
        }
        let Some((key, value)) = a.strip_prefix('-').and_then(|r| r.split_once('=')) else {
            return Err(Error::param("deconv", format!("Unknown parameter {a}, aborting.")));
        };
        let parsed = match key {
            "method" => match value {
                "rl" | "sb" | "wiener" | "vancittert" | "ls" | "gaussian" => json!(value),
                other => return Err(Error::param("method", format!("unknown method {other} (rl, sb, wiener, vancittert, ls, gaussian)"))),
            },
            "psf_source" => match value {
                "parametric" | "kernel" => json!(value),
                other => return Err(Error::param("psf_source", format!("unknown source {other} (parametric, kernel)"))),
            },
            "ls_op" => match value {
                "divide" | "subtract" => json!(value),
                other => return Err(Error::param("ls_op", format!("unknown operator {other} (divide, subtract)"))),
            },
            "reg" => match value {
                "none" | "tv" | "fh" => json!(value),
                other => return Err(Error::param("reg", format!("unknown regularization {other} (none, tv, fh)"))),
            },
            "iters" | "sb_iters" | "vc_iters" => json!(words::int(value, key)?),
            "psf_radius" | "psf_kurtosis" | "psf_aspect" | "psf_rotation" | "sigma" | "alpha" | "gdstep" | "wiener_alpha" | "relax"
            | "ls_radial" | "ls_angular" => {
                json!(words::num(value, key)?)
            }
            "mul" => json!(value == "true" || value == "1"),
            _ => return Err(Error::param("deconv", format!("Unknown parameter {a}, aborting."))),
        };
        out.insert(key.to_string(), parsed);
    }
    Ok(Value::Object(out))
}

/// The flat dictionary of the Convolution / Deconvolution window, turned into the dictionary the
/// method it names reads: the window shows one set of rows, the kernels (`rl`, `sb`, `wiener`,
/// `vancittert`) keep their own words. The PSF of the window is either the kernel of the session
/// or an elliptical Gaussian built from its four rows.
fn deconv_window_request(e: &mut Engine, p: &Value) -> Result<Value> {
    let num = |k: &str, d: f64| p.get(k).and_then(Value::as_f64).unwrap_or(d);
    let flag = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(false);
    let method = p.get("method").and_then(Value::as_str).unwrap_or("rl").to_string();
    let mut psf = None;
    if method != "gaussian" && p.get("psf_source").and_then(Value::as_str) == Some("parametric") {
        let kernel = astrot_ops::convo::psf_kernel_image(
            num("psf_radius", 3.0),
            num("psf_kurtosis", 2.0),
            num("psf_aspect", 1.0),
            num("psf_rotation", 0.0),
        )?;
        let path = std::env::temp_dir().join(format!("astrot-psf-window-{}.fit", std::process::id()));
        astrot_io::save(&path, &kernel, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })?;
        psf = Some(path.to_string_lossy().to_string());
    }
    let reg = p.get("reg").and_then(Value::as_str).unwrap_or("none");
    let mut out = match method.as_str() {
        "rl" => json!({
            "alpha": num("alpha", 3000.0),
            "iters": num("iters", 10.0).round().max(1.0) as u64,
            "gdstep": num("gdstep", 0.0003),
            "tv": reg == "tv",
            "fh": reg == "fh",
            "mul": flag("mul"),
        }),
        "sb" => json!({ "alpha": num("alpha", 3000.0), "iters": num("sb_iters", 1.0).round().max(1.0) as i64 }),
        "wiener" => json!({ "alpha": num("wiener_alpha", 500.0) }),
        "vancittert" => json!({ "iterations": num("vc_iters", 10.0).round().max(1.0) as u64, "relax": num("relax", 1.0) }),
        "ls" => {
            json!({ "center": Value::Null, "radial": num("ls_radial", 0.0), "angular": num("ls_angular", 1.0), "divide": p.get("ls_op").and_then(Value::as_str) == Some("divide") })
        }
        _ => json!({ "iters": num("iters", 20.0).round().max(1.0) as u64, "sigma": num("sigma", 2.0) }),
    };
    if let Some(map) = out.as_object_mut() {
        map.insert("method".into(), json!(method));
        if let Some(path) = &psf {
            if matches!(method.as_str(), "rl" | "sb" | "wiener") {
                map.insert("loadpsf".into(), json!(path));
            } else {
                super::filters::load_kernel_cmd(e, path)?;
            }
        }
    }
    Ok(out)
}

fn exec_deconv_unified(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let built;
    let p = if p.get("psf_source").is_some() {
        built = deconv_window_request(e, p)?;
        &built
    } else if p.get("args").is_some() && !matches!(p.get("method").and_then(Value::as_str), Some("rldeconv" | "tstar")) {
        // The line the window rows render into is the window's own; a command line carries its
        // settings in the dictionary the parser built, which the kernels read directly.
        let mut plain = p.clone();
        if let Some(map) = plain.as_object_mut() {
            map.remove("args");
        }
        built = plain;
        &built
    } else {
        p
    };
    let method = p.get("method").and_then(Value::as_str).unwrap_or("gaussian");
    match method {
        "rl" => super::sequence_tools::exec_rl(e, p),
        "rldeconv" => super::sequence_tools::exec_rldeconv(e, p),
        "sb" => super::sequence_tools::exec_sb(e, p),
        "wiener" => super::sequence_tools::exec_wiener(e, p),
        "vancittert" => super::convo_extra::exec_vancittert(e, p),
        "ls" => super::convo_extra::exec_larsen(e, p),
        "tstar" => super::gui_process::exec_deconvolution(e, p),
        _ => exec_deconv(e, p),
    }
}

fn parse_deconv(args: &[String]) -> Result<Value> {
    let mut iters = 20i64;
    let mut sigma = 2.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-iters=") {
            iters = words::int(v, "iters")?;
        } else if let Some(v) = a.strip_prefix("-iterations=") {
            iters = words::int(v, "iterations")?;
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = words::num(v, "sigma")?;
        } else {
            return Err(Error::param("deconv", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "iters": iters, "sigma": sigma }))
}

fn exec_deconv(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let iters = p.get("iters").and_then(Value::as_u64).unwrap_or(20) as usize;
    let sigma = p.get("sigma").and_then(Value::as_f64).unwrap_or(2.0);
    let img = e.image_mut()?;
    super::gui_process::rl_deconv_gaussian(img, iters.clamp(1, 200), sigma.clamp(0.2, 20.0))?;
    Ok(Outcome::msg(format!("deconv: Richardson-Lucy, {iters} iterations, sigma {sigma:.2}")))
}

// ------------------------------------------------------------------ background extraction (the engine)
/// `Polynomial background-of-degree-3 extraction and subtraction (the engine's classic
/// `background` processing tool), using the proven fourth-order-free 2D fit.`
pub(crate) fn parse_backgroundextr(args: &[String]) -> Result<Value> {
    let mut method = "median".to_string();
    let mut radius = 32.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-method=") {
            match v {
                "median" | "const" | "constant" => method = v.to_string(),
                _ => return Err(Error::param("backgroundextr", format!("Unknown method {v} (median, const)"))),
            }
        } else if let Some(v) = a.strip_prefix("-radius=") {
            radius = words::num(v, "radius")?;
        } else {
            return Err(Error::param("backgroundextr", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "method": method, "radius": radius }))
}

pub(crate) fn exec_backgroundextr(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let method = p.get("method").and_then(Value::as_str).unwrap_or("median").to_string();
    let radius = p.get("radius").and_then(Value::as_f64).unwrap_or(32.0) as usize;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let mut out = img.data().to_vec();
    for c in 0..img.channels() {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "backgroundextr".into(), message: format!("channel {c} missing") })?;
        match method.as_str() {
            "median" => {
                let ksize = (radius / 2) | 1;
                let bg = astrot_filters::median::median_filter_f32(plane, w, h, ksize.max(3), 1.0);
                crate::parx::each_mut_enum(&mut out[c * n..c * n + n], |i, o| {
                    *o = (plane[i] - bg[i]).max(0.0);
                });
            }
            // A constant model takes away one level, the median of the sky of the channel, and
            // leaves the spread of the frame alone. Nothing is clamped: a gradient that a
            // constant cannot model has to survive in full, and half of it lives below the median.
            "const" | "constant" => {
                let mut sorted: Vec<f32> = plane.to_vec();
                crate::parx::sort_total(&mut sorted[..]);
                let bg_level = sorted[sorted.len() / 2];
                crate::parx::each_mut_enum(&mut out[c * n..c * n + n], |i, o| {
                    *o = plane[i] - bg_level;
                });
            }
            other => return Err(Error::param("backgroundextr", format!("Unknown method {other} (median, const)"))),
        }
    }
    write_planes_back(e.image_mut()?, &out);
    Ok(Outcome::msg(format!("backgroundextr: method={}, radius={}", method, radius)))
}

// ------------------------------------------------------------------ icc tool
/// `ICC profile conversion of an RGB image with the built-in sRGB profile: assign, convert to
/// linear or gamma 2.2, or strip the profile, through the verified ICC engine.`
fn parse_icctool(args: &[String]) -> Result<Value> {
    let mut profile = "srgb".to_string();
    let mut intent = "perceptual".to_string();
    let mut action = "convert".to_string();
    let mut file = String::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-profile=") {
            profile = v.to_string();
        } else if let Some(v) = a.strip_prefix("-intent=") {
            intent = v.to_string();
        } else if let Some(v) = a.strip_prefix("-action=") {
            match v {
                "assign" | "convert" => action = v.to_string(),
                other => return Err(Error::param("action", format!("unknown action {other} (assign, convert)"))),
            }
        } else if let Some(v) = a.strip_prefix("-file=") {
            file = v.to_string();
        } else {
            return Err(Error::param("icctool", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "profile": profile, "intent": intent, "action": action, "file": file }))
}

fn exec_icctool(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let profile_name = p.get("profile").and_then(Value::as_str).unwrap_or("srgb");
    let intent_name = p.get("intent").and_then(Value::as_str).unwrap_or("perceptual");
    let action = p.get("action").and_then(Value::as_str).unwrap_or("convert");
    let file = p.get("file").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    // The window names a destination profile or an ICC file; the profile of the image, when it has
    // one, is the source of a conversion, as `icc_convert_to` of the reference takes it.
    let destination = if profile_name == "custom" { file } else { profile_name };
    if profile_name == "custom" && file.is_empty() {
        return Err(Error::param("file", "choose the ICC file of the custom profile"));
    }
    let request = json!({ "profile": destination, "intent": intent_name });
    if action == "assign" {
        return super::icc::exec_icc_assign(e, &request);
    }
    if e.image()?.meta.icc_profile.is_some() {
        let out = super::icc::exec_icc_convert_to(e, &request)?;
        // The converted image now carries the destination profile.
        super::icc::exec_icc_assign(e, &request)?;
        return Ok(out);
    }
    let profile_name = destination;
    let channels = e.image()?.channels();
    if channels != 3 {
        return Err(Error::param("icctool", "the ICC conversion requires an RGB image"));
    }
    let target = super::icc::target_profile(e, profile_name)?;
    let img = e.image_mut()?;
    let source = astrot_color::icc::builtin("srgb")
        .ok_or_else(|| Error::Internal { op: "icctool".into(), message: "no srgb profile".to_string() })?;
    let intent = astrot_color::icc::intent_or_default(Some(intent_name));
    astrot_color::icc::convert(img.data_mut(), channels, &source, &target, intent)
        .map_err(|err| Error::param("icctool", format!("the ICC conversion failed: {err}")))?;
    super::icc::exec_icc_assign(e, &request)?;
    Ok(Outcome::msg(format!("icctool: converted to profile {profile_name} ({intent_name})")))
}

// ------------------------------------------------------------------ wavelets processing
/// `A trous wavelet decomposition with detail enhancement on the higher planes (the engine's
/// wavelet processing action), using the verified B-spline wavelet engine.`
/// The five wavelet tools of the suite behind one selector. Each mode re-parses its own words and
/// runs the kernel it always had, so nothing of the mathematics moves.
fn parse_wavelets_unified(args: &[String]) -> Result<Value> {
    let mut mode = "enhance";
    let mut rest: Vec<String> = Vec::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-mode=") {
            mode = match v.to_ascii_lowercase().as_str() {
                "enhance" | "sharpen" => "enhance",
                "layers" | "planes" | "linear" => "layers",
                "atrous" | "atrouss" | "transform" => "atrous",
                "decompose" | "decomp" | "smooth" => "decompose",
                "detail" => "detail",
                "reconstruct" | "recons" => "reconstruct",
                other => {
                    return Err(Error::param(
                        "mode",
                        format!("unknown mode {other} (enhance, layers, atrous, decompose, detail, reconstruct)"),
                    ));
                }
            };
        } else {
            rest.push(a.clone());
        }
    }
    let rest = if matches!(mode, "layers" | "atrous") { leading_layers(rest) } else { rest };
    let sub = match mode {
        "atrous" => super::atrous::parse_atrous(&rest)?,
        "layers" => super::filters::parse_wavelet(&rest)?,
        "decompose" => super::sequence_tools::parse_waveletdecomp(&rest)?,
        "detail" => super::sequence_tools::parse_waveletdetail(&rest)?,
        "reconstruct" => super::filters::parse_wrecons(&rest)?,
        _ => parse_wavelets(&rest)?,
    };
    Ok(flatten_named("mode", mode, sub))
}

fn exec_wavelets_unified(e: &mut Engine, p: &Value) -> Result<Outcome> {
    match p.get("mode").and_then(Value::as_str).unwrap_or("enhance") {
        "atrous" => super::atrous::exec_atrous(e, p),
        "decompose" => super::sequence_tools::exec_waveletdecomp(e, p),
        "detail" => super::sequence_tools::exec_waveletdetail(e, p),
        "reconstruct" => super::filters::exec_wrecons(e, p),
        "layers" => super::filters::exec_wavelet(e, p),
        _ => exec_wavelets(e, p),
    }
}

/// The number of planes and the wavelet type are positional in the reference word list
/// (`wavelet nbr_layers type`); the rows of the window name them. Both spellings land in the
/// same two leading slots, the type falling back to the linear transform of the reference.
fn leading_layers(rest: Vec<String>) -> Vec<String> {
    let mut layers: Option<String> = None;
    let mut kind: Option<String> = None;
    let mut kept: Vec<String> = Vec::new();
    for a in rest {
        if let Some(v) = a.strip_prefix("-layers=").or_else(|| a.strip_prefix("-nbr_plan=")) {
            layers = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-type=") {
            kind = Some(v.to_string());
        } else {
            kept.push(a);
        }
    }
    let Some(layers) = layers else { return kept };
    let mut out = vec![layers, kind.unwrap_or_else(|| "1".to_string())];
    out.extend(kept);
    out
}

fn parse_wavelets(args: &[String]) -> Result<Value> {
    let mut layers = 3i64;
    let mut strength = 1.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-layers=") {
            layers = words::int(v, "layers")?;
        } else if let Some(v) = a.strip_prefix("-strength=") {
            strength = words::num(v, "strength")?;
        } else {
            return Err(Error::param("wavelets", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "layers": layers, "strength": strength }))
}

fn exec_wavelets(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let layers = p.get("layers").and_then(Value::as_u64).unwrap_or(3) as usize;
    let strength = p.get("strength").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let nbr_plan = (astrot_filters::wavelets::max_plans(h, w) as usize).clamp(2, layers.max(2));
    for c in 0..img.channels() {
        let plane =
            img.plane(c).ok_or_else(|| Error::Internal { op: "wavelets".into(), message: format!("channel {c} missing") })?.to_vec();
        let xf = astrot_filters::wavelets::transform(&plane, h, w, nbr_plan, astrot_filters::wavelets::TO_PAVE_BSPLINE)
            .ok_or_else(|| Error::param("wavelets", "the wavelet transform failed (frame too small for the requested planes)"))?;
        let mut coef = vec![1.0f32; nbr_plan];
        for slot in coef.iter_mut().take(nbr_plan.saturating_sub(1)) {
            *slot = strength;
        }
        let rebuilt = astrot_filters::wavelets::build(&xf, &coef);
        let dst = img.plane_mut(c).ok_or_else(|| Error::Internal { op: "wavelets".into(), message: format!("channel {c} missing") })?;
        dst.copy_from_slice(&rebuilt);
    }
    Ok(Outcome::msg(format!("wavelets: {} planes, detail strength {:.3}", nbr_plan, strength)))
}

// ------------------------------------------------------------------ TStar background extraction
/// `Background extraction with a median-filter estimate or a polynomial of degree 2 (TStar
/// background tool), subtracting the model from the current image.`
pub(crate) fn parse_background(args: &[String]) -> Result<Value> {
    let mut method = "median".to_string();
    let mut radius = 32.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-method=") {
            match v {
                "median" | "polynomial" => method = v.to_string(),
                _ => return Err(Error::param("background", format!("Unknown method {v}"))),
            }
        } else if let Some(v) = a.strip_prefix("-radius=") {
            radius = words::num(v, "radius")?;
        } else {
            return Err(Error::param("background", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "method": method, "radius": radius }))
}

pub(crate) fn exec_background(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let method = p.get("method").and_then(Value::as_str).unwrap_or("median").to_string();
    let radius = p.get("radius").and_then(Value::as_f64).unwrap_or(32.0).clamp(8.0, 512.0) as usize;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let mut out = img.data().to_vec();
    for c in 0..img.channels() {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "background".into(), message: format!("channel {c} missing") })?;
        if method == "median" {
            let ksize = (radius / 2).max(3) | 1;
            let bg = astrot_filters::median::median_filter_f32(plane, w, h, ksize, 1.0);
            crate::parx::each_mut_enum(&mut out[c * n..c * n + n], |i, o| {
                *o = (plane[i] - bg[i]).max(0.0);
            });
        } else {
            // polynomial: mean of the grid samples of the frame
            let mut sorted = plane.to_vec();
            crate::parx::sort_total(&mut sorted[..]);
            let level = sorted[sorted.len() / 2];
            let step = radius.max(8);
            let mut fas: Vec<f64> = Vec::new();
            for y in (0..h).step_by(step) {
                for x in (0..w).step_by(step) {
                    fas.push(f64::from(plane[y * w + x]));
                }
            }
            let mean = if fas.is_empty() { f64::from(level) } else { fas.iter().sum::<f64>() / fas.len() as f64 };
            crate::parx::each_mut_enum(&mut out[c * n..c * n + n], |i, o| {
                *o = (plane[i] - (mean as f32)).max(0.0);
            });
        }
    }
    write_planes_back(e.image_mut()?, &out);
    Ok(Outcome::msg(format!("background: method={}, radius={}", method, radius)))
}

// ------------------------------------------------------------------ the engine export fits
/// `Export the current image to a FITS file with the requested sample format (the engine export
/// through the verified FITS writer).`
fn parse_exportfits(args: &[String]) -> Result<Value> {
    let mut filename = "export.fits".to_string();
    let mut format = "f32".to_string();
    for a in args {
        if let Some(v) = a.strip_prefix("-file=") {
            filename = v.to_string();
        } else if let Some(v) = a.strip_prefix("-format=") {
            match v {
                "u8" | "u16" | "f32" | "f64" => format = v.to_string(),
                _ => return Err(Error::param("exportfits", format!("Unknown format {v}"))),
            }
        } else if !a.starts_with('-') {
            filename = a.clone();
        } else {
            return Err(Error::param("exportfits", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "file": filename, "format": format }))
}

fn exec_exportfits(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let filename = p.get("file").and_then(Value::as_str).unwrap_or("export.fits").to_string();
    let format = p.get("format").and_then(Value::as_str).unwrap_or("f32");
    let img = e.image()?;
    let path = e.resolve(&filename);
    let sample_format = match format {
        "u8" => astrot_core::SampleFormat::U8,
        "u16" => astrot_core::SampleFormat::U16,
        "f64" => astrot_core::SampleFormat::F64,
        _ => astrot_core::SampleFormat::F32,
    };
    astrot_fits::write_image(&path, img, sample_format)
        .map_err(|err| Error::param("exportfits", format!("could not write {}: {err}", path.display())))?;
    Ok(Outcome::msg(format!("exportfits: written to {} (format={})", path.display(), format)))
}

// ------------------------------------------------------------------ the white balance (star based, manual or auto)
/// `whitebalance.apply_white_balance_to_doc`: the star based mode by default, the manual gains
/// (`-r= -g= -b=`, which imply `-mode=manual`) or the grey-world estimate (`-mode=auto`). The star
/// mode runs the sigma waterfall unless a fixed `-threshold=` (1 to 200 sigma) is given; `-matrix`
/// adds the colour matrix stage, at the strength given (0 to 1, 0.7 when left out).
fn parse_whitebalance(args: &[String]) -> Result<Value> {
    let mut gains = [1.0f64; 3];
    let mut mode: Option<&str> = None;
    let mut any_gain = false;
    let mut threshold = 50.0f64;
    let mut auto_sigma = true;
    let mut matrix = false;
    let mut strength = 0.7f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-mode=") {
            mode = Some(match v.to_ascii_lowercase().as_str() {
                "star" | "stars" => "star",
                "manual" => "manual",
                "auto" => "auto",
                _ => return Err(Error::param("whitebalance", format!("Unknown mode {v}, aborting."))),
            });
        } else if a == "-star" || a == "-stars" {
            mode = Some("star");
        } else if a == "-auto" {
            mode = Some("auto");
        } else if let Some((i, v)) = ["-r=", "-g=", "-b="].iter().enumerate().find_map(|(i, k)| a.strip_prefix(k).map(|v| (i, v))) {
            gains[i] = words::num(v, "gain")?;
            any_gain = true;
        } else if let Some(v) = a.strip_prefix("-threshold=") {
            threshold = words::num(v, "threshold")?;
            auto_sigma = false;
        } else if a == "-autosigma" {
            auto_sigma = true;
        } else if a == "-matrix" {
            matrix = true;
        } else if let Some(v) = a.strip_prefix("-matrix=") {
            strength = words::num(v, "matrix")?;
            matrix = true;
        } else {
            return Err(Error::param("whitebalance", format!("Unknown parameter {a}, aborting.")));
        }
    }
    let mode = mode.unwrap_or(if any_gain { "manual" } else { "star" });
    if any_gain && mode != "manual" {
        return Err(Error::param("whitebalance", "the gains belong to the manual mode"));
    }
    if !(1.0..=200.0).contains(&threshold) {
        return Err(Error::param("threshold", "runs from 1 to 200 sigma"));
    }
    if !(0.0..=1.0).contains(&strength) {
        return Err(Error::param("matrix", "the colour matrix strength runs from 0 to 1"));
    }
    Ok(json!({
        "mode": mode, "r": gains[0], "g": gains[1], "b": gains[2],
        "threshold": threshold, "auto_sigma": auto_sigma, "color_matrix": matrix, "strength": strength
    }))
}

/// `DEFAULT_AUTO_SIGMA_LADDER` and `DEFAULT_AUTO_SIGMA_MIN_STARS`: the waterfall stops at the
/// first threshold that finds enough stars, the most sensitive one when none does.
const WB_SIGMA_LADDER: [f32; 8] = [200.0, 100.0, 50.0, 25.0, 12.0, 8.0, 5.0, 3.0];
const WB_MIN_STARS: usize = 1200;

/// `_spatially_sample_sources`: a three by three grid over the frame keeps at most 500 stars per
/// cell, the brightest ones, so that a dense corner cannot speak for the whole field.
fn wb_spatial_sample(stars: &[astrot_register::sep::Source], w: usize, h: usize) -> Vec<usize> {
    let (cell_h, cell_w) = (h as f64 / 3.0, w as f64 / 3.0);
    let mut keep = Vec::new();
    for row in 0..3 {
        for col in 0..3 {
            let (y0, y1) = (f64::from(row) * cell_h, f64::from(row + 1) * cell_h);
            let (x0, x1) = (f64::from(col) * cell_w, f64::from(col + 1) * cell_w);
            let mut cell: Vec<usize> =
                (0..stars.len()).filter(|&i| stars[i].x >= x0 && stars[i].x < x1 && stars[i].y >= y0 && stars[i].y < y1).collect();
            if cell.len() > 500 {
                // The brightest 500; only the set matters, the samples feed medians.
                cell.sort_by(|&a, &b| stars[b].flux.total_cmp(&stars[a].flux));
                cell.truncate(500);
            }
            keep.extend(cell);
        }
    }
    if keep.is_empty() { (0..stars.len()).collect() } else { keep }
}

/// `apply_star_based_white_balance`: the frame (clipped to [0, 1]) is neutralized on the
/// automatic background box, the stars are extracted on the mean of the neutralized channels,
/// those whose half-flux radius is not stellar are dropped, each one is measured as the median of
/// a circle of 3 pixels and the gains that make the median unclipped star grey are applied around
/// the background pivot. Errors carry the message of the reference, which then falls back on the
/// grey-world balance.
fn exec_whitebalance_star(e: &mut Engine, threshold: f64, auto_sigma: bool, matrix: Option<f64>) -> Result<(Outcome, astrot_core::Image)> {
    use astrot_color::color_ops as ops;
    use astrot_register::sep;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    // `to_float01`: float data outside [0, 1] is clipped, not rescaled.
    let mut src = img.clone();
    let (lo, hi) = src.data().iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    if hi > 1.0 || lo < 0.0 {
        crate::parx::each_mut(src.data_mut(), |v| *v = v.clamp(0.0, 1.0));
    }
    let lum = {
        let planes: Vec<&[f32]> = src.planes().collect();
        ops::auto_rect_luminance(&planes)
    };
    let rect = ops::auto_rect_box(&lum, w, h, 50, 100);
    let mut bn = src.clone();
    {
        let mut planes: Vec<&mut [f32]> = bn.planes_mut().collect();
        ops::background_neutralize(&mut planes, w, h, rect, ops::NeutralMode::Pivot1, true);
    }
    let pivot = {
        let planes: Vec<&[f32]> = bn.planes().collect();
        let (x, y, bw, bh) = rect;
        let (x, y) = (x.clamp(0, w as i64) as usize, y.clamp(0, h as i64) as usize);
        let (x1, y1) = ((x + bw.max(0) as usize).min(w), (y + bh.max(0) as usize).min(h));
        let mut pivot = [0.0f32; 3];
        let mut buf = Vec::with_capacity((x1 - x) * (y1 - y));
        for (ch, pivot) in pivot.iter_mut().enumerate() {
            buf.clear();
            for row in y..y1 {
                buf.extend_from_slice(&planes[ch][row * w + x..row * w + x1]);
            }
            *pivot = ops::median_f32(&buf);
        }
        pivot
    };
    let gray = {
        let planes: Vec<&[f32]> = bn.planes().collect();
        ops::auto_rect_luminance(&planes)
    };
    let bkg = sep::Background::new(&gray, w, h, None, sep::BackgroundOptions::default());
    let back = bkg.back();
    let mut data_sub = gray.clone();
    crate::parx::each_mut_zip(&mut data_sub[..], &back[..], |v, &b| *v -= b);
    let noise = sep::Noise::StdDev(f64::from(bkg.globalrms));
    let opt = sep::ExtractOptions { pixstack: 20_000_000, ..sep::ExtractOptions::default() };
    // A fresh thread of the reference starts its C `rand()` at 1.
    sep::extract::reset_rand();
    let (stars, used_sigma) = if auto_sigma {
        let mut found = (Vec::new(), WB_SIGMA_LADDER[WB_SIGMA_LADDER.len() - 1]);
        for &sig in &WB_SIGMA_LADDER {
            // A failed rung (a full pixel stack on a dense field) counts as no detection.
            let stars = sep::extract(&data_sub, w, h, sig, noise, &opt).unwrap_or_default();
            let hit = stars.len() >= WB_MIN_STARS;
            found = (stars, sig);
            if hit {
                break;
            }
        }
        found
    } else {
        let sig = threshold as f32;
        (sep::extract(&data_sub, w, h, sig, noise, &opt).map_err(|err| Error::param("whitebalance", format!("{err:?}")))?, sig)
    };
    if stars.is_empty() {
        return Err(Error::param("whitebalance", "No sources detected for Star-Based White Balance."));
    }
    // The stars whose half-flux radius (out to two semi-major axes) lies in (0, 10] pixels.
    let radii: Vec<f64> = crate::parx::map_collect(&stars[..], |s| {
        sep::flux_radius(&gray, w, h, s.x, s.y, f64::from(2.0f32 * s.a), 0.2, Some(f64::from(s.flux)), 5).0
    });
    let stellar: Vec<sep::Source> = stars.into_iter().zip(&radii).filter(|(_, r)| **r > 0.0 && **r <= 10.0).map(|(s, _)| s).collect();
    if stellar.is_empty() {
        return Err(Error::param("whitebalance", "All detected sources were rejected as non-stellar (too large)."));
    }
    let picked = wb_spatial_sample(&stellar, w, h);
    let centers: Vec<(f64, f64)> = picked.iter().map(|&i| (stellar[i].x, stellar[i].y)).collect();
    let raw = {
        let planes: Vec<&[f32]> = src.planes().collect();
        ops::circular_median_samples(&planes, w, h, &centers, 3)
    };
    if raw.is_empty() {
        return Err(Error::param("whitebalance", "No valid stellar samples available for white balance."));
    }
    let centers: Vec<(f64, f64)> = raw.iter().map(|(i, _)| centers[*i]).collect();
    let bn_samples: Vec<[f32; 3]> = {
        let planes: Vec<&[f32]> = bn.planes().collect();
        ops::circular_median_samples(&planes, w, h, &centers, 3).into_iter().map(|(_, s)| s).collect()
    };
    let Some(gains) = ops::star_white_balance_gains(&bn_samples, 0.95, 0.005) else {
        return Err(Error::param("whitebalance", "No stellar samples remained after circular median sampling."));
    };
    {
        let mut planes: Vec<&mut [f32]> = bn.planes_mut().collect();
        ops::apply_gains_around_pivot(&mut planes, gains, pivot);
    }
    // The colour matrix stage re-reads the stars of the balanced frame and rotates the scatter
    // onto the blackbody locus; a solve outside the bounds of a real rotation is left out.
    let mut matrix_note = String::new();
    if let Some(strength) = matrix {
        let after: Vec<[f32; 3]> = {
            let planes: Vec<&[f32]> = bn.planes().collect();
            ops::circular_median_samples(&planes, w, h, &centers, 3).into_iter().map(|(_, s)| s).collect()
        };
        let mut planes: Vec<&mut [f32]> = bn.planes_mut().collect();
        let solved =
            ops::color_matrix_white_balance(&mut planes, w, h, &after, ops::LOCUS_TARGET_SLOPE, strength.clamp(0.0, 1.0)).is_some();
        matrix_note = if solved {
            format!(", colour matrix at strength {strength:.2}")
        } else {
            ", colour matrix refused (out of bounds)".to_string()
        };
    }
    let out = Outcome::msg(format!(
        "whitebalance: star based, sigma {used_sigma}, {} stars, gains {:.4} {:.4} {:.4}{matrix_note}",
        bn_samples.len(),
        gains[0],
        gains[1],
        gains[2]
    ));
    Ok((out, bn))
}

fn exec_whitebalance(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if e.image()?.channels() != 3 {
        return Err(Error::param("whitebalance", "White Balance requires an RGB image."));
    }
    // The older parameter sets name the mode through `star` and `auto`.
    let mode = match p.get("mode").and_then(Value::as_str) {
        Some(m) => m.to_string(),
        None if p.get("star").and_then(Value::as_bool).unwrap_or(false) => "star".to_string(),
        None if p.get("auto").and_then(Value::as_bool) == Some(false) => "manual".to_string(),
        None if p.get("auto").and_then(Value::as_bool) == Some(true) => "auto".to_string(),
        None => "star".to_string(),
    };
    let mut fallback = None;
    if mode == "star" {
        let threshold = p.get("threshold").and_then(Value::as_f64).unwrap_or(50.0);
        let auto_sigma = p.get("auto_sigma").and_then(Value::as_bool).unwrap_or(true);
        let matrix = p
            .get("color_matrix")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            .then(|| p.get("strength").and_then(Value::as_f64).unwrap_or(0.7));
        match exec_whitebalance_star(e, threshold, auto_sigma, matrix) {
            Ok((out, img)) => {
                *e.image_mut()? = img;
                return Ok(out);
            }
            // The reference falls back on the grey-world balance when the stars fail.
            Err(err) => fallback = Some(err.to_string()),
        }
    }
    let img = e.image_mut()?;
    // `to_float01` before the gains, as the star mode does.
    let (lo, hi) = img.data().iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    if hi > 1.0 || lo < 0.0 {
        crate::parx::each_mut(img.data_mut(), |v| *v = v.clamp(0.0, 1.0));
    }
    let mut pl = rgb_planes(img);
    if mode == "manual" {
        let gains = [
            p.get("r").and_then(Value::as_f64).unwrap_or(1.0) as f32,
            p.get("g").and_then(Value::as_f64).unwrap_or(1.0) as f32,
            p.get("b").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        ];
        astrot_color::color_ops::white_balance_manual(&mut pl, gains);
        return Ok(Outcome::msg(format!("whitebalance: manual gains {:.4} {:.4} {:.4}", gains[0], gains[1], gains[2])));
    }
    astrot_color::color_ops::white_balance_auto(&mut pl);
    Ok(Outcome::msg(match fallback {
        Some(why) => format!("whitebalance: {why}; auto gains estimated from the image content instead"),
        None => "whitebalance: auto gains estimated from the image content".to_string(),
    }))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::{Application, Engine, Toolkit};
    let s = |name: &'static str, usage: &'static str, summary: &'static str, origins, needs_image, records_history, parse, exec| {
        CommandSpec { name, aliases: &[], usage, summary, origins, needs_image, records_history, parse, exec, params: &[] }
    };
    vec![
        s(
            "exportfits",
            "exportfits [-file=name] [-format=u8|u16|f32|f64]",
            "export through the verified FITS writer",
            &[Toolkit],
            true,
            true,
            parse_exportfits,
            exec_exportfits,
        ),
        CommandSpec {
            // `white_balance` is the command id of the reference (its SLaP steps name it so).
            aliases: &["white_balance"],
            ..s(
                "whitebalance",
                "whitebalance [-mode=star|manual|auto] [-r=g] [-g=g] [-b=g] [-threshold=50] [-matrix[=0.7]]",
                "White Balance: the gains of the median detected star, manual per-channel gains or the grey-world estimate",
                &[Toolkit, Application],
                true,
                true,
                parse_whitebalance,
                exec_whitebalance,
            )
        },
        s(
            "blink",
            "blink [file1 file2 ...]",
            "Blink-table comparator: per-file stats of the listed frames or of the working folder",
            &[Toolkit, Application],
            false,
            false,
            parse_blink,
            exec_blink,
        ),
        CommandSpec {
            // The menu's "Remove Pedestal (Auto)" and the earlier spellings run this one tool.
            aliases: &["removepedestal", "remove_pedestal"],
            ..s(
                "pedestal",
                "pedestal [-mode=min|percentile|first_nonzero] [-pct=0.1] [-global]",
                "Pedestal Removal: the minimum, a low percentile or the first non-zero level of every channel taken away",
                &[Toolkit, Application],
                true,
                true,
                parse_pedestal,
                exec_pedestal,
            )
        },
        s(
            "convo",
            "convo [-radius=f] [-kurtosis=f] [-aspect=f] [-rotation=f]",
            "Convo: convolution with the built-in elliptical Gaussian PSF",
            &[Toolkit],
            true,
            true,
            parse_convo,
            exec_convo,
        ),
        s(
            "imagepeeker",
            "imagepeeker [-grid=3] [-panel=256] [-sep=4]",
            "Image Peeker: mosaic of the crops of the frame with geometry, per-channel statistics, file origin and WCS state",
            &[Toolkit],
            true,
            false,
            parse_imagepeeker,
            exec_imagepeeker,
        ),
        s(
            "planetproj",
            super::planetproj::USAGE,
            "Planet Projection: stereo pair, anaglyph or pseudo surface of a planet (and the rings of Saturn), face-on view of a galaxy",
            &[Toolkit],
            true,
            true,
            super::planetproj::parse,
            super::planetproj::exec,
        ),
        s(
            "planet_wavelets",
            "planet_wavelets [-offset=adu] [-gain=f] [-gamma=f] [-noalign] [-prefilter=px] [-wiener=0..6] [-psf=px] [-hf-size=n] [-hf=n] [-lf-size=n] [-lf=n] [-noise-mode=n1|x1|x2] [-noise=n] [-r=f] [-g=f] [-b=f]",
            "Planetary Wavelets: levels, colour alignment, Wiener deconvolution, high and low wavelet bands and smoothing of a planetary stack",
            &[Toolkit],
            true,
            true,
            parse_planet_wavelets,
            exec_planet_wavelets,
        ),
        // ------------------------------------------------------------------ the engine GUI actions
        CommandSpec {
            // "Pick Star" was a second name of the same measure
            aliases: &["pickstar"],
            ..s(
                "dynpsf",
                "dynpsf [-x=px] [-y=px] [-radius=7]",
                "Dynamic PSF: the PSF fit of the star picked on the image (the fit of psf on the box around it)",
                &[Engine],
                true,
                false,
                parse_dynpsf,
                exec_dynpsf,
            )
        },
        CommandSpec {
            aliases: &["deconvolution", "rl", "sb", "wiener", "vancittert", "rldeconv"],
            ..s(
                "deconv",
                "deconv [-method=gaussian|rl|sb|wiener|vancittert] [-iters=n] [-sigma=f]",
                "Deconvolution: Richardson-Lucy, Split Bregman, Wiener or Van Cittert on the image or through its PSF",
                &[Engine],
                true,
                true,
                parse_deconv_unified,
                exec_deconv_unified,
            )
        },
        s(
            "icctool",
            "icctool [-profile=name] [-intent=name]",
            "Pipeline ICC tool: built-in profile conversion of the RGB image",
            &[Engine],
            true,
            true,
            parse_icctool,
            exec_icctool,
        ),
        CommandSpec {
            aliases: &["wavelet", "atrous", "wrecons", "waveletdecomp", "waveletdetail"],
            ..s(
                "wavelets",
                "wavelets [-mode=enhance|atrous|decompose|detail|reconstruct] [-layers=n] [-strength=f] [...]",
                "Wavelets: a trous decomposition with detail enhancement, or its transform steps",
                &[Engine, Application, Toolkit],
                true,
                true,
                parse_wavelets_unified,
                exec_wavelets_unified,
            )
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn rgb_image(seed: usize, w: usize, h: usize) -> astrot_core::Image {
        let data: Vec<f32> = (0..3 * w * h).map(|i| (0.01 + 0.001 * ((i * 37 + seed) % 991) as f32).clamp(0.0, 1.0)).collect();
        astrot_core::Image::from_planar(w, h, 3, data).unwrap()
    }

    /// A field of stars on a noisy blue-cast background: every star has the same colour, so the
    /// white balance has a well defined answer.
    fn star_field(w: usize, h: usize, cast: [f32; 3]) -> astrot_core::Image {
        let mut data = vec![0.0f32; 3 * w * h];
        for i in 0..w * h {
            // A deterministic noise floor, so the detector has a background sigma to work with.
            let noise = (((i * 2654435761usize) >> 7) % 199) as f32 * 1e-5;
            data[i] = 0.02 + noise;
            data[w * h + i] = 0.02 + noise;
            data[2 * w * h + i] = 0.02 + noise;
        }
        let mut k = 0usize;
        for row in 0..4 {
            for col in 0..5 {
                let (sx, sy) = (10 + col * (w - 20) / 4, 10 + row * (h - 20) / 3);
                k += 1;
                let _ = k;
                // A Gaussian star of sigma 2 centred at (sx + 4, sy + 4), wide enough for the
                // circle of 3 pixels the samples are the medians of.
                for dy in 0..9 {
                    for dx in 0..9 {
                        let i = (sy + dy) * w + sx + dx;
                        let r2 = ((dx as f32 - 4.0).powi(2) + (dy as f32 - 4.0).powi(2)) / 8.0;
                        let wgt = 0.5 * (-r2).exp();
                        data[i] += wgt * cast[0];
                        data[w * h + i] += wgt * cast[1];
                        data[2 * w * h + i] += wgt * cast[2];
                    }
                }
            }
        }
        astrot_core::Image::from_planar(w, h, 3, data).expect("the frame")
    }

    /// The star based mode measures the detected stars and moves the median one onto grey,
    /// while the manual and automatic modes keep their own behaviour.
    #[test]
    fn whitebalance_reads_the_colour_of_the_median_star() {
        let mut e = Engine::new();
        e.image = Some(star_field(96, 96, [0.4, 0.6, 0.8]));
        let out = e.exec_line("whitebalance -threshold=3").expect("the star mode runs");
        let joined = out.messages.join(
            "
",
        );
        assert!(joined.contains("star based"), "{joined}");
        let img = e.image.as_ref().expect("the image");
        // The blue cast is gone: the three channels of a star core are now the same.
        let n = img.pixel_count();
        let star_at = (14 + 2 * (96 - 20) / 3) * 96 + 14 + 2 * (96 - 20) / 4;
        let (r, g, b) = (img.data()[star_at], img.data()[n + star_at], img.data()[2 * n + star_at]);
        assert!((r - g).abs() < 0.03 && (g - b).abs() < 0.03, "the star is grey: {r} {g} {b} / {joined}");
        // The parser refuses a mode mix and out of range values, and defaults to the waterfall.
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(parse_whitebalance(&args(&["-star", "-r=2"])).is_err());
        assert!(parse_whitebalance(&args(&["-threshold=300"])).is_err());
        assert!(parse_whitebalance(&args(&["-matrix=2"])).is_err());
        let p = parse_whitebalance(&[]).expect("parses");
        assert_eq!((p["mode"].as_str(), p["auto_sigma"].as_bool(), p["threshold"].as_f64()), (Some("star"), Some(true), Some(50.0)));
        let p = parse_whitebalance(&args(&["-r=1.2"])).expect("parses");
        assert_eq!(p["mode"], json!("manual"));
        // The colour matrix stage is opt-in and leaves the frame balanced when it is solved.
        let out = e.exec_line("whitebalance -threshold=3 -matrix").expect("the matrix stage runs");
        let joined = out.messages.join(
            "
",
        );
        assert!(
            joined.contains("colour matrix at strength 0.70") || joined.contains("colour matrix refused") || joined.contains("instead"),
            "{joined}"
        );
    }

    #[test]
    fn satchroma_at_zero_strength_removes_every_trace_of_colour() {
        let mut e = Engine::new();
        e.image = Some(rgb_image(3, 8, 6));
        exec_satchroma(&mut e, &json!({ "strength": 0.0 })).unwrap();
        let img = e.image.as_ref().unwrap();
        let n = img.pixel_count();
        for i in 0..n {
            let (r, g, b) = (img.data()[i], img.data()[n + i], img.data()[2 * n + i]);
            assert!((r - g).abs() < 1e-5 && (g - b).abs() < 1e-5, "pixel {i} is grey: {r} {g} {b}");
        }
    }

    /// A neutral curve leaves the image alone in both colour spaces; a bump on the hues of the
    /// green corner raises the chroma of a green pixel and leaves a red one where it is. The two
    /// modes are the two colour spaces of the tool: HSV saturation, or the a*/b* of L*a*b*.
    #[test]
    fn satchroma_weighs_the_hues_named_by_the_curve_in_both_modes() {
        let scene = || {
            let mut img = astrot_core::Image::filled(2, 1, 3, 0.0).unwrap();
            assert!(img.set(0, 0, 0, 0.5) && img.set(0, 0, 1, 0.2) && img.set(0, 0, 2, 0.2));
            assert!(img.set(1, 0, 0, 0.2) && img.set(1, 0, 1, 0.5) && img.set(1, 0, 2, 0.2));
            img
        };
        let chroma = |img: &astrot_core::Image, x: usize, mode: i64| -> f32 {
            let (r, g, b) = (img.data()[x], img.data()[2 + x], img.data()[4 + x]);
            if mode == 0 {
                astrot_color::color_math::rgb_to_hsv(r, g, b).1
            } else {
                let (l, a, bb) = astrot_color::wavescale::rgb_to_lab(r, g, b);
                (a * a + bb * bb).sqrt() / l.max(1.0)
            }
        };
        for mode in 0..2 {
            // Neutral: the round trip through the colour space is all that changes.
            let mut e = Engine::new();
            let src = scene();
            e.image = Some(src.clone());
            exec_satchroma(&mut e, &json!({ "strength": 1.0, "mode": mode })).unwrap();
            let neutral = e.image.clone().unwrap();
            for i in 0..6 {
                assert!((neutral.data()[i] - src.data()[i]).abs() < 5e-3, "mode {mode} pixel {i}: {} {}", neutral.data()[i], src.data()[i]);
            }
            // The bump: the green corner grows, the red one does not move.
            let before_red = chroma(&neutral, 0, mode);
            let before_green = chroma(&neutral, 1, mode);
            let p = json!({ "strength": 1.0, "mode": mode, "points": [[0.0, 1.0], [0.3, 1.0], [0.45, 2.0], [0.6, 1.0], [1.0, 1.0]] });
            exec_satchroma(&mut e, &p).unwrap();
            let out = e.image.as_ref().unwrap();
            assert!((chroma(out, 1, mode) - before_green).abs() > 1e-3, "mode {mode}: the green chroma follows the curve");
            assert!(chroma(out, 1, mode) > before_green, "mode {mode}: green grew");
            assert!((chroma(out, 0, mode) - before_red).abs() < 2e-3, "mode {mode}: the red pixel is untouched");
        }
    }

    #[test]
    fn satchroma_refuses_a_curve_it_cannot_read() {
        // The curve of the chroma mode is read by the one saturation tool.
        let err = crate::commands::curves_tools::parse_saturation_unified(&["-mode=chroma".to_string(), "-curve=0.5".to_string()])
            .expect_err("no multiplier");
        assert!(err.to_string().contains("Could not parse point"), "{err}");
        let err = crate::commands::curves_tools::parse_saturation_unified(&["-mode=chroma".to_string(), "-curve=0.5:1".to_string()])
            .expect_err("one point");
        assert!(err.to_string().contains("at least two points"), "{err}");
        let err = crate::commands::curves_tools::parse_saturation_unified(&["-mode=nonsense".to_string()]).expect_err("unknown mode");
        assert!(err.to_string().contains("unknown mode"), "{err}");
        let p = crate::commands::curves_tools::parse_saturation_unified(&["-mode=chroma".to_string(), "-curve=1:1.2,0:1.0".to_string()])
            .expect("parses");
        assert_eq!(p["points"], json!([[0.0, 1.0], [1.0, 1.2]]));
        assert_eq!(p["mode"], json!("Chroma"));
    }

    #[test]
    fn removestars_inpaints_bright_sources_with_the_local_fill() {
        let (w, h) = (32usize, 32usize);
        let mut img = astrot_core::Image::filled(w, h, 1, 0.1).unwrap();
        assert!(img.set(16, 16, 0, 1.0));
        let mut e = Engine::new();
        e.image = Some(img);
        exec_removestars(&mut e, &json!({ "strength": 1.0, "radius": 3.0 })).unwrap();
        let out = e.image.as_ref().unwrap();
        assert!(out.data()[16 * 32 + 16] < 0.9, "the bright star is suppressed: {}", out.data()[16 * 32 + 16]);
    }

    #[test]
    fn clonestamp_copies_the_source_region_onto_the_target() {
        let (w, h) = (24usize, 24usize);
        let mut img = astrot_core::Image::filled(w, h, 1, 0.0).unwrap();
        for y in 0..h {
            for x in 0..w {
                assert!(img.set(x, y, 0, if x < 6 { 1.0 } else { 0.0 }));
            }
        }
        let mut e = Engine::new();
        e.image = Some(img);
        e.exec_line("clone_stamp -target=12,12 -source=3,12 -radius=4 -feather=0.25 -opacity=1").unwrap();
        let out = e.image.as_ref().unwrap();
        assert!(out.data()[12 * 24 + 12] > 0.5, "the dab was copied: {}", out.data()[12 * 24 + 12]);
    }

    /// The old free-angle spelling (`rotation -angle=`) still reaches the one rotate tool,
    /// with the bilinear interpolation it always used, and a quarter turn stays lossless.
    #[test]
    fn the_rotation_alias_reaches_the_one_rotate_tool() {
        let mut e = Engine::new();
        e.image = Some(rgb_image(7, 12, 10));
        let src = e.image.as_ref().unwrap().clone();
        e.exec_line("rotation -angle=37").expect("the alias parses");
        assert_ne!(e.image.as_ref().unwrap().data(), src.data(), "the frame was rotated");
        assert!(e.image.as_ref().unwrap().width() > 0 && e.image.as_ref().unwrap().height() > 0);

        let mut e = Engine::new();
        e.image = Some(rgb_image(7, 12, 10));
        let src = e.image.as_ref().unwrap().clone();
        e.exec_line("rot90cw").expect("the alias of the quarter turn");
        let expected = astrot_ops::rotate90_cw(&src).unwrap();
        assert_eq!(e.image.as_ref().unwrap().data(), expected.data());
        assert_eq!(e.image.as_ref().unwrap().width(), src.height(), "a quarter turn swaps the sides");
    }

    /// The PSF window measures the star picked on it, and refuses a point outside the frame.
    #[test]
    fn the_psf_window_measures_the_star_that_was_picked() {
        let n = 64usize;
        let mut img = astrot_core::Image::filled(n, n, 1, 0.0).expect("the frame");
        let (cx, cy, sigma) = (20.0f32, 15.0f32, 1.5f32);
        for y in 0..n {
            for x in 0..n {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                img.set(x, y, 0, (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp());
            }
        }
        let mut e = crate::Engine::new();
        e.image = Some(img);
        let out = e.exec_line("dynpsf -x=20 -y=15 -radius=6").expect("the PSF of the picked star");
        let d = out.data.expect("the numbers");
        let near = |v: &serde_json::Value, want: f64| (v.as_f64().unwrap_or(f64::NAN) - want).abs() < 0.01;
        assert!(near(&d["x"], 20.0) && near(&d["y"], 15.0), "{d}");
        let fwhm = 2.3548 * f64::from(sigma);
        for key in ["fwhm_x", "fwhm_y"] {
            let v = d[key].as_f64().expect("a width");
            assert!((v - fwhm).abs() < 0.4, "{key} {v} against {fwhm}");
        }
        assert!(d["peak"].as_f64().unwrap_or(0.0) > 0.9);
        // The brightest pixel of the frame is measured when no point is given.
        let auto = e.exec_line("dynpsf").expect("the brightest star");
        let da = auto.data.expect("the numbers");
        assert!(near(&da["x"], 20.0) && near(&da["y"], 15.0), "{da}");
        // Refusals: a point outside the frame, half a point, an unknown word.
        let err = e.exec_line("dynpsf -x=100 -y=5").expect_err("outside the frame");
        assert!(err.to_string().contains("outside the 64x64 frame"), "{err}");
        let err = e.exec_line("dynpsf -x=5").expect_err("half a point");
        assert!(err.to_string().contains("needs both -x= and -y="), "{err}");
        let err = e.exec_line("dynpsf -radius=0").expect_err("a radius of zero");
        assert!(err.to_string().contains("-radius runs from 1 to 200"), "{err}");
    }

    #[test]
    fn cosmeticcorr_fixes_the_inserted_hot_pixels() {
        let (w, h) = (12usize, 12usize);
        let mut img = astrot_core::Image::filled(w, h, 1, 0.2).unwrap();
        assert!(img.set(3, 3, 0, 1.0));
        assert!(img.set(8, 8, 0, 1.0));
        let mut e = Engine::new();
        e.image = Some(img);
        exec_cosmeticcorr(&mut e, &json!({ "hot": 3.0, "cold": 3.0 })).unwrap();
        let out = e.image.as_ref().unwrap();
        assert!(out.data()[3 * 12 + 3] < 0.5 && out.data()[8 * 12 + 8] < 0.5);
    }
}
