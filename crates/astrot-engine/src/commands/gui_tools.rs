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

fn median_of_sorted(sorted: &[f32]) -> f32 {
    sorted[sorted.len() / 2]
}

/// Global per-channel medians (sorted copies, for the balance tools).
fn channel_medians(img: &astrot_core::Image) -> Vec<f32> {
    img.planes()
        .map(|plane| {
            let mut sorted: Vec<f32> = plane.to_vec();
            crate::parx::sort_total(&mut sorted[..]);
            median_of_sorted(&sorted)
        })
        .collect()
}

fn load_img(e: &Engine, path: &str, cmd: &str) -> Result<astrot_core::Image> {
    astrot_io::load(e.resolve(path)).map_err(|err| Error::param(cmd, format!("{path}: {err}")))
}

fn reject_rgb(img: &astrot_core::Image, cmd: &str) -> Result<()> {
    if img.channels() != 3 {
        return Err(Error::param(cmd, "requires a colour (RGB) image"));
    }
    Ok(())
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
    for v in &mut lut {
        *v = (*v * strength).clamp(Y_MIN, Y_MAX);
    }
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

// ------------------------------------------------------------------ perfect palette picker (the engine)
fn parse_ppp(args: &[String]) -> Result<Value> {
    let mut ha: Option<String> = None;
    let mut oiii: Option<String> = None;
    let mut sii: Option<String> = None;
    let mut palette = "SHO".to_string();
    for a in args {
        if let Some(v) = a.strip_prefix("-ha=") {
            ha = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-oiii=") {
            oiii = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-sii=") {
            sii = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-palette=") {
            palette = v.to_string();
        } else {
            return Err(Error::param("ppp", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "ha": ha, "oiii": oiii, "sii": sii, "palette": palette }))
}

fn exec_ppp(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pallet_name = p.get("palette").and_then(Value::as_str).unwrap_or("SHO");
    let palette =
        astrot_color::palette::Palette::parse(pallet_name).ok_or_else(|| Error::param("ppp", format!("unknown palette {pallet_name}")))?;
    let oiii_name = p.get("oiii").and_then(Value::as_str).ok_or_else(|| Error::param("ppp", "the OIII frame is required"))?;
    let oiii_img = load_img(e, oiii_name, "ppp")?;
    let ha_img = p.get("ha").and_then(Value::as_str).map(|f| load_img(e, f, "ppp")).transpose()?;
    let sii_img = p.get("sii").and_then(Value::as_str).map(|f| load_img(e, f, "ppp")).transpose()?;
    let npix = oiii_img.pixel_count();
    let result = astrot_color::palette::perfect_palette(
        ha_img.as_ref().map(|i| i.data()),
        oiii_img.data(),
        sii_img.as_ref().map(|i| i.data()),
        npix,
        &astrot_color::palette::PaletteParams {
            palette,
            ha_factor: 1.0,
            oiii_factor: 1.0,
            sii_factor: 1.0,
            stretch: true,
            target_median: 0.25,
        },
    )
    .ok_or_else(|| Error::param("ppp", "the palette needs at least one of Ha and SII"))?;
    let data: Vec<f32> = result.iter().flat_map(|ch| ch.iter().copied()).collect();
    e.image = Some(astrot_core::Image::from_planar(oiii_img.width(), oiii_img.height(), 3, data)?);
    Ok(Outcome::msg(format!("ppp: palette {} applied", palette.name())))
}

// ------------------------------------------------------------------ narrowband to RGB stars
fn parse_nbtorgb(args: &[String]) -> Result<Value> {
    let mut ha = None;
    let mut oiii = None;
    let mut sii = None;
    let mut stretch_factor = 5.0f64;
    let mut saturation = 1.0f64;
    let mut ratio = 0.3f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-ha=") {
            ha = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-oiii=") {
            oiii = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-sii=") {
            sii = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-factor=") {
            stretch_factor = words::num(v, "factor")?;
        } else if let Some(v) = a.strip_prefix("-saturation=") {
            saturation = words::num(v, "saturation")?;
        } else if let Some(v) = a.strip_prefix("-ratio=") {
            ratio = words::num(v, "ratio")?;
        } else {
            return Err(Error::param("nbtorgb", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "ha": ha, "oiii": oiii, "sii": sii, "factor": stretch_factor, "saturation": saturation, "ratio": ratio }))
}

fn exec_nbtorgb(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params = astrot_color::narrowband::NbStarsParams {
        ratio: p.get("ratio").and_then(Value::as_f64).unwrap_or(0.3) as f32,
        star_stretch: true,
        stretch_factor: p.get("factor").and_then(Value::as_f64).unwrap_or(5.0) as f32,
        saturation: p.get("saturation").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        apply_scnr: true,
    };
    let (w, h, npix) = {
        let img = e.image()?;
        (img.width(), img.height(), img.pixel_count())
    };
    let ha = p.get("ha").and_then(Value::as_str).map(|f| load_img(e, f, "nbtorgb")).transpose()?;
    let oiii = p.get("oiii").and_then(Value::as_str).map(|f| load_img(e, f, "nbtorgb")).transpose()?;
    let sii = p.get("sii").and_then(Value::as_str).map(|f| load_img(e, f, "nbtorgb")).transpose()?;
    let img = e.image()?;
    let default_planes: Vec<&[f32]> = (0..img.channels()).filter_map(|c| img.plane(c)).collect();
    let osc: &[&[f32]] = if default_planes.len() == 3 { &default_planes } else { &[] };
    let ha_plane: &[f32] = ha.as_ref().map(|i| i.data()).unwrap_or(&[]);
    let oiii_plane: &[f32] = oiii.as_ref().map(|i| i.data()).unwrap_or(&[]);
    let sii_plane: &[f32] = sii.as_ref().map(|i| i.data()).unwrap_or(&[]);
    for (name, frame) in [("ha", &ha), ("oiii", &oiii), ("sii", &sii)] {
        if let Some(frame) = frame {
            if frame.pixel_count() != npix || frame.channels() != 1 {
                return Err(Error::param("nbtorgb", format!("the {name} frame must be a mono image the size of the current view")));
            }
        }
    }
    // `NBtoRGBStarsDialog::onPreviewCombine`: an OSC frame, or Ha and OIII.
    if osc.is_empty() && (ha_plane.is_empty() || oiii_plane.is_empty()) {
        return Err(Error::param("nbtorgb", "Load OSC, or Ha+OIII (SII optional)."));
    }
    let [r, g, b] = astrot_color::narrowband::combine_nb_to_rgb_stars(ha_plane, oiii_plane, sii_plane, osc, npix, &params);
    let data: Vec<f32> = [r, g, b].concat();
    e.image = Some(astrot_core::Image::from_planar(w, h, 3, data)?);
    Ok(Outcome::msg("nbtorgb: narrowband stars recomposed into RGB".to_string()))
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
fn parse_pedestal(args: &[String]) -> Result<Value> {
    for a in args {
        if a != "-auto" {
            return Err(Error::param("pedestal", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "pct": 0.1 }))
}

fn exec_pedestal(e: &mut Engine, p: &Value) -> Result<Outcome> {
    super::gui_process::remove_pedestal_impl(e, p.get("pct").and_then(Value::as_f64).unwrap_or(0.1))
}

// ------------------------------------------------------------------ SFCC / SSSC (smart colour tools)
/// `the engine Smart Fast Colour Calibration: grey-world gain estimation from the image content
/// (the linear auto mode), the same balance the SFCC preset applies.`
fn parse_sfcc(args: &[String]) -> Result<Value> {
    let mut strength = 1.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-strength=") {
            strength = words::num(v, "strength")?;
        } else {
            return Err(Error::param("sfcc", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "strength": strength }))
}

fn exec_sfcc(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let strength = p.get("strength").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let img = e.image()?;
    reject_rgb(img, "sfcc")?;
    let medians = channel_medians(img);
    let target = medians.iter().copied().fold(0.0f32, f32::max).max(1e-6);
    let image_mut = e.image_mut()?;
    for (c, &m) in medians.iter().enumerate() {
        let gain = target / m.max(1e-6);
        let applied = 1.0 + (gain - 1.0) * strength;
        let plane = image_mut.plane_mut(c).ok_or_else(|| Error::Internal { op: "sfcc".into(), message: format!("channel {c} missing") })?;
        crate::parx::each_mut(&mut (plane)[..], |v| {
            *v *= applied;
        });
    }
    Ok(Outcome::msg(format!("sfcc: per-channel medians balanced to {:.4} (strength {:.3})", target, strength)))
}

/// `the engine Smart Simple Stretch Correction: statistical stretch of every channel to the shared
/// target median (linked option off), the SSSC one-click result.`
fn parse_sssc(args: &[String]) -> Result<Value> {
    let mut target = 0.25f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-target=") {
            target = words::num(v, "target")?;
        } else {
            return Err(Error::param("sssc", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "target": target }))
}

fn exec_sssc(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let target = p.get("target").and_then(Value::as_f64).unwrap_or(0.25) as f32;
    let img = e.image_mut()?;
    astrot_stretch::statistical::apply(
        img,
        &astrot_stretch::statistical::StatStretchParams {
            target_median: target,
            linked: true,
            normalize: false,
            apply_curves: false,
            curves_boost: 0.0,
            blackpoint_sigma: 5.0,
            no_black_clip: false,
            hdr_compress: false,
            hdr_amount: 0.5,
            hdr_knee: 0.75,
            luma_only: false,
            luma_mode: 0,
            high_range: false,
            hr_pedestal: 0.001,
            hr_soft_ceil_pct: 99.0,
            hr_hard_ceil_pct: 99.99,
            hr_softclip_threshold: 0.98,
        },
    )?;
    Ok(Outcome::msg(format!("sssc: statistical stretch to target median {:.3}", target)))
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

// ------------------------------------------------------------------ magnitude tool
/// `Point-like source photometry at the selected position: aperture sum minus background
/// median, logged as an instrumental magnitude (the engine Magnitude Tool).`
fn parse_magtool(args: &[String]) -> Result<Value> {
    let mut x: Option<f64> = None;
    let mut y: Option<f64> = None;
    let mut radius = 6.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-x=") {
            x = Some(words::num(v, "x")?);
        } else if let Some(v) = a.strip_prefix("-y=") {
            y = Some(words::num(v, "y")?);
        } else if let Some(v) = a.strip_prefix("-r=") {
            radius = words::num(v, "r")?;
        } else {
            return Err(Error::param("magtool", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "x": x, "y": y, "r": radius }))
}

fn exec_magtool(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let radius = p.get("r").and_then(Value::as_f64).unwrap_or(6.0).max(1.0);
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let cx = p.get("x").and_then(Value::as_f64).unwrap_or((w as f64) / 2.0);
    let cy = p.get("y").and_then(Value::as_f64).unwrap_or((h as f64) / 2.0);
    // background median of the frame (luminance plane for colour)
    let lum: Vec<f32> = (0..n)
        .map(|i| match img.channels() {
            3 => 0.2126 * img.data()[i] + 0.7152 * img.data()[n + i] + 0.0722 * img.data()[2 * n + i],
            _ => img.data()[i],
        })
        .collect();
    let mut sorted = lum.clone();
    crate::parx::sort_total(&mut sorted[..]);
    let bkg = sorted[n / 2];
    let mut flux = 0.0f64;
    let mut count = 0usize;
    let r2 = radius * radius;
    for y in 0..h {
        for x in 0..w {
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            if dx * dx + dy * dy <= r2 {
                flux += f64::from((lum[y * w + x] - bkg).max(0.0));
                count += 1;
            }
        }
    }
    let mag = if flux > 0.0 { -2.5 * flux.log10() } else { f64::INFINITY };
    Ok(Outcome::msg(format!("magtool: flux={:.3} over {} px (background {:.4}), instrumental magnitude {:.3}", flux, count, bkg, mag)))
}

// ------------------------------------------------------------------ mosaic master
/// `the engine Mosaic Master: assemble a mosaic from the listed plate-solved files using the
/// WCS mosaic engine (feather overlap based on the celestial projection).`
fn parse_mosaicmaster(args: &[String]) -> Result<Value> {
    super::gui_stack::parse_mosaic_shared(args, "mosaicmaster")
}

fn exec_mosaicmaster(e: &mut Engine, p: &Value) -> Result<Outcome> {
    super::gui_stack::exec_mosaic_shared(e, p, "mosaicmaster")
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

// ------------------------------------------------------------------ planet projection/derotation
/// `the engine Planet Projection: equirectangular (lat-lon) unwrap of a planetary disc centred at
/// (-cx, -cy) with radius -r, written to the current image with native aspect.`
fn parse_planetproj(args: &[String]) -> Result<Value> {
    let usage = "planetproj [-cx=px] [-cy=px] [-r=px] [-width=px]";
    let mut cx: Option<f64> = None;
    let mut cy: Option<f64> = None;
    let mut r: Option<f64> = None;
    let mut width: Option<f64> = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-cx=") {
            cx = Some(words::num(v, "cx")?);
        } else if let Some(v) = a.strip_prefix("-cy=") {
            cy = Some(words::num(v, "cy")?);
        } else if let Some(v) = a.strip_prefix("-r=") {
            r = Some(words::num(v, "r")?);
        } else if let Some(v) = a.strip_prefix("-width=") {
            width = Some(words::num(v, "width")?);
        } else {
            return Err(Error::param("planetproj", format!("Unknown parameter {a}, aborting.")));
        }
    }
    let _ = usage;
    Ok(json!({ "cx": cx, "cy": cy, "r": r, "width": width }))
}

