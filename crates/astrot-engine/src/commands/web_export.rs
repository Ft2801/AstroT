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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! `export_web`: a picture ready for a site, a forum or a phone, written in one go. The image is
//! stretched when it is still linear, turned into sRGB, reduced, signed and written as JPEG, PNG
//! or WebP. The file holds the picture and its colour profile only: nothing of the header, where
//! the place of the observatory may be.

use std::path::Path;

use astrot_core::{Error, Image, Result};
use astrot_io::export;
use astrot_ops::signature_insert::{Anchor, SignaturePlacement, composite, place};
use astrot_ops::{Interpolation, resample};
use astrot_stretch::display::{DisplayMode, DisplayOptions};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const NAME: &str = "export_web";
const USAGE: &str = "export_web file [-format=jpg|png|webp] [-side=2048] [-quality=90] [-stretch] [-signature=file.png] [-anchor=bottom_right] [-size=20] [-margin=20] [-opacity=100] [-hdr=2] [-hdrfrom=60]";

/// How the picture is made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebOptions {
    /// The longest side in pixels, 0 for the size of the image; an image is never enlarged.
    pub side: u32,
    /// `jpg`, `png` or `webp`.
    pub format: String,
    /// JPEG and WebP: 10 to 100.
    pub quality: f64,
    /// The AutoStretch of the screen, for an image still linear.
    pub stretch: bool,
    /// The picture of the signature, a PNG with its transparency; empty for none.
    pub signature: String,
    pub anchor: String,
    /// The width of the signature in per cent of the width of the picture.
    pub size: f64,
    /// The distance of the signature from the border, in pixels of the picture.
    pub margin: f64,
    pub opacity: f64,
    /// JPEG: how many stops the brightest parts gain on an HDR screen, 0 for a normal picture.
    pub hdr: f64,
    /// The level, in per cent, from which the picture gets brighter on an HDR screen.
    pub hdr_from: f64,
}

impl Default for WebOptions {
    fn default() -> Self {
        Self {
            side: 2048,
            format: "jpg".into(),
            quality: 90.0,
            stretch: false,
            signature: String::new(),
            anchor: "bottom_right".into(),
            size: 20.0,
            margin: 20.0,
            opacity: 100.0,
            hdr: 0.0,
            hdr_from: 60.0,
        }
    }
}

