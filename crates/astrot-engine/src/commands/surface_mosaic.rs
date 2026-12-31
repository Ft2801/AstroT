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

//! `surface_mosaic`: the panels of the Moon or of the Sun joined from the details of the surface,
//! without a plate solution. The mosaic becomes the loaded image, or a file with `-out=`.

use std::path::Path;

use astrot_core::{Error, Image, Result, SampleFormat, live};
use astrot_ops::surface::{SurfaceOptions, align, compose};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const NAME: &str = "surface_mosaic";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Params {
    files: Vec<String>,
    #[serde(default)]
    out: String,
    /// The number of the reference in the list, from 1; 0 chooses it.
    #[serde(default)]
    reference: usize,
    #[serde(default = "trim")]
    trim: usize,
    #[serde(default = "blend")]
    blend: usize,
    #[serde(default = "yes")]
    light: bool,
    #[serde(default = "yes")]
    local: bool,
    #[serde(default)]
    crop: bool,
    /// The depth of the file: 16, 32 or 0 for that of the settings.
    #[serde(default)]
    bits: u8,
}

fn yes() -> bool {
    true
}

fn trim() -> usize {
    SurfaceOptions::default().trim
}

fn blend() -> usize {
    SurfaceOptions::default().blend
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = Params {
        files: Vec::new(),
        out: String::new(),
        reference: 0,
        trim: trim(),
        blend: blend(),
        light: true,
        local: true,
        crop: false,
        bits: 0,
    };
    let number = |v: &str, name: &str, top: u64| -> Result<usize> {
        let n = words::uint(v, name)?;
        if n > top { Err(Error::param(name, format!("{n} is above {top}"))) } else { Ok(n as usize) }
    };
    for a in args {
        let (key, value) = a.split_once('=').unwrap_or((a, ""));
        match key {
            "-out" => p.out = value.into(),
            "-reference" => p.reference = number(value, "reference", 60000)?,
            "-trim" => p.trim = number(value, "trim", 2000)?,
            "-blend" => p.blend = number(value, "blend", 1024)?,
            "-bits" if ["16", "32"].contains(&value) => p.bits = if value == "16" { 16 } else { 32 },
            "-nolight" => p.light = false,
            "-nolocal" => p.local = false,
            "-crop" => p.crop = true,
            _ if a.starts_with('-') => return Err(Error::param(NAME, format!("unknown parameter {a}, aborting."))),
            _ => p.files.push(a.clone()),
        }
    }
    if p.files.len() < 2 {
        return Err(Error::param(NAME, "at least two panels are required"));
    }
    ser(&p)
}

/// A panel as the mosaic takes it: every file with its rows in the same order.
pub fn surface_panel(path: &Path) -> Result<Image> {
    let mut img = astrot_io::load_plan(path)
        .map_err(|e| Error::param(NAME, format!("could not load {}: {e}", astrot_core::paths::native(path).display())))?;
    upright(&mut img);
    Ok(img)
}