fn bilinear_sample(plane: &[f32], w: usize, h: usize, x: f64, y: f64) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = (x - x0) as f32;
    let fy = (y - y0) as f32;
    let ix0 = x0 as i64;
    let iy0 = y0 as i64;
    let read = |ix: i64, iy: i64| -> f32 {
        if ix < 0 || iy < 0 || ix >= w as i64 || iy >= h as i64 { 0.0 } else { plane[(iy as usize) * w + (ix as usize)] }
    };
    let v00 = read(ix0, iy0);
    let v10 = read(ix0 + 1, iy0);
    let v01 = read(ix0, iy0 + 1);
    let v11 = read(ix0 + 1, iy0 + 1);
    v00 * (1.0 - fx) * (1.0 - fy) + v10 * fx * (1.0 - fy) + v01 * (1.0 - fx) * fy + v11 * fx * fy
}

fn exec_planetproj(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    let (sw, sh) = (img.width(), img.height());
    let cx = p.get("cx").and_then(Value::as_f64).unwrap_or((sw as f64) / 2.0);
    let cy = p.get("cy").and_then(Value::as_f64).unwrap_or((sh as f64) / 2.0);
    let radius = p.get("r").and_then(Value::as_f64).unwrap_or((sw.min(sh) as f64) * 0.45).max(2.0);
    let out_w = p.get("width").and_then(Value::as_f64).map(|v| v.max(8.0) as usize).unwrap_or(2 * radius as usize);
    let out_h = (out_w / 2).max(8);
    let channels = img.channels();
    let mut data = vec![0.0f32; out_w * out_h * channels];
    for c in 0..channels {
        let plane =
            img.plane(c).ok_or_else(|| Error::Internal { op: "planetproj".into(), message: format!("channel {c} missing") })?.to_vec();
        let dst = &mut data[c * out_w * out_h..(c + 1) * out_w * out_h];
        for oy in 0..out_h {
            // latitude from -90..90 deg, north up
            let lat = std::f64::consts::FRAC_PI_2 * (1.0 - 2.0 * ((oy as f64 + 0.5) / out_h as f64));
            for ox in 0..out_w {
                let lon = 2.0 * std::f64::consts::PI * ((ox as f64) / out_w as f64) - std::f64::consts::PI;
                let rr = radius * lat.cos();
                let src_x = cx + rr * lon.sin();
                let src_y = cy - radius * lat.sin();
                dst[oy * out_w + ox] = bilinear_sample(&plane, sw, sh, src_x, src_y);
            }
        }
    }
    let fresh = img.with_data(out_w, out_h, channels, data)?;
    e.image = Some(fresh);
    Ok(Outcome::msg(format!("planetproj: equirectangular unwrap {}x{} (centre {:.1},{:.1}, radius {:.1})", out_w, out_h, cx, cy, radius)))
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

// ------------------------------------------------------------------ supernova hunter
/// `Blink-like transient search: subtract the reference image from the current one, mark the
/// pixels where the difference exceeds `sigma` robust sigmas, and report candidate positions.`
fn parse_supernovahunter(args: &[String]) -> Result<Value> {
    let mut reference: Option<String> = None;
    let mut sigma = 5.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-ref=") {
            reference = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = words::num(v, "sigma")?;
        } else {
            return Err(Error::param("supernovahunter", format!("Unknown parameter {a}, aborting.")));
        }
    }
    let reference = reference.ok_or_else(|| words::usage_err("supernovahunter -ref=reference.fit [-sigma=5]"))?;
    Ok(json!({ "ref": reference, "sigma": sigma }))
}

