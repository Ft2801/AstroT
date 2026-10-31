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
use astrot_ops::palette::{Channel, Channels, canonical_palette, is_palette, render_palette};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PaletteParams {
    name: String,
    ha: String,
    oiii: String,
    sii: String,
    osc1: String,
    osc2: String,
    out: String,
}

fn parse_palette(args: &[String]) -> Result<Value> {
    let allowed = ["name", "ha", "oiii", "sii", "osc1", "osc2", "out"];
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !allowed.contains(&key) {
                return Err(Error::param("palette_pick", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    let p = PaletteParams {
        name: words::opt(args, "name").unwrap_or_default().to_string(),
        ha: words::opt(args, "ha").unwrap_or_default().to_string(),
        oiii: words::opt(args, "oiii").unwrap_or_default().to_string(),
        sii: words::opt(args, "sii").unwrap_or_default().to_string(),
        osc1: words::opt(args, "osc1").unwrap_or_default().to_string(),
        osc2: words::opt(args, "osc2").unwrap_or_default().to_string(),
        out: words::opt(args, "out").unwrap_or_default().to_string(),
    };
    if p.name.trim().is_empty() {
        return Err(Error::param("palette_pick", "a palette name is required, -name=SHO"));
    }
    if !is_palette(&p.name) {
        return Err(Error::param(
            "palette_pick",
            format!("unknown palette {}, the gallery has {}", p.name, astrot_ops::palette::PALETTES.join(", ")),
        ));
    }
    ser(&p)
}

/// One frame read from a file as a single plane: the first one of a colour frame.
fn read_plane(e: &Engine, path: &str, n: usize) -> Result<Vec<f32>> {
    let mut p = e.resolve(path);
    if !p.is_file() {
        p = e.resolve(&format!("{path}.{}", e.fits_ext));
    }
    let img = astrot_io::load(&p)?;
    if img.width() * img.height() != n {
        return Err(Error::param(
            "palette_pick",
            format!("the frame {} is {}x{}, the others are {} samples, aborting.", path, img.width(), img.height(), n),
        ));
    }
    Ok(img.plane(0).map(|p| p.to_vec()).unwrap_or_default())
}

fn read_rgb(e: &Engine, path: &str, n: usize) -> Result<(Vec<f32>, Vec<f32>)> {
    let mut p = e.resolve(path);
    if !p.is_file() {
        p = e.resolve(&format!("{path}.{}", e.fits_ext));
    }
    let img = astrot_io::load(&p)?;
    if img.width() * img.height() != n {
        return Err(Error::param(
            "palette_pick",
            format!("the frame {path} is {}x{}, the others are {n} samples, aborting.", img.width(), img.height()),
        ));
    }
    if img.channels() < 3 {
        return Err(Error::param("palette_pick", format!("the OSC frame {path} has no colour")));
    }
    let red = img.plane(0).map(|p| p.to_vec()).unwrap_or_default();
    let green = img.plane(1).map(|p| p.to_vec()).unwrap_or_default();
    let blue = img.plane(2).map(|p| p.to_vec()).unwrap_or_default();
    let gb: Vec<f32> = green.iter().zip(&blue).map(|(g, b)| 0.5 * (g + b)).collect();
    Ok((red, gb))
}

/// The half and half blend of two frames of the same channel, as the dialog does it.
fn blend(a: Vec<f32>, b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(x, y)| 0.5 * x + 0.5 * y).collect()
}

fn exec_palette(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PaletteParams = de(v)?;
    let Some(name) = canonical_palette(&p.name) else {
        return Err(Error::param("palette_pick", format!("unknown palette {}", p.name)));
    };
    let loaded = [&p.ha, &p.oiii, &p.sii].iter().filter(|s| !s.trim().is_empty()).count();
    let colour = usize::from(!p.osc1.trim().is_empty()) + usize::from(!p.osc2.trim().is_empty());
    if loaded + colour < 1 {
        return Err(Error::param("palette_pick", "load at least one frame"));
    }
    if colour == 0 && loaded < 2 {
        return Err(Error::param("palette_pick", "Load any two of Ha / OIII / SII, or one OSC image."));
    }
    // The frame count comes from the first frame given: every other one must match it.
    let mut sizes = Vec::new();
    for f in [&p.ha, &p.oiii, &p.sii, &p.osc1, &p.osc2] {
        if f.trim().is_empty() {
            continue;
        }
        let mut path = e.resolve(f);
        if !path.is_file() {
            path = e.resolve(&format!("{f}.{}", e.fits_ext));
        }
        let img = astrot_io::load(&path)?;
        sizes.push((img.width(), img.height()));
    }
    let Some(&(w, h)) = sizes.first() else {
        return Err(Error::param("palette_pick", "no frame given"));
    };
    if sizes.iter().any(|s| *s != (w, h)) {
        return Err(Error::param("palette_pick", "The loaded channels have different image dimensions, aborting."));
    }
    let n = w * h;
    let mut ha = if p.ha.trim().is_empty() { None } else { Some(read_plane(e, &p.ha, n)?) };
    let mut oo = if p.oiii.trim().is_empty() { None } else { Some(read_plane(e, &p.oiii, n)?) };
    let mut si = if p.sii.trim().is_empty() { None } else { Some(read_plane(e, &p.sii, n)?) };
    // The two colour frames are split in place of the narrow band ones, as the dialog does:
    // red is hydrogen and sulphur, the mean of green and blue is oxygen.
    if !p.osc1.trim().is_empty() {
        let (r1, gb1) = read_rgb(e, &p.osc1, n)?;
        ha = Some(match ha {
            Some(prev) => blend(prev, &r1),
            None => r1,
        });
        oo = Some(match oo {
            Some(prev) => blend(prev, &gb1),
            None => gb1,
        });
    }
    if !p.osc2.trim().is_empty() {
        let (r2, gb2) = read_rgb(e, &p.osc2, n)?;
        si = Some(match si {
            Some(prev) => blend(prev, &r2),
            None => r2,
        });
        oo = Some(match oo {
            Some(prev) => blend(prev, &gb2),
            None => gb2,
        });
    }
    let ch = Channels {
        ha: ha.as_deref().map(|d| Channel { data: d }),
        oiii: oo.as_deref().map(|d| Channel { data: d }),
        sii: si.as_deref().map(|d| Channel { data: d }),
    };
    let planes = render_palette(name, &ch).ok_or_else(|| Error::param("palette_pick", format!("Could not build palette {name}.")))?;
    let mut out = astrot_core::Image::filled(w, h, 3, 0.0)?;
    for (c, plane) in planes.iter().enumerate() {
        for (i, v) in plane.iter().enumerate() {
            let _ = out.set(i % w, i / w, c, *v);
        }
    }
    if !p.out.trim().is_empty() {
        let path = if std::path::Path::new(&p.out).extension().is_some() {
            e.resolve(&p.out)
        } else {
            e.resolve(&format!("{}.{}", p.out, e.fits_ext))
        };
        astrot_io::save(&path, &out, &astrot_io::SaveOptions { sample: e.save_format, ..Default::default() })?;
        return Ok(Outcome {
            messages: vec![format!("Palette {name} written to {}", path.display())],
            data: Some(json!({ "palette": name, "path": path.display().to_string() })),
        });
    }
    if let Ok(prev) = e.image() {
        let meta = prev.meta.clone();
        out.meta = meta;
    }
    e.image = Some(out);
    Ok(Outcome { messages: vec![format!("Preview generated: {name}")], data: Some(json!({ "palette": name, "width": w, "height": h })) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "palette_pick",
        aliases: &[],
        usage: "palette_pick -name=SHO [-ha=Ha.fit -oiii=OIII.fit] [-sii=SII.fit] [-osc1=a.fit] [-osc2=b.fit] [-out=result.fit]",
        summary: "Perfect palette picker: paint Ha/OIII/SII or OSC frames with one of the nineteen palettes",
        origins: &[Origin::Toolkit],
        needs_image: false,
        records_history: false,
        parse: parse_palette,
        exec: exec_palette,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("astrot_palette_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    fn write_ramp(d: &std::path::Path, name: &str, base: f32, channels: usize) -> String {
        let mut img = Image::filled(8, 6, channels, 0.0).expect("the frame");
        for y in 0..6 {
            for x in 0..8 {
                for c in 0..channels {
                    let _ = img.set(x, y, c, base + 0.01 * (x + y + c) as f32);
                }
            }
        }
        astrot_io::save(d.join(name), &img, &astrot_io::SaveOptions::default()).expect("the frame file");
        name.to_string()
    }

    #[test]
    fn two_frames_are_enough_and_one_is_not() {
        let d = dir("parse");
        let mut e = Engine::new();
        e.cwd = d.clone();
        let ha = write_ramp(&d, "ha.fit", 0.1, 1);
        assert!(e.exec_line(&format!("palette_pick -name=SHO -ha={ha}")).is_err());
        assert!(e.exec_line(&format!("palette_pick -name=SHO -ha={ha} -oiii={ha}")).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_unknown_palette_is_refused() {
        let d = dir("name");
        let mut e = Engine::new();
        e.cwd = d.clone();
        let err = e.exec_line("palette_pick -name=SuperSHO -ha=a.fit -oiii=b.fit").unwrap_err().to_string();
        assert!(err.contains("unknown palette"), "{err}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_result_replaces_the_frame_and_can_be_written() {
        let d = dir("run");
        let mut e = Engine::new();
        e.cwd = d.clone();
        let ha = write_ramp(&d, "ha.fit", 0.1, 1);
        let oiii = write_ramp(&d, "oiii.fit", 0.2, 1);
        let out = e.exec_line(&format!("palette_pick -name=HOO -ha={ha} -oiii={oiii} -out=shown.fit")).expect("the palette");
        assert!(out.messages[0].contains("HOO"), "{}", out.messages[0]);
        let img = astrot_io::load(d.join("shown.fit")).expect("the written frame");
        assert_eq!(img.channels(), 3);
        let mut mx = 0.0f32;
        for c in 0..3 {
            for v in img.plane(c).expect("a plane") {
                mx = mx.max(*v);
            }
        }
        assert!((mx - 1.0).abs() < 1e-6, "{mx}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_colour_frames_are_split_into_hydrogen_and_oxygen() {
        let d = dir("osc");
        let mut e = Engine::new();
        e.cwd = d.clone();
        let osc = write_ramp(&d, "osc.fit", 0.3, 3);
        e.exec_line(&format!("palette_pick -name=HOO -osc1={osc}")).expect("one colour frame is enough");
        let _ = std::fs::remove_dir_all(&d);
    }
}