/// The size of a picture of `w` x `h` pixels brought to `side` on its longest side.
fn reduced(w: usize, h: usize, side: u32) -> (usize, usize) {
    let long = w.max(h) as f64;
    if side == 0 || long <= f64::from(side) {
        return (w, h);
    }
    let k = f64::from(side) / long;
    (((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1))
}

/// The picture the options make of `img`, from its top row, in sRGB. `signature` is the file of
/// the options, resolved.
pub fn web_picture(img: &Image, o: &WebOptions, signature: Option<&Path>) -> Result<Image> {
    if img.channels() != 1 && img.channels() != 3 {
        return Err(Error::unsupported(NAME, "only 1 or 3 channels"));
    }
    let mut out = img.clone();
    let profile = out.meta.icc_profile.take().unwrap_or_default();
    let channels = out.channels();
    astrot_color::screen::translate(out.data_mut(), channels, &profile);
    if o.stretch {
        let opt = DisplayOptions { mode: DisplayMode::AutoStretch, max_width: 0, max_height: 0, hd: true, ..Default::default() };
        out = astrot_stretch::display::burn(&out, &opt);
    }
    crate::parx::each_mut(out.data_mut(), |v| *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
    if !out.meta.display_top_down {
        astrot_io::flip_rows(&mut out);
        out.meta.display_top_down = true;
    }
    let (w, h) = reduced(out.width(), out.height(), o.side);
    if (w, h) != (out.width(), out.height()) {
        out = resample(&out, w, h, Interpolation::Area, false)?;
    }
    if let Some(path) = signature {
        out = signed(out, o, path)?;
    }
    let mut clean = Image::from_planar(w, h, out.channels(), out.data().to_vec())?;
    clean.meta.display_top_down = true;
    clean.meta.icc_profile = astrot_color::icc::default_bytes("sRGB", clean.channels());
    Ok(clean)
}

fn signed(img: Image, o: &WebOptions, path: &Path) -> Result<Image> {
    let anchor = Anchor::parse(&o.anchor).ok_or_else(|| Error::param("anchor", format!("one of {}", Anchor::NAMES.join(", "))))?;
    let (iw, ih, raster) = astrot_io::load_rgba(path)?;
    let (w, h) = (img.width(), img.height());
    // A signature has its colours: a grey picture becomes a colour one.
    let mut data = if img.channels() == 1 { img.data().repeat(3) } else { img.data().to_vec() };
    // The signature is reduced first by areas, then placed at its own size: a large file does not
    // lose its thin strokes.
    let scale = (o.size / 100.0 * w as f64 / iw as f64).min(h as f64 / ih as f64);
    let (nw, nh) = (((iw as f64 * scale).round() as usize).max(1), ((ih as f64 * scale).round() as usize).max(1));
    let (raster, iw, ih) = if nw < iw { (reduce_rgba(&raster, iw, ih, nw, nh)?, nw, nh) } else { (raster, iw, ih) };
    let placement = SignaturePlacement {
        anchor,
        margin: (o.margin, o.margin),
        scale: 100.0 * nw as f64 / iw as f64,
        rotation: 0.0,
        opacity: o.opacity,
    };
    let placed = place(w, h, iw, ih, &placement).ok_or_else(|| Error::param("signature", "the signature does not fit this picture"))?;
    composite(&mut data, w, h, 3, &raster, iw, ih, &placed.transform, o.opacity / 100.0);
    Image::from_planar(w, h, 3, data)
}

/// An RGBA raster (samples interleaved) reduced by areas, its colours weighted by their alpha.
fn reduce_rgba(src: &[f32], w: usize, h: usize, nw: usize, nh: usize) -> Result<Vec<f32>> {
    let (px, n, m) = (src.as_chunks::<4>().0, w * h, nw * nh);
    let mut planes = vec![0.0f32; n * 4];
    crate::parx::each_mut_enum(&mut planes, |k, v| {
        let (c, p) = (k / n, px[k % n]);
        *v = if c < 3 { p[c] * p[3] } else { p[3] };
    });
    let small = resample(&Image::from_planar(w, h, 4, planes)?, nw, nh, Interpolation::Area, false)?;
    let d = small.data();
    let mut out = vec![0.0f32; m * 4];
    crate::parx::chunks_exact_mut_enum(&mut out, 4, |i, to| {
        let a = d[3 * m + i];
        let c = |k: usize| if a > 0.0 { (d[k * m + i] / a).clamp(0.0, 1.0) } else { 0.0 };
        to.copy_from_slice(&[c(0), c(1), c(2), a]);
    });
    Ok(out)
}

/// How much of the gain of the HDR picture each pixel takes, from 0 at the level `from` to 1 at
/// white: the brightest channel decides, so a coloured star keeps its colour.
fn gain_map(img: &Image, from: f64) -> Result<Image> {
    let n = img.width() * img.height();
    let (d, from) = (img.data(), (from / 100.0).clamp(0.0, 0.99) as f32);
    let mut map = vec![0.0f32; n];
    crate::parx::chunks_mut_enum(&mut map, img.width(), |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let level = (0..img.channels()).fold(0.0f32, |m, c| m.max(d[c * n + y * img.width() + x]));
            let t = ((level - from) / (1.0 - from)).clamp(0.0, 1.0);
            *v = t * t * 2.0f32.mul_add(-t, 3.0);
        }
    });
    Image::from_planar(img.width(), img.height(), 1, map)
}

/// The file of a picture made by [`web_picture`].
pub fn web_bytes(img: &Image, o: &WebOptions) -> Result<Vec<u8>> {
    let quality = o.quality.round().clamp(10.0, 100.0);
    match o.format.as_str() {
        "png" => astrot_io::png_bytes(img, astrot_core::SampleFormat::U8),
        "webp" => {
            let bytes = export::webp_bytes(img, quality as f32, false, false)?;
            Ok(match img.meta.icc_profile.as_deref() {
                Some(profile) => export::webp_with_profile(&bytes, img.width(), img.height(), profile),
                None => bytes,
            })
        }
        "jpg" | "jpeg" => {
            let base = export::jpeg_bytes(img, quality as u8, false)?;
            if o.hdr <= 0.0 {
                return Ok(base);
            }
            let map = export::jpeg_bytes(&gain_map(img, o.hdr_from)?, quality as u8, false)?;
            astrot_io::gainmap::with_gain_map(&base, &map, o.hdr).ok_or_else(|| Error::unsupported(NAME, "the HDR picture"))
        }
        other => Err(Error::param("format", format!("{other} is not jpg, png or webp"))),
    }
}

/// The picture as the file `bytes` shows it, with what its compression has changed.
pub fn web_shown(img: Image, bytes: &[u8], o: &WebOptions) -> Result<Image> {
    let name = Path::new("preview");
    let mut shown = match o.format.as_str() {
        "png" => return Ok(img),
        "webp" => astrot_io::read_webp_bytes(name, bytes)?,
        _ => astrot_io::jpeg::read_jpeg_bytes(name, bytes)?,
    };
    shown.meta.display_top_down = true;
    Ok(shown)
}