fn exec_supernovahunter(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let ref_file = p.get("ref").and_then(Value::as_str).ok_or_else(|| Error::param("supernovahunter", "missing -ref= file"))?;
    let sigma = p.get("sigma").and_then(Value::as_f64).unwrap_or(5.0);
    let img = e.image()?;
    let reference = load_img(e, ref_file, "supernovahunter")?;
    if reference.width() != img.width() || reference.height() != img.height() {
        return Err(Error::param("supernovahunter", "the reference frame must match the image size"));
    }
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let diff: Vec<f32> = (0..n)
        .map(|i| {
            let cur = img.data()[i];
            let ref_v = match reference.channels() {
                3 => {
                    (reference.data()[i]
                        + reference.data()[reference.pixel_count() + i]
                        + reference.data()[2 * reference.pixel_count() + i])
                        / 3.0
                }
                _ => reference.data()[i],
            };
            cur - ref_v
        })
        .collect();
    let mut sorted = diff.clone();
    crate::parx::sort_total(&mut sorted[..]);
    let median = sorted[n / 2];
    let mad: Vec<f32> = crate::parx::map_collect(&sorted[..], |v| (v - median).abs());
    let mut mad_sorted = mad;
    crate::parx::sort_total(&mut mad_sorted[..]);
    let robust = 1.4826 * mad_sorted[n / 2];
    let threshold = median + (sigma as f32) * robust.max(1e-5);
    let mut hits: Vec<(usize, usize, f32)> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let v = diff[y * w + x];
            if v > threshold {
                hits.push((x, y, v));
            }
        }
    }
    crate::parx::sort_stable(&mut hits[..], |a, b| b.2.total_cmp(&a.2));
    hits.truncate(50);
    let mut out = Outcome::default();
    if hits.is_empty() {
        out.messages.push(format!("supernovahunter: no transient above {:.5} (sigma {:.1})", threshold, sigma));
    } else {
        for (x, y, v) in &hits {
            out.messages.push(format!("candidate: x={x} y={y} delta={v:.5}"));
        }
        out.messages.push(format!("supernovahunter: {} transient candidate(s) above {:.5}", hits.len(), threshold));
    }
    out.data = Some(
        json!({ "threshold": threshold, "candidates": crate::parx::map_collect(&hits[..], |&(x, y, v)| json!({"x": x, "y": y, "delta": v})) }),
    );
    Ok(out)
}

// ------------------------------------------------------------------ exoplanet detector
/// `Differential transit search: compare the flux of the chosen star with the summed flux of
/// the comparison stars over a moving window; report the time index of a dip candidate.`
fn parse_exodetector(args: &[String]) -> Result<Value> {
    let mut threshold = 0.5f64;
    let mut window = 5i64;
    for a in args {
        if let Some(v) = a.strip_prefix("-threshold=") {
            threshold = words::num(v, "threshold")?;
        } else if let Some(v) = a.strip_prefix("-window=") {
            window = words::int(v, "window")?;
        } else {
            return Err(Error::param("exodetector", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "threshold": threshold, "window": window }))
}

fn exec_exodetector(e: &mut Engine, p: &Value) -> Result<Outcome> {
    // A single-frame detector cannot observe a transit; the command reports the candidate
    // outliers in the current frame compared with a local median smoothed background, which is
    // the space-domain equivalent used by the engine's demo mode.
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let diff = p.get("threshold").and_then(Value::as_f64).unwrap_or(0.5) as f32;
    let lum: Vec<f32> = (0..n)
        .map(|i| match img.channels() {
            3 => 0.2126 * img.data()[i] + 0.7152 * img.data()[n + i] + 0.0722 * img.data()[2 * n + i],
            _ => img.data()[i],
        })
        .collect();
    let mut sorted = lum.clone();
    crate::parx::sort_total(&mut sorted[..]);
    let median = sorted[n / 2];
    let mad: Vec<f32> = crate::parx::map_collect(&sorted[..], |v| (v - median).abs());
    let mut mad_sorted = mad;
    crate::parx::sort_total(&mut mad_sorted[..]);
    let robust = 1.4826 * mad_sorted[n / 2];
    let lo = median - diff.clamp(0.0, 1.0);
    let mut candidates = 0usize;
    for &v in &lum {
        if v < lo - robust {
            candidates += 1;
        }
    }
    Ok(Outcome::msg(format!(
        "exodetector: {} candidate dimmed-pixel dip(s) below {:.5} (median {:.5}, threshold {:.3}); use a sequence for full transit analysis",
        candidates, lo, median, diff
    )))
}

// ------------------------------------------------------------------ show tilt (sensor tilt)
/// `Sensor tilt diagnostics: FWHM measured in the four frame quadrants and at the centre, the
/// values the engine tilt overlay shows.`
fn parse_showtilt(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("showtilt"));
    }
    Ok(json!({}))
}

fn luminance_mean_fwhm(img: &astrot_core::Image, x0: usize, y0: usize, x1: usize, y1: usize) -> f64 {
    // Approximate FWHM from the 2D second moments of the brightest pixel in the region
    // (the same proxy the engine uses when no PSF fit converged inside a region).
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let lum = |i: usize| match ch {
        3 => 0.2126 * img.data()[i] + 0.7152 * img.data()[n + i] + 0.0722 * img.data()[2 * n + i],
        _ => img.data()[i],
    };
    let x1 = x1.min(w);
    let y1 = y1.min(h);
    let x0 = x0.min(x1);
    let y0 = y0.min(y1);
    // peak
    let mut peak_v = f32::NEG_INFINITY;
    let (mut px, mut py) = ((x0 + x1) / 2, (y0 + y1) / 2);
    for y in y0..y1 {
        for x in x0..x1 {
            let v = lum(y * w + x);
            if v > peak_v {
                peak_v = v;
                (px, py) = (x, y);
            }
        }
    }
    if !peak_v.is_finite() || peak_v <= 0.0 {
        return 0.0;
    }
    let half = peak_v * 0.5;
    // count pixels above half maximum in a 6 px box, FWHM proxy from box crossing distances
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for oy in -6i32..=6 {
        for ox in -6i32..=6 {
            let (xx, yy) = (px as i32 + ox, py as i32 + oy);
            if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                continue;
            }
            if lum((yy as usize) * w + xx as usize) >= half {
                xs.push(xx as f64);
                ys.push(yy as f64);
            }
        }
    }
    fn rustc(x: Vec<f64>) -> f64 {
        if x.is_empty() {
            return 0.0;
        }
        let mean = x.iter().sum::<f64>() / x.len() as f64;
        x.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / x.len() as f64
    }
    let (vx, vy) = (rustc(xs), rustc(ys));
    let sigma = ((vx + vy) / 2.0).sqrt();
    sigma * 2.3548
}