/// Turns the rows of a picture stored from the top into those of a FITS frame.
pub fn upright(img: &mut Image) {
    if img.meta.display_top_down {
        astrot_io::flip_rows(img);
        img.meta.display_top_down = false;
    }
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let total = p.files.len();
    if total < 2 {
        return Err(Error::param(NAME, "at least two panels are required"));
    }
    if p.reference > total {
        return Err(Error::param("reference", format!("there are {total} panels")));
    }
    let mut messages = Vec::new();
    let mut panels = Vec::with_capacity(total);
    let mut names = Vec::with_capacity(total);
    let paths: Vec<_> = p.files.iter().map(|file| e.resolve(&super::io::expand_home(file))).collect();
    live::progress("Reading the panels", 0.0);
    let read = crate::parx::tasks(&paths, |path| surface_panel(path));
    astrot_core::stop::point();
    for ((file, path), panel) in p.files.iter().zip(&paths).zip(read) {
        panels.push(panel?);
        names.push(path.file_name().map_or_else(|| file.clone(), |n| n.to_string_lossy().into_owned()));
    }
    let o = SurfaceOptions {
        reference: p.reference.checked_sub(1),
        trim: p.trim,
        blend: p.blend,
        light: p.light,
        local: p.local,
        crop: p.crop,
    };
    let layout = align(&panels, &o, &|f| live::progress("Aligning the panels", 0.1 + 0.5 * f))?;
    for (i, (name, place)) in names.iter().zip(&layout.panels).enumerate() {
        messages.push(match place {
            Some(_) if i == layout.reference => format!("{name}: reference"),
            Some(m) => {
                let light = m.light.iter().map(|l| format!("{:.3}", l.0)).collect::<Vec<_>>().join(" ");
                format!(
                    "{name}: shift {:.1}, {:.1} px, rotation {:.2} degrees, scale {:.4}, light x {light}",
                    m.model.tx,
                    m.model.ty,
                    m.model.angle(),
                    m.model.scale()
                )
            }
            None => format!("{name}: left out, it shares no details with the other panels"),
        });
    }
    messages.push(format!("Panels aligned on {} points, {:.2} px apart on average", layout.points, layout.error));
    live::flush(&mut messages);
    let mosaic = compose(&panels, &layout, &o, &|f| live::progress("Joining the panels", 0.6 + 0.35 * f))?;
    let mut image = mosaic.image;
    // the header of the reference, without a solution that holds for its frame only
    image.meta = panels[layout.reference].meta.clone();
    image.meta.cards.retain(|c| !super::wcs_mosaic::is_wcs_card(&c.key));
    image.meta.source_format = None;
    let placed = layout.panels.iter().flatten().count();
    image.meta.history.push(format!("Mosaic of {placed} panels aligned on the details of the surface"));
    drop(panels);
    if mosaic.dimmed < 0.999 {
        messages.push(format!("Mosaic dimmed by {:.3}: its lights would be above white", mosaic.dimmed));
    }
    let size = format!("{} x {} pixels", image.width(), image.height());
    let left: Vec<&String> = names.iter().zip(&layout.panels).filter(|p| p.1.is_none()).map(|p| p.0).collect();
    let data = json!({ "placed": placed, "left_out": left, "points": layout.points, "error": layout.error });
    if p.out.trim().is_empty() {
        messages.push(format!("Mosaic of {placed} panels: {size}"));
        e.image = Some(image);
    } else {
        live::progress("Saving the mosaic", 0.96);
        let path = e.resolve(&super::io::expand_home(p.out.trim()));
        let path = if path.extension().is_none() { path.with_extension("fit") } else { path };
        let sample = match p.bits {
            16 => SampleFormat::U16,
            32 => SampleFormat::F32,
            _ => e.save_format,
        };
        astrot_io::save_as_shown(&path, &image, &astrot_io::SaveOptions { sample, ..Default::default() })?;
        messages.push(format!("Mosaic of {placed} panels: {size}, saved in {}", astrot_core::paths::native(&path).display()));
    }
    live::progress("Mosaic", 1.0);
    Ok(Outcome { messages, data: Some(data) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: NAME,
        aliases: &["surfacemosaic", "moon_mosaic", "sun_mosaic"],
        usage: "surface_mosaic file1 file2 [...] [-out=file] [-bits=16|32] [-reference=0] [-trim=10] [-blend=64] [-nolight] [-nolocal] [-crop]",
        summary: "Join panels of the Moon or of the Sun from the details of the surface, without a plate solution",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn the_words_become_options() {
        let line = "a.fit b.png -reference=2 -trim=0 -blend=128 -nolight -crop";
        let v = parse(&line.split(' ').map(String::from).collect::<Vec<_>>()).unwrap();
        let p: Params = de(&v).unwrap();
        assert_eq!((p.files.len(), p.reference, p.trim, p.blend), (2, 2, 0, 128));
        assert!(!p.light && p.local && p.crop);
        assert!(parse(&["a.fit".into()]).is_err());
        assert!(parse(&["a.fit".into(), "b.fit".into(), "-turn=1".into()]).is_err());
    }

    /// Two panels, one a FITS frame and the other a picture stored from the top.
    #[test]
    fn a_frame_and_a_picture_are_joined_the_same_way_up() {
        let dir = std::env::temp_dir().join(format!("astrot surface {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (420usize, 260usize);
        let mut seed = 5u32;
        let mut rough = vec![0f32; w * h];
        for v in &mut rough {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *v = (seed >> 8) as f32 / (1u32 << 24) as f32;
        }
        let mut soft = vec![0f32; w * h];
        astrot_cv::smooth::gaussian_blur_32f(&rough, &mut soft, w, h, 3.0);
        let scene: Vec<f32> = soft.iter().map(|v| ((v - 0.5) * 4.0 + 0.5).clamp(0.0, 1.0)).collect();
        let cut = |x0: usize| {
            let px = (0..260 * h).map(|i| scene[i / 260 * w + x0 + i % 260]).collect();
            Image::from_planar(260, h, 1, px).unwrap()
        };
        let deep = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
        astrot_io::save_as_shown(dir.join("a.fit"), &cut(0), &deep).unwrap();
        astrot_io::save_as_shown(dir.join("b.png"), &cut(160), &deep).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("surface_mosaic a.fit b.png -reference=1 -trim=0").unwrap();
        assert!(out.messages.iter().any(|m| m.starts_with("Mosaic of 2 panels")), "{:?}", out.messages);
        let got = e.image().unwrap();
        assert!(got.width().abs_diff(w) <= 1 && got.height().abs_diff(h) <= 1, "{} x {}", got.width(), got.height());
        let off = (0..h - 2).flat_map(|y| (0..w - 2).map(move |x| (x, y)));
        let worst = off.map(|(x, y)| (got.data()[y * got.width() + x] - scene[y * w + x]).abs()).fold(0f32, f32::max);
        assert!(worst < 0.06, "{worst}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