#[derive(Debug, Serialize, Deserialize)]
struct WebParams {
    file: String,
    #[serde(flatten)]
    options: WebOptions,
}

fn parse(args: &[String]) -> Result<Value> {
    let mut o = WebOptions::default();
    let file = words::positionals(args).first().map(|s| (*s).to_string()).ok_or_else(|| words::usage_err(USAGE))?;
    if let Some(ext) = Path::new(&file).extension().map(|x| x.to_string_lossy().to_ascii_lowercase())
        && ["jpg", "jpeg", "png", "webp"].contains(&ext.as_str())
    {
        o.format = ext.replace("jpeg", "jpg");
    }
    for a in args.iter().filter(|a| a.starts_with('-')) {
        let (key, value) = a.trim_start_matches('-').split_once('=').unwrap_or((a.trim_start_matches('-'), ""));
        let number = |low: f64, high: f64| -> Result<f64> {
            let v: f64 = words::num(value, key)?;
            if !(low..=high).contains(&v) {
                return Err(Error::param(key, format!("{v} is not between {low} and {high}")));
            }
            Ok(v)
        };
        match key {
            "format" => o.format = value.to_ascii_lowercase().replace("jpeg", "jpg"),
            "side" => o.side = number(0.0, 65535.0)? as u32,
            "quality" => o.quality = number(10.0, 100.0)?,
            "stretch" => o.stretch = true,
            "signature" => o.signature = value.to_string(),
            "anchor" => o.anchor = value.to_string(),
            "size" => o.size = number(1.0, 100.0)?,
            "margin" => o.margin = number(0.0, 10000.0)?,
            "opacity" => o.opacity = number(0.0, 100.0)?,
            "hdr" => o.hdr = if value.is_empty() { 2.0 } else { number(0.0, 4.0)? },
            "hdrfrom" => o.hdr_from = number(0.0, 95.0)?,
            _ => return Err(Error::param(NAME, format!("Unknown parameter {a}, aborting."))),
        }
    }
    if !["jpg", "png", "webp"].contains(&o.format.as_str()) {
        return Err(Error::param("format", format!("{} is not jpg, png or webp, aborting.", o.format)));
    }
    if o.hdr > 0.0 && o.format != "jpg" {
        return Err(Error::param("hdr", "the HDR picture is a JPEG, aborting."));
    }
    if Anchor::parse(&o.anchor).is_none() {
        return Err(Error::param("anchor", format!("one of {}, got {}", Anchor::NAMES.join(", "), o.anchor)));
    }
    ser(&WebParams { file, options: o })
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: WebParams = de(v)?;
    let o = &p.options;
    let known = Path::new(&p.file).extension().map(|x| x.to_string_lossy().to_ascii_lowercase().replace("jpeg", "jpg"));
    let name = if known.as_deref() == Some(o.format.as_str()) { p.file.clone() } else { format!("{}.{}", p.file, o.format) };
    let path = e.resolve(&super::io::expand_home(&name));
    let signature = (!o.signature.trim().is_empty()).then(|| e.resolve(&super::io::expand_home(o.signature.trim())));
    let img = web_picture(e.image()?, o, signature.as_deref())?;
    let bytes = web_bytes(&img, o)?;
    export::write_bytes(&path, &bytes)?;
    Ok(Outcome {
        messages: vec![format!(
            "Web picture saved: {}, {}x{} pixels, {} KB",
            path.display(),
            img.width(),
            img.height(),
            bytes.len().div_ceil(1024)
        )],
        data: Some(json!({ "file": path.to_string_lossy(), "width": img.width(), "height": img.height(), "bytes": bytes.len() })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: NAME,
        aliases: &[],
        usage: USAGE,
        summary: "Write the image as a picture for the web: sRGB, reduced, with a signature, without the header",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Bright on the first half of the rows, held from the bottom as a FITS is: it is the bottom
    /// of the picture.
    fn frame(w: usize, h: usize, c: usize) -> Image {
        let plane = (0..w * h).map(|i| if i < w * h / 2 { 0.8 } else { 0.2 });
        let mut img = Image::from_planar(w, h, c, plane.collect::<Vec<f32>>().repeat(c)).unwrap();
        img.meta.display_top_down = false;
        img.meta.icc_profile = astrot_color::icc::default_bytes("sRGB", c);
        img.meta.set("SITELAT", astrot_core::CardValue::Str("41 53 24".into()), "");
        img
    }

    #[test]
    fn the_picture_is_reduced_upright_and_without_the_header() {
        let dir = std::env::temp_dir().join(format!("astrot_web_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        for channels in [1, 3] {
            e.image = Some(frame(400, 200, channels));
            for ext in ["jpg", "png", "webp"] {
                let out = e.exec_line(&format!("export_web m31_{channels}.{ext} -side=100")).unwrap();
                let file = dir.join(format!("m31_{channels}.{ext}"));
                let bytes = std::fs::read(&file).unwrap();
                assert_eq!(out.data.unwrap()["bytes"].as_u64(), Some(bytes.len() as u64));
                assert!(!bytes.windows(7).any(|w| w == b"SITELAT" || w == b"41 53 2"), "{ext}");
                let back = astrot_io::load_as_stored(&file).unwrap();
                assert_eq!((back.width(), back.height()), (100, 50), "{ext}");
                assert!(back.meta.icc_profile.is_some(), "{ext}: the profile is in the file");
                let (top, bottom) = (back.data()[5 * 100 + 50], back.data()[45 * 100 + 50]);
                let (top, bottom) = if back.meta.display_top_down { (top, bottom) } else { (bottom, top) };
                assert!((top - 0.2).abs() < 0.02 && (bottom - 0.8).abs() < 0.02, "{ext}: {top} {bottom}");
            }
        }
        // never enlarged, and never over the image it comes from
        e.image = Some(frame(40, 20, 3));
        let out = e.exec_line("export_web small -side=2048 -format=png").unwrap().data.unwrap();
        assert_eq!((out["width"].as_u64(), out["height"].as_u64()), (Some(40), Some(20)));
        assert!(dir.join("small.png").is_file());
        assert!(e.exec_line("export_web a -format=gif").is_err());
        assert!(e.exec_line("export_web a -quality=5").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_signature_keeps_its_share_of_the_picture() {
        let dir = std::env::temp_dir().join(format!("astrot_websig_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sig = dir.join("sig.png");
        let red: Vec<f32> = [1.0, 0.0, 0.0, 1.0].repeat(200 * 50);
        astrot_io::write_png_rgba(&sig, 200, 50, &red).unwrap();
        let o = WebOptions { side: 200, size: 25.0, margin: 10.0, ..WebOptions::default() };
        let out = web_picture(&frame(800, 400, 1), &o, Some(&sig)).unwrap();
        assert_eq!((out.width(), out.height(), out.channels()), (200, 100, 3));
        let red_at = |x: usize, y: usize| out.data()[y * 200 + x] > 0.9 && out.data()[2 * 200 * 100 + y * 200 + x] < 0.1;
        // 50 x 13 pixels, 10 from the right and from the bottom
        assert!(red_at(165, 84) && red_at(142, 80) && red_at(187, 88));
        assert!(!red_at(137, 84) && !red_at(193, 84) && !red_at(165, 94) && !red_at(165, 70));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_hdr_picture_brightens_only_the_bright_parts() {
        let img = Image::from_planar(4, 1, 3, [0.1, 0.6, 0.8, 1.0, 0.1, 0.2, 0.2, 1.0, 0.1, 0.2, 0.2, 1.0].to_vec()).unwrap();
        let map = gain_map(&img, 60.0).unwrap();
        assert!(map.data()[0] == 0.0 && map.data()[1] < 1e-6 && (map.data()[2] - 0.5).abs() < 1e-5 && map.data()[3] == 1.0);
        let mut o = WebOptions::default();
        let plain = web_bytes(&img, &o).unwrap();
        o.hdr = 2.0;
        let hdr = web_bytes(&img, &o).unwrap();
        assert!(hdr.len() > plain.len() && web_shown(img.clone(), &hdr, &o).unwrap().data() == web_shown(img, &plain, &o).unwrap().data());
        assert!(parse(&["a.png".into(), "-hdr=2".into()]).is_err());
        assert_eq!(parse(&["a".into(), "-hdr".into()]).unwrap()["hdr"], 2.0);
    }

    #[test]
    fn a_linear_image_is_stretched_as_on_the_screen() {
        let mut img = frame(64, 64, 3);
        for (i, v) in img.data_mut().iter_mut().enumerate() {
            *v = 0.01 + 0.002 * ((i * 7919) % 101) as f32 / 101.0;
        }
        let dark = web_picture(&img, &WebOptions::default(), None).unwrap();
        let shown = web_picture(&img, &WebOptions { stretch: true, ..WebOptions::default() }, None).unwrap();
        let mean = |i: &Image| i.data().iter().sum::<f32>() / i.data().len() as f32;
        assert!(mean(&dark) < 0.02 && mean(&shown) > 0.15, "{} {}", mean(&dark), mean(&shown));
    }
}