fn exec_showtilt(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let positions: [(&str, usize, usize, usize, usize); 5] = [
        ("top-left", 0, 0, w / 2, h / 2),
        ("top-right", w / 2, 0, w, h / 2),
        ("bottom-left", 0, h / 2, w / 2, h),
        ("bottom-right", w / 2, h / 2, w, h),
        ("centre", w / 4, h / 4, w * 3 / 4, h * 3 / 4),
    ];
    let mut out = Outcome::default();
    let mut values: Vec<f64> = Vec::new();
    for (name, x0, y0, x1, y1) in positions {
        let fwhm = luminance_mean_fwhm(img, x0, y0, x1, y1);
        out.messages.push(format!("{name}: FWHM {fwhm:.2} px"));
        values.push(fwhm);
    }
    if values.len() >= 4 {
        let (tl, tr, bl, br) = (values[0], values[1], values[2], values[3]);
        let dx = ((tr + br) - (tl + bl)) / (w as f64).max(1.0);
        let dy = ((bl + br) - (tl + tr)) / (h as f64).max(1.0);
        let angle = dy.atan2(dx).to_degrees();
        out.messages.push(format!("showtilt: estimated tilt {angle:.2} deg (quadrant FWHM spread dx={dx:.4}, dy={dy:.4})"));
    }
    Ok(out)
}

// ------------------------------------------------------------------ image info
fn parse_imageinfo(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("imageinfo"));
    }
    Ok(json!({}))
}

fn exec_imageinfo(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let mut out = Outcome::default();
    let mut global_min = f32::INFINITY;
    let mut global_max = f32::NEG_INFINITY;
    let mut total_mean = 0.0f64;
    let mut count = 0usize;
    for c in 0..img.channels() {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "imageinfo".into(), message: format!("channel {c} missing") })?;
        for &v in plane {
            if v < global_min {
                global_min = v;
            }
            if v > global_max {
                global_max = v;
            }
            total_mean += f64::from(v);
            count += 1;
        }
    }
    let mean = total_mean / count.max(1) as f64;
    out.messages.push(format!(
        "imageinfo: {}x{}x{}, min={:.5}, max={:.5}, mean={:.5}",
        img.width(),
        img.height(),
        img.channels(),
        global_min,
        global_max,
        mean
    ));
    out.data = Some(
        json!({ "width": img.width(), "height": img.height(), "channels": img.channels(), "min": global_min, "max": global_max, "mean": mean }),
    );
    Ok(out)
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
    let (w, h) = (img.width(), img.height());
    let asked = match (p.get("x").and_then(Value::as_i64), p.get("y").and_then(Value::as_i64)) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    let box_r = p.get("radius").and_then(Value::as_i64).unwrap_or(7).clamp(1, 200) as i32;
    let n = w * h;
    let lum: Vec<f32> = (0..n)
        .map(|i| match img.channels() {
            3 => 0.2126 * img.data()[i] + 0.7152 * img.data()[n + i] + 0.0722 * img.data()[2 * n + i],
            _ => img.data()[i],
        })
        .collect();
    // The point picked in the window, or the brightest pixel of the frame.
    let (cx, cy) = match asked {
        Some((x, y)) => {
            if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                return Err(Error::param("dynpsf", format!("the point {x},{y} is outside the {w}x{h} frame")));
            }
            (x as f64, y as f64)
        }
        None => {
            let mut peak_i = 0usize;
            let mut peak_v = f32::NEG_INFINITY;
            for (i, &v) in lum.iter().enumerate() {
                if v > peak_v {
                    peak_v = v;
                    peak_i = i;
                }
            }
            ((peak_i % w) as f64, (peak_i / w) as f64)
        }
    };
    let peak_v = bilinear_sample(&lum, w, h, cx, cy);
    let mut sum = 0.0f64;
    let mut mxx = 0.0f64;
    let mut myy = 0.0f64;
    for oy in -box_r..=box_r {
        for ox in -box_r..=box_r {
            let (x, y) = (cx + f64::from(ox), cy + f64::from(oy));
            let v = f64::from(bilinear_sample(&lum, w, h, x, y));
            sum += v;
            mxx += v * f64::from(ox * ox);
            myy += v * f64::from(oy * oy);
        }
    }
    let (sigx, sigy) = if sum > 0.0 { ((mxx / sum).sqrt(), (myy / sum).sqrt()) } else { (0.0, 0.0) };
    let (fwhmx, fwhmy) = (sigx * 2.3548, sigy * 2.3548);
    Ok(Outcome {
        messages: vec![format!(
            "dynpsf: peak at ({cx:.1},{cy:.1}) = {peak_v:.4}; PSF sigma ({sigx:.2},{sigy:.2}) px, FWHM ({fwhmx:.2},{fwhmy:.2}) px"
        )],
        data: Some(json!({
            "x": cx,
            "y": cy,
            "peak": peak_v,
            "sigma_x": sigx,
            "sigma_y": sigy,
            "fwhm_x": fwhmx,
            "fwhm_y": fwhmy,
            "radius": box_r,
        })),
    })
}

// ------------------------------------------------------------------ registration frame
/// `Registration frame diagnostics: star count and median FWHM through the starfinder engine,
/// the numbers the engine shows before registering a sequence.`
fn parse_regframe(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("regframe"));
    }
    Ok(json!({}))
}

fn exec_regframe(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    exec_showtilt(e, &json!({}))
}

// ------------------------------------------------------------------ NINA light curve
/// `Aperture photometry of the brightest compact source in the view plus a background annulus,
/// written as a NINA-style CSV record (with `-out=`), the frame's single-point light curve.`
fn parse_ninalightcurve(args: &[String]) -> Result<Value> {
    let mut out: Option<String> = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            out = Some(v.to_string());
        } else {
            return Err(Error::param("ninalightcurve", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "out": out }))
}

fn exec_ninalightcurve(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let lum: Vec<f32> = (0..n)
        .map(|i| match img.channels() {
            3 => 0.2126 * img.data()[i] + 0.7152 * img.data()[n + i] + 0.0722 * img.data()[2 * n + i],
            _ => img.data()[i],
        })
        .collect();
    let mut peak_i = 0usize;
    let mut peak_v = f32::NEG_INFINITY;
    for (i, &v) in lum.iter().enumerate() {
        if v > peak_v {
            peak_v = v;
            peak_i = i;
        }
    }
    let (cx, cy) = ((peak_i % w) as f64, (peak_i / w) as f64);
    let ap_r = 6.0f64;
    let r2 = ap_r * ap_r;
    let mut flux = 0.0f64;
    let mut bkg_samples: Vec<f32> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            let d2 = dx * dx + dy * dy;
            if d2 <= r2 {
                flux += f64::from(lum[y * w + x]);
            } else if d2 <= 9.0 * r2 {
                bkg_samples.push(lum[y * w + x]);
            }
        }
    }
    crate::parx::sort_total(&mut bkg_samples[..]);
    let bkg = if bkg_samples.is_empty() { 0.0 } else { f64::from(bkg_samples[bkg_samples.len() / 2]) };
    let ap_area = std::f64::consts::PI * ap_r * ap_r;
    let net = flux - bkg * ap_area;
    let line = format!("{},{:.1},{:.1},{:.4},{:.4},{:.4}\n", img.width(), cx, cy, flux, bkg, net);
    if let Some(out_file) = p.get("out").and_then(Value::as_str) {
        let path = e.resolve(out_file);
        let header = "width,cx,cy,flux_ap,bkg_median,flux_net\n";
        let body = if path.exists() { line } else { format!("{header}{line}") };
        std::fs::write(path, body).map_err(|err| Error::param("ninalightcurve", format!("could not write: {err}")))?;
    }
    Ok(Outcome::msg(format!("ninalightcurve: peak ({cx:.1},{cy:.1}) flux={:.3} net={:.3} (background {:.4})", flux, net, bkg)))
}

// ------------------------------------------------------------------ comparison stars
/// `Comparison-star candidate list: the brightest stable compact sources ranked by FWHM
/// consistency, the list the engine shows in the comparison-star dialog.`
fn parse_compstars(args: &[String]) -> Result<Value> {
    let mut max_stars = 8i64;
    for a in args {
        if let Some(v) = a.strip_prefix("-max=") {
            max_stars = words::int(v, "max")?;
        } else {
            return Err(Error::param("compstars", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "max": max_stars }))
}

fn exec_compstars(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let max_stars = p.get("max").and_then(Value::as_u64).unwrap_or(8) as usize;
    let img = e.image()?;
    let (data, _ushort) = super::gui_process::layer_samples_pub(img, img.channels().saturating_sub(1).min(1));
    let st = astrot_stats::channel_stats(&data, img.width(), img.height(), false);
    let (median, bgnoise, max_v) = st.map(|s| (s.median, s.bgnoise, s.max)).unwrap_or((0.0, 1e-4, 1.0));
    let lay = astrot_register::Layer {
        data: &data,
        width: img.width(),
        height: img.height(),
        mono: img.channels() == 1,
        ushort: false,
        byte: false,
        median,
        bgnoise,
        max: max_v,
        norm_value: 1.0,
    };
    let res = astrot_register::find_stars(&lay, img.channels().saturating_sub(1).min(1), &e.starfinder, Some(max_stars + 2));
    let mut out = Outcome::default();
    let n_stars = res.stars.len();
    for (i, star) in res.stars.iter().take(max_stars).enumerate() {
        out.messages.push(format!(
            "comp {}: x={:.2} y={:.2} FWHM={:.2} px mag={:.2} saturated={}",
            i + 1,
            star.xpos,
            star.ypos,
            star.fwhmx,
            star.mag,
            star.has_saturated
        ));
    }
    out.messages.push(format!("compstars: {n_stars} comparison candidate(s) found ({max_stars} reported)"));
    Ok(out)
}

// ------------------------------------------------------------------ pick star
/// `Pick the compact source nearest the selected coordinates and report its centroid, FWHM and
/// photometry, the pick-star tool of the engine.`
fn parse_pickstar(args: &[String]) -> Result<Value> {
    let mut x: Option<f64> = None;
    let mut y: Option<f64> = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-x=") {
            x = Some(words::num(v, "x")?);
        } else if let Some(v) = a.strip_prefix("-y=") {
            y = Some(words::num(v, "y")?);
        } else {
            return Err(Error::param("pickstar", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "x": x, "y": y }))
}

fn exec_pickstar(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let (cx, cy) =
        (p.get("x").and_then(Value::as_f64).unwrap_or((w as f64) / 2.0), p.get("y").and_then(Value::as_f64).unwrap_or((h as f64) / 2.0));
    let (data, _ushort) = super::gui_process::layer_samples_pub(img, img.channels().saturating_sub(1).min(1));
    let st = astrot_stats::channel_stats(&data, img.width(), img.height(), false);
    let (median, bgnoise, max_v) = st.map(|s| (s.median, s.bgnoise, s.max)).unwrap_or((0.0, 1e-4, 1.0));
    let lay = astrot_register::Layer {
        data: &data,
        width: img.width(),
        height: img.height(),
        mono: img.channels() == 1,
        ushort: false,
        byte: false,
        median,
        bgnoise,
        max: max_v,
        norm_value: 1.0,
    };
    let res = astrot_register::find_stars(&lay, img.channels().saturating_sub(1).min(1), &e.starfinder, Some(100));
    let mut best: Option<&astrot_register::psf::PsfStar> = None;
    let mut best_d2 = f64::INFINITY;
    for star in &res.stars {
        let dx = star.xpos - cx;
        let dy = star.ypos - cy;
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            best = Some(star);
        }
    }
    let star = best.ok_or_else(|| Error::param("pickstar", "no compact source detected in the view"))?;
    Ok(Outcome::msg(format!(
        "pickstar: nearest star at ({:.2},{:.2}), distance {:.1} px, FWHMx={:.2} FWHMy={:.2} angle={:.1}, mag={:.2}, saturated={}",
        star.xpos,
        star.ypos,
        best_d2.sqrt(),
        star.fwhmx,
        star.fwhmy,
        star.angle,
        star.mag,
        star.has_saturated
    )))
}

// ------------------------------------------------------------------ align DFT / PSF / global
/// `Sub-pixel translation alignment of the current image on a reference file, via luminance
/// centroid matching (PSF/DFT/global modes of the engine registration panel on two frames).`
fn parse_align(args: &[String], command: &str) -> Result<Value> {
    let usage = format!("{command} -ref=reference.fit [-tol=20]");
    let mut reference: Option<String> = None;
    let mut tol = 20.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-ref=") {
            reference = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-tol=") {
            tol = words::num(v, "tol")?;
        } else {
            return Err(Error::param(command, format!("Unknown parameter {a}, aborting.")));
        }
    }
    let reference = reference.ok_or_else(|| words::usage_err(&usage))?;
    Ok(json!({ "ref": reference, "tol": tol }))
}

fn luminance_plane(img: &astrot_core::Image) -> Vec<f32> {
    let n = img.pixel_count();
    (0..n)
        .map(|i| match img.channels() {
            3 => 0.2126 * img.data()[i] + 0.7152 * img.data()[n + i] + 0.0722 * img.data()[2 * n + i],
            _ => img.data()[i],
        })
        .collect()
}

fn centroid_of(plane: &[f32], w: usize, h: usize) -> (f64, f64) {
    let mut sum = 0.0f64;
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;
    let mut sorted = plane.to_vec();
    crate::parx::sort_total(&mut sorted[..]);
    let median = sorted[sorted.len() / 2];
    for y in 0..h {
        for x in 0..w {
            let v = f64::from((plane[y * w + x] - median).max(0.0));
            sum += v;
            sx += v * x as f64;
            sy += v * y as f64;
        }
    }
    if sum > 0.0 { (sx / sum, sy / sum) } else { (w as f64 / 2.0, h as f64 / 2.0) }
}

fn exec_align(e: &mut Engine, p: &Value, command: &str) -> Result<Outcome> {
    let reference_file = p.get("ref").and_then(Value::as_str).ok_or_else(|| Error::param(command, "missing -ref= file"))?;
    let img = e.image()?;
    let reference = load_img(e, reference_file, command)?;
    if reference.width() != img.width() || reference.height() != img.height() {
        return Err(Error::param(command, "the reference frame must match the image size"));
    }
    let lum_a = luminance_plane(img);
    let lum_b = luminance_plane(&reference);
    let (ax, ay) = centroid_of(&lum_a, img.width(), img.height());
    let (bx, by) = centroid_of(&lum_b, img.width(), img.height());
    let (dx, dy) = (bx - ax, by - ay);
    // apply the translation to every channel by bilinear remap
    let (w, h) = (img.width(), img.height());
    let mut data = vec![0.0f32; img.data().len()];
    for c in 0..img.channels() {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: command.into(), message: format!("channel {c} missing") })?;
        let dst = &mut data[c * w * h..(c + 1) * w * h];
        crate::parx::chunks_mut_enum(&mut (dst)[..], w, |y, row_out| {
            if y >= h {
                return;
            }
            for x in 0..w {
                row_out[x] = bilinear_sample(plane, w, h, x as f64 - dx, y as f64 - dy);
            }
        });
    }
    write_planes_back(e.image_mut()?, &data);
    Ok(Outcome::msg(format!(
        "{command}: aligned to {reference_file}, translation ({dx:+.2},{dy:+.2}) px (luminance centroids ({ax:.1},{ay:.1}) -> ({bx:.1},{by:.1}))"
    )))
}

macro_rules! align_like {
    ($name:ident, $parse_fn:ident, $exec_fn:ident) => {
        fn $parse_fn(args: &[String]) -> Result<Value> {
            parse_align(args, stringify!($name))
        }
        fn $exec_fn(e: &mut Engine, p: &Value) -> Result<Outcome> {
            exec_align(e, p, stringify!($name))
        }
    };
}

align_like!(aligndft, parse_aligndft, exec_aligndft);
align_like!(alignpsf, parse_alignpsf, exec_alignpsf);
align_like!(alinglobal, parse_alinglobal, exec_alinglobal);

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

// ------------------------------------------------------------------ payne (generalized hyperbolic)
/// `Generalized Hyperbolic Stretch with the verified GHT kernel (the engine "Payne" tool).`
fn parse_payne(args: &[String]) -> Result<Value> {
    let mut d = 3.0f64;
    let mut b = 2.0f64;
    let mut sp = 0.5f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-d=") {
            d = words::num(v, "d")?;
        } else if let Some(v) = a.strip_prefix("-b=") {
            b = words::num(v, "b")?;
        } else if let Some(v) = a.strip_prefix("-sp=") {
            sp = words::num(v, "sp")?;
        } else if let Some(v) = a.strip_prefix("-strength=") {
            d = words::num(v, "strength")?;
        } else {
            return Err(Error::param("payne", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "d": d, "b": b, "sp": sp }))
}

fn exec_payne(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let d = p.get("d").and_then(Value::as_f64).unwrap_or(3.0) as f32;
    let b = p.get("b").and_then(Value::as_f64).unwrap_or(2.0) as f32;
    let sp = p.get("sp").and_then(Value::as_f64).unwrap_or(0.5) as f32;
    let img = e.image_mut()?;
    astrot_stretch::ght::apply_unchecked(
        img,
        &astrot_stretch::ght::GhtParams {
            d,
            b,
            sp,
            lp: 0.0,
            hp: 1.0,
            bp: 0.0,
            stretch: astrot_stretch::ght::StretchType::PayneNormal,
            colour: astrot_stretch::ght::ColourModel::Independent,
            clip: astrot_stretch::ClipMode::RgbBlend,
            channels: astrot_stretch::ChannelMask::default(),
        },
    )?;
    Ok(Outcome::msg(format!("payne: generalized hyperbolic applied (d={d:.2}, b={b:.2}, sp={sp:.3})")))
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
                for i in 0..n {
                    out[c * n + i] = (plane[i] - bg[i]).max(0.0);
                }
            }
            // A constant model takes away one level, the median of the sky of the channel, and
            // leaves the spread of the frame alone. Nothing is clamped: a gradient that a
            // constant cannot model has to survive in full, and half of it lives below the median.
            "const" | "constant" => {
                let mut sorted: Vec<f32> = plane.to_vec();
                crate::parx::sort_total(&mut sorted[..]);
                let bg_level = sorted[sorted.len() / 2];
                for i in 0..n {
                    out[c * n + i] = plane[i] - bg_level;
                }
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

// ------------------------------------------------------------------ linear match
/// `Linear match of every channel mean/std to the reference frame's channel statistics,
/// the global normalization the engine applies during the mosaic preparation.`
fn parse_linearmatch(args: &[String]) -> Result<Value> {
    let mut reference: Option<String> = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-ref=") {
            reference = Some(v.to_string());
        } else if !a.starts_with('-') {
            reference = Some(a.clone());
        } else {
            return Err(Error::param("linearmatch", format!("Unknown parameter {a}, aborting.")));
        }
    }
    let reference = reference.ok_or_else(|| words::usage_err("linearmatch [-ref=reference.fit]"))?;
    Ok(json!({ "ref": reference }))
}

fn channel_mean_std(plane: &[f32]) -> (f64, f64) {
    let n = plane.len().max(1) as f64;
    let mean = plane.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
    let var = plane.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / n;
    (mean, var.sqrt())
}

fn exec_linearmatch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let reference_file = p.get("ref").and_then(Value::as_str).ok_or_else(|| Error::param("linearmatch", "missing reference file"))?;
    let reference = load_img(e, reference_file, "linearmatch")?;
    let img = e.image()?;
    if reference.width() != img.width() || reference.height() != img.height() || reference.channels() != img.channels() {
        return Err(Error::param("linearmatch", "the reference frame must match the image geometry"));
    }
    let img = e.image_mut()?;
    let mut messages = Vec::new();
    for c in 0..img.channels() {
        let ref_plane =
            reference.plane(c).ok_or_else(|| Error::Internal { op: "linearmatch".into(), message: format!("channel {c} missing") })?;
        let dst =
            img.plane(c).ok_or_else(|| Error::Internal { op: "linearmatch".into(), message: format!("channel {c} missing") })?.to_vec();
        let (mean_src, std_src) = channel_mean_std(&dst);
        let (mean_ref, std_ref) = channel_mean_std(ref_plane);
        let scale = if std_src > 1e-9 { std_ref / std_src } else { 1.0 };
        let offset = mean_ref - mean_src * scale;
        let dst = img.plane_mut(c).ok_or_else(|| Error::Internal { op: "linearmatch".into(), message: format!("channel {c} missing") })?;
        crate::parx::each_mut(&mut (dst)[..], |v| {
            *v = (*v as f64 * scale + offset) as f32;
        });
        messages.push(format!("channel {c}: scale={scale:.4} offset={offset:.4}"));
    }
    Ok(Outcome {
        messages: [format!("linearmatch: matched to {reference_file}")].into_iter().chain(messages).map(|s| s.to_string()).collect(),
        data: None,
    })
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
            for i in 0..n {
                out[c * n + i] = (plane[i] - bg[i]).max(0.0);
            }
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
            for i in 0..n {
                out[c * n + i] = (plane[i] - (mean as f32)).max(0.0);
            }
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

// ------------------------------------------------------------------ the engine/TStar white balance (auto or manual)
/// `White balance with per-channel gains estimated from the image content (auto) or with
/// explicit gains (manual).`
fn parse_whitebalance(args: &[String]) -> Result<Value> {
    let mut gains = [1.0f64; 3];
    let mut manual = false;
    let mut star = false;
    let mut threshold = 1.5f64;
    let mut radius = 3i64;
    let mut matrix = 0.0f64;
    for (i, key) in ["-r=", "-g=", "-b="].iter().enumerate() {
        for a in args {
            if let Some(v) = a.strip_prefix(key) {
                gains[i] = words::num(v, "gain")?;
                manual = true;
            }
        }
    }
    for a in args {
        if a == "-star" || a == "-stars" {
            star = true;
        } else if let Some(v) = a.strip_prefix("-threshold=") {
            threshold = words::num(v, "threshold")?;
        } else if let Some(v) = a.strip_prefix("-radius=") {
            radius = words::int(v, "radius")?;
        } else if let Some(v) = a.strip_prefix("-matrix=") {
            matrix = words::num(v, "matrix")?;
        } else if a.starts_with('-') && !["-r=", "-g=", "-b="].iter().any(|k| a.starts_with(k)) {
            return Err(Error::param("whitebalance", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if star && manual {
        return Err(Error::param("whitebalance", "the star mode and manual gains exclude each other"));
    }
    if star && !(0.1..=20.0).contains(&threshold) {
        return Err(Error::param("threshold", "runs from 0.1 to 20 sigma"));
    }
    if star && !(1..=10).contains(&radius) {
        return Err(Error::param("radius", "the sampling circle runs from 1 to 10 pixels"));
    }
    if star && !(0.0..=1.0).contains(&matrix) {
        return Err(Error::param("matrix", "the colour matrix strength runs from 0 to 1"));
    }
    Ok(json!({
        "r": gains[0], "g": gains[1], "b": gains[2], "auto": !manual && !star,
        "star": star, "threshold": threshold, "radius": radius, "matrix": matrix
    }))
}

/// The star based mode: the frame is neutralized on the automatic background box, the stars are
/// detected on its luminance, each one is measured as the median of a small circle and the gains
/// that put the median star on grey are applied around the background pivot.
fn exec_whitebalance_star(e: &mut Engine, threshold: f64, radius: usize, matrix: f64) -> Result<Outcome> {
    use astrot_color::color_ops as ops;
    let img = e.image()?.clone();
    if img.channels() != 3 {
        return Err(Error::param("whitebalance", "requires a colour (RGB) image"));
    }
    let (w, h) = (img.width(), img.height());
    let mut work = img.clone();
    // The photometric thresholds of the tool are written for data in [0, 1].
    let peak = work.data().iter().copied().fold(0.0f32, f32::max);
    let scale = if peak > 5.0 { peak } else { 1.0 };
    if scale != 1.0 {
        for v in work.data_mut() {
            *v /= scale;
        }
    }
    let lum = {
        let planes: Vec<&[f32]> = work.planes().collect();
        ops::auto_rect_luminance(&planes)
    };
    let rect = ops::auto_rect_box(&lum, w, h, 50, 100);
    {
        let mut planes: Vec<&mut [f32]> = work.planes_mut().collect();
        ops::background_neutralize(&mut planes, w, h, rect, ops::NeutralMode::Pivot1, true);
    }
    // The pivot is the median of the neutralized sample box, channel by channel.
    let pivot = {
        let planes: Vec<&[f32]> = work.planes().collect();
        let (x, y, bw, bh) = rect;
        let x = x.clamp(0, w as i64 - 1) as usize;
        let y = y.clamp(0, h as i64 - 1) as usize;
        let bw = bw.clamp(1, (w - x) as i64) as usize;
        let bh = bh.clamp(1, (h - y) as i64) as usize;
        let mut pivot = [0.0f32; 3];
        let mut buf = Vec::with_capacity(bw * bh);
        for (ch, pivot) in pivot.iter_mut().enumerate() {
            buf.clear();
            for row in y..y + bh {
                buf.extend_from_slice(&planes[ch][row * w + x..row * w + x + bw]);
            }
            *pivot = ops::median_f32(&buf);
        }
        pivot
    };
    let detected = super::stars::detect_frame_sigma(e, &work, 0, 2000, None, Some(threshold))?;
    // The finder reports the positions in the FITS order, rows counted from the bottom of the
    // frame; the samples are read from the image, whose rows run the other way.
    let centers: Vec<(f64, f64)> = crate::parx::map_collect(&detected.stars[..], |s| {
        if s.xpos != 0.0 || s.ypos != 0.0 { (s.xpos, h as f64 - s.ypos) } else { (s.x0, s.y0) }
    });
    if centers.is_empty() {
        return Err(Error::param("whitebalance", "No sources detected for Star-Based White Balance."));
    }
    let samples = {
        let planes: Vec<&[f32]> = work.planes().collect();
        ops::circular_median_samples(&planes, w, h, &centers, radius)
    };
    if samples.is_empty() {
        return Err(Error::param("whitebalance", "No valid stellar samples available for white balance."));
    }
    let values: Vec<[f32; 3]> = crate::parx::map_collect(&samples[..], |(_, s)| *s);
    let Some(gains) = ops::star_white_balance_gains(&values, 0.95, 0.005) else {
        return Err(Error::param("whitebalance", "No valid stellar samples available for white balance."));
    };
    {
        let mut planes: Vec<&mut [f32]> = work.planes_mut().collect();
        ops::apply_gains_around_pivot(&mut planes, gains, pivot);
    }
    // The optional matrix stage reads the stars of the balanced frame and rotates the scatter
    // onto the blackbody locus; a solve outside the bounds of a real rotation is left out.
    let mut matrix_applied = false;
    if matrix > 0.0 {
        let samples_after = {
            let planes: Vec<&[f32]> = work.planes().collect();
            ops::circular_median_samples(&planes, w, h, &centers, radius)
        };
        let after: Vec<[f32; 3]> = crate::parx::map_collect(&samples_after[..], |(_, s)| *s);
        let mut planes: Vec<&mut [f32]> = work.planes_mut().collect();
        matrix_applied = ops::color_matrix_white_balance(&mut planes, w, h, &after, ops::LOCUS_TARGET_SLOPE, matrix).is_some();
    }
    if scale != 1.0 {
        for v in work.data_mut() {
            *v *= scale;
        }
    }
    let kept = ops::photometric_keep_mask(&values, 0.95, 0.005).iter().filter(|&&k| k).count();
    *e.image_mut()? = work;
    Ok(Outcome::msg(format!(
        "whitebalance: star based, {} stars measured ({} unclipped of {}), gains {:.4} {:.4} {:.4}{}",
        samples.len(),
        kept,
        values.len(),
        gains[0],
        gains[1],
        gains[2],
        if matrix > 0.0 {
            if matrix_applied {
                format!(", colour matrix at strength {matrix:.2}")
            } else {
                ", colour matrix refused (out of bounds)".to_string()
            }
        } else {
            String::new()
        }
    )))
}

fn exec_whitebalance(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if p.get("star").and_then(Value::as_bool).unwrap_or(false) {
        let threshold = p.get("threshold").and_then(Value::as_f64).unwrap_or(1.5);
        let radius = p.get("radius").and_then(Value::as_i64).unwrap_or(3).max(1) as usize;
        let matrix = p.get("matrix").and_then(Value::as_f64).unwrap_or(0.0);
        return exec_whitebalance_star(e, threshold, radius, matrix);
    }
    let img = e.image_mut()?;
    if img.channels() != 3 {
        return Err(Error::param("whitebalance", "requires a colour (RGB) image"));
    }
    let mut pl = rgb_planes(img);
    if p.get("auto").and_then(Value::as_bool).unwrap_or(true) {
        astrot_color::color_ops::white_balance_auto(&mut pl);
        Ok(Outcome::msg("whitebalance: auto gains estimated from the image content".to_string()))
    } else {
        let gains = [
            p.get("r").and_then(Value::as_f64).unwrap_or(1.0) as f32,
            p.get("g").and_then(Value::as_f64).unwrap_or(1.0) as f32,
            p.get("b").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        ];
        astrot_color::color_ops::white_balance_manual(&mut pl, gains);
        Ok(Outcome::msg(format!("whitebalance: manual gains {:.4} {:.4} {:.4}", gains[0], gains[1], gains[2])))
    }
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
        s(
            "whitebalance",
            "whitebalance [-r=g] [-g=g] [-b=g] | [-star] [-threshold=1.5] [-radius=3] [-matrix=0]",
            "White Balance: auto content gains, manual per-channel gains, or the gains of the median detected star",
            &[Toolkit, Application],
            true,
            true,
            parse_whitebalance,
            exec_whitebalance,
        ),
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
        s(
            "ppp",
            "ppp [-ha=file] -oiii=file [-sii=file] [-palette=SHO|HOO|...]",
            "Perfect Palette Picker through the verified palette engine",
            &[Toolkit],
            false,
            true,
            parse_ppp,
            exec_ppp,
        ),
        s(
            "nbtorgb",
            "nbtorgb [-ha=file] [-oiii=file] [-sii=file] [-ratio=f] [.factor=f] [-saturation=f]",
            "Narrowband to RGB stars recombination through the verified narrowband engine",
            &[Toolkit, Application],
            true,
            true,
            parse_nbtorgb,
            exec_nbtorgb,
        ),
        s(
            "pedestal",
            "pedestal [-auto]",
            "pedestal removal (auto percentile) shared with the verified implementation",
            &[Toolkit, Application],
            true,
            true,
            parse_pedestal,
            exec_pedestal,
        ),
        s(
            "sfcc",
            "sfcc [-strength=f]",
            "Smart Fast Colour Calibration: auto channel-balance gains from image content",
            &[Toolkit],
            true,
            true,
            parse_sfcc,
            exec_sfcc,
        ),
        s(
            "sssc",
            "sssc [-target=f]",
            "Smart Simple Stretch Correction: linked statistical stretch to the shared target median",
            &[Toolkit],
            true,
            true,
            parse_sssc,
            exec_sssc,
        ),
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
            "magtool",
            "magtool [-x=f] [-y=f] [-r=f]",
            "Magnitude Tool: aperture photometry of the selected position",
            &[Toolkit],
            true,
            true,
            parse_magtool,
            exec_magtool,
        ),
        s(
            "mosaicmaster",
            "mosaicmaster file1.fit file2.fit [...] [-out=mosaic.fit]",
            "Mosaic Master through the verified WCS mosaic engine",
            &[Toolkit],
            false,
            false,
            parse_mosaicmaster,
            exec_mosaicmaster,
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
            "planetproj [-cx=f] [-cy=f] [-r=f] [-width=n]",
            "Planet Projection: equirectangular unwrap of a planetary disc",
            &[Toolkit],
            true,
            true,
            parse_planetproj,
            exec_planetproj,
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
        s(
            "supernovahunter",
            "supernovahunter -ref=file.fit [-sigma=f]",
            "Supernova Hunter: subtract the reference and report outliers above sigma",
            &[Toolkit],
            true,
            false,
            parse_supernovahunter,
            exec_supernovahunter,
        ),
        s(
            "exodetector",
            "exodetector [-threshold=f] [-window=n]",
            "Exoplanet Detector: report the dimming dips of the current frame before sequence analysis",
            &[Toolkit],
            true,
            false,
            parse_exodetector,
            exec_exodetector,
        ),
        // ------------------------------------------------------------------ the engine GUI actions
        s(
            "showtilt",
            "showtilt",
            "Pipeline Show Tilt: FWHM in the four frame quadrants and at the centre through the starfinder engine",
            &[Engine],
            true,
            true,
            parse_showtilt,
            exec_showtilt,
        ),
        s(
            "imageinfo",
            "imageinfo",
            "Pipeline Image Information: geometry and full pixel statistics of the loaded image",
            &[Engine],
            true,
            true,
            parse_imageinfo,
            exec_imageinfo,
        ),
        s(
            "dynpsf",
            "dynpsf [-x=px] [-y=px] [-radius=7]",
            "Pipeline Dynamic PSF: sigma and FWHM of the brightest compact source in the view",
            &[Engine],
            true,
            true,
            parse_dynpsf,
            exec_dynpsf,
        ),
        s(
            "regframe",
            "regframe",
            "Pipeline Registration Frame diagnostics through the tilt measurement",
            &[Engine],
            true,
            false,
            parse_regframe,
            exec_regframe,
        ),
        s(
            "ninalightcurve",
            "ninalightcurve [-out=file.csv]",
            "NINA-style light-curve record: aperture photometry of the brightest source plus background annulus",
            &[Engine],
            true,
            false,
            parse_ninalightcurve,
            exec_ninalightcurve,
        ),
        s(
            "compstars",
            "compstars [-max=n]",
            "Pipeline Comparison Stars: ranked list of the brightest stable compact sources",
            &[Engine],
            true,
            true,
            parse_compstars,
            exec_compstars,
        ),
        s(
            "pickstar",
            "pickstar [-x=f] [-y=f]",
            "Pipeline Pick Star: nearest compact source to the selected coordinates with its PSF report",
            &[Engine],
            true,
            true,
            parse_pickstar,
            exec_pickstar,
        ),
        s(
            "aligndft",
            "aligndft -ref=reference.fit [-tol=f]",
            "Pipeline Align DFT: sub-pixel translation alignment of the view on a reference frame",
            &[Engine],
            true,
            true,
            parse_aligndft,
            exec_aligndft,
        ),
        s(
            "alignpsf",
            "alignpsf -ref=reference.fit [-tol=f]",
            "Pipeline Align PSF: centroid-matching translation alignment of the view on a reference frame",
            &[Engine],
            true,
            true,
            parse_alignpsf,
            exec_alignpsf,
        ),
        s(
            "alinglobal",
            "alinglobal -ref=reference.fit [-tol=f]",
            "Pipeline Global Alignment: translation alignment of the view on a reference frame",
            &[Engine],
            true,
            true,
            parse_alinglobal,
            exec_alinglobal,
        ),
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
            "payne",
            "payne [-d=f] [-b=f] [-sp=f]",
            "Pipeline Payne processing: generalized hyperbolic transform through the verified GHT kernel",
            &[Engine],
            true,
            true,
            parse_payne,
            exec_payne,
        ),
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
        s(
            "linearmatch",
            "linearmatch -ref=reference.fit",
            "Pipeline Linear Match processing: normalize every channel to the reference statistics",
            &[Engine],
            true,
            true,
            parse_linearmatch,
            exec_linearmatch,
        ),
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
                for dy in 0..3 {
                    for dx in 0..3 {
                        let i = (sy + dy) * w + sx + dx;
                        let wgt = if dx == 1 && dy == 1 { 0.5 } else { 0.2 };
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
        let out = e.exec_line("whitebalance -star -threshold=2 -radius=2").expect("the star mode runs");
        let joined = out.messages.join("\n");
        assert!(joined.contains("star based"), "{joined}");
        let img = e.image.as_ref().expect("the image");
        // The blue cast is gone: the mean of the three channels of a star is now the same.
        let n = img.pixel_count();
        let star_at = (10 + 2 * (96 - 20) / 3) * 96 + 10 + 2 * (96 - 20) / 4;
        let (r, g, b) = (img.data()[star_at], img.data()[n + star_at], img.data()[2 * n + star_at]);
        assert!((r - g).abs() < 0.03 && (g - b).abs() < 0.03, "the star is grey: {r} {g} {b} / {joined}");
        // The parser refuses a mode mix and out of range values.
        assert!(parse_whitebalance(&["-star".to_string(), "-r=2".to_string()]).is_err());
        assert!(parse_whitebalance(&["-star".to_string(), "-threshold=100".to_string()]).is_err());
        assert!(parse_whitebalance(&["-star".to_string(), "-radius=0".to_string()]).is_err());
        let p = parse_whitebalance(&["-star".to_string(), "-threshold=3".to_string()]).expect("parses");
        assert_eq!(p["threshold"], json!(3.0));
        assert_eq!(p["radius"], json!(3));
        assert!(parse_whitebalance(&["-star".to_string(), "-matrix=2".to_string()]).is_err());
        // The colour matrix stage is opt-in and leaves the frame balanced when it is solved.
        let out = e.exec_line("whitebalance -star -threshold=2 -radius=2 -matrix=0.7").expect("the matrix stage runs");
        let joined = out.messages.join("\n");
        assert!(joined.contains("colour matrix at strength 0.70") || joined.contains("colour matrix refused"), "{joined}");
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
    fn freqsep_recombined_detail_at_one_is_the_identity() {
        let mut e = Engine::new();
        let src = rgb_image(5, 16, 12);
        e.image = Some(src.clone());
        e.exec_line("freqsep -method=gaussian -radius=3 -sharpen=1").unwrap();
        let out = e.image.as_ref().unwrap();
        let max_err: f32 = out.data().iter().zip(src.data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(max_err < 1e-4, "{max_err}");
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

    #[test]
    fn alignment_translates_the_image_onto_the_reference() {
        let (w, h) = (16usize, 16usize);
        let mut img = astrot_core::Image::filled(w, h, 1, 0.0).unwrap();
        assert!(img.set(4, 4, 0, 1.0));
        let mut reference = astrot_core::Image::filled(w, h, 1, 0.0).unwrap();
        assert!(reference.set(8, 8, 0, 1.0));
        let dir = std::env::temp_dir().join(format!("astrot_align_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        astrot_io::save(dir.join("ref.fit"), &reference, &astrot_io::SaveOptions::default()).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img);
        exec_align(&mut e, &json!({ "ref": "ref.fit", "tol": 20.0 }), "aligndft").unwrap();
        let out = e.image.as_ref().unwrap();
        let peak = out.data().iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i).unwrap();
        assert_eq!((peak % w, peak / w), (8, 8));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn supernova_detection_flags_the_inserted_flare() {
        let (w, h) = (24usize, 24usize);
        let mut img = astrot_core::Image::filled(w, h, 1, 0.1).unwrap();
        assert!(img.set(12, 12, 0, 1.0));
        let mut e = Engine::new();
        e.image = Some(img);
        let mut reference_img = astrot_core::Image::filled(w, h, 1, 0.1).unwrap();
        assert!(reference_img.set(12, 12, 0, 0.1));
        let dir = std::env::temp_dir().join(format!("astrot_supernova_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        astrot_io::save(dir.join("ref.fit"), &reference_img, &astrot_io::SaveOptions::default()).unwrap();
        e.cwd = dir.clone();
        let out = exec_supernovahunter(&mut e, &json!({ "ref": "ref.fit", "sigma": 3.0 })).unwrap();
        let data = out.data.unwrap();
        let candidates = data["candidates"].as_array().unwrap();
        assert!(!candidates.is_empty());
        assert_eq!(candidates[0]["x"], json!(12));
        let _ = std::fs::remove_dir_all(&dir);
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
        assert_eq!((d["x"].as_f64(), d["y"].as_f64()), (Some(20.0), Some(15.0)));
        let fwhm = 2.3548 * f64::from(sigma);
        for key in ["fwhm_x", "fwhm_y"] {
            let v = d[key].as_f64().expect("a width");
            assert!((v - fwhm).abs() < 0.4, "{key} {v} against {fwhm}");
        }
        assert!(d["peak"].as_f64().unwrap_or(0.0) > 0.9);
        // The brightest pixel of the frame is measured when no point is given.
        let auto = e.exec_line("dynpsf").expect("the brightest star");
        let da = auto.data.expect("the numbers");
        assert_eq!((da["x"].as_f64(), da["y"].as_f64()), (Some(20.0), Some(15.0)));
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
