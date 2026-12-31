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

//! The Perfect Palette Picker (`PerfectPalettePicker` of the reference suite; the window is the
//! one of the reference): the narrowband frames, or one or two colour frames standing for them, painted
//! with one of the palettes.
//!
//! As the reference runs it: every input is read top down (its loader turns a frame stored
//! bottom up over), stretched when "Linear input" is on (the Auto Stretch, on every channel by
//! itself), the colour frames are synthesised
//! (`_ppp_synth`: red is hydrogen or sulphur, the mean of green and blue oxygen, half and half
//! with a narrowband frame of the same line), the channels are scaled by the balancing factors
//! (`_ppp_balance_compose`), mapped through the palette, divided by their maximum and clipped.

use astrot_core::{Error, Image, Result};
use astrot_ops::palette::{Channel, Channels, canonical_palette, render_palette, render_palette_balanced};
use astrot_stretch::auto::{AutoStretchParams, MEDIAN_RANGE};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const USAGE: &str = "perfectpalette [-ha=file] [-oiii=file] [-sii=file] [-osc1=file] [-osc2=file] [-palette=SHO|HOO|...] \
[-hafactor=1] [-oiiifactor=1] [-siifactor=1] [-nostretch] [-target=0.25] [-out=file]";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PaletteParams {
    #[serde(default)]
    ha: Option<String>,
    #[serde(default)]
    oiii: Option<String>,
    #[serde(default)]
    sii: Option<String>,
    #[serde(default)]
    osc1: Option<String>,
    #[serde(default)]
    osc2: Option<String>,
    #[serde(default = "sho")]
    palette: String,
    #[serde(default = "one")]
    hafactor: f64,
    #[serde(default = "one")]
    oiiifactor: f64,
    #[serde(default = "one")]
    siifactor: f64,
    /// "Linear input (stretch before build)", on by default.
    #[serde(default = "yes")]
    stretch: bool,
    /// The target median of that stretch.
    #[serde(default = "quarter")]
    target: f64,
    #[serde(default)]
    out: String,
}

fn sho() -> String {
    "SHO".into()
}
const fn one() -> f64 {
    1.0
}
const fn yes() -> bool {
    true
}
const fn quarter() -> f64 {
    0.25
}

fn parse_palette(args: &[String]) -> Result<Value> {
    let mut p = PaletteParams {
        ha: None,
        oiii: None,
        sii: None,
        osc1: None,
        osc2: None,
        palette: sho(),
        hafactor: 1.0,
        oiiifactor: 1.0,
        siifactor: 1.0,
        stretch: true,
        target: 0.25,
        out: String::new(),
    };
    for a in args {
        let (key, value) = match a.strip_prefix('-').map(|s| s.split_once('=').unwrap_or((s, ""))) {
            Some(kv) => kv,
            None => return Err(words::usage_err(USAGE)),
        };
        let file = || (!value.trim().is_empty()).then(|| value.to_string());
        match key {
            "ha" => p.ha = file(),
            "oiii" => p.oiii = file(),
            "sii" => p.sii = file(),
            "osc1" => p.osc1 = file(),
            "osc2" => p.osc2 = file(),
            // `-name=` is the word of the scripts written before the tools were one
            "palette" | "name" => p.palette = value.to_string(),
            "hafactor" => p.hafactor = words::num(value, "hafactor")?,
            "oiiifactor" => p.oiiifactor = words::num(value, "oiiifactor")?,
            "siifactor" => p.siifactor = words::num(value, "siifactor")?,
            "stretch" if value.is_empty() => p.stretch = true,
            "nostretch" if value.is_empty() => p.stretch = false,
            "target" => p.target = words::num(value, "target")?,
            "out" => p.out = value.to_string(),
            _ => return Err(Error::param("perfectpalette", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if canonical_palette(&p.palette).is_none() {
        return Err(Error::param("perfectpalette", format!("unknown palette {}", p.palette)));
    }
    let (low, high) = MEDIAN_RANGE;
    if !(f64::from(low)..=f64::from(high)).contains(&p.target) {
        return Err(Error::param("target", format!("the target median runs from {low} to {high}")));
    }
    ser(&p)
}

/// A frame of the window or the line, top down as the reference reads it.
fn read_top_down(e: &Engine, path: &str) -> Result<Image> {
    let mut p = e.resolve(path);
    if !p.is_file() {
        p = e.resolve(&format!("{path}.{}", e.fits_ext));
    }
    let mut img = astrot_io::load(&p).map_err(|err| Error::param("perfectpalette", format!("{path}: {err}")))?;
    if !img.meta.display_top_down {
        astrot_ops::mirror_x(&mut img);
        img.meta.display_top_down = true;
    }
    Ok(img)
}

fn plane(img: &Image, c: usize) -> Vec<f32> {
    img.plane(c.min(img.channels().saturating_sub(1))).map(<[f32]>::to_vec).unwrap_or_default()
}

/// The Auto Stretch of a frame: every channel of a colour one is a frame of its own, with its
/// background at `target`.
fn stretch_input(img: &Image, target: f64) -> Result<Vec<Vec<f32>>> {
    let params = AutoStretchParams { median: target as f32, ..Default::default() };
    let count = if img.channels() >= 3 { 3 } else { 1 };
    (0..count)
        .map(|c| {
            let mut one = Image::from_planar(img.width(), img.height(), 1, plane(img, c))?;
            astrot_stretch::auto::apply(&mut one, &params)?;
            Ok(one.data().to_vec())
        })
        .collect()
}

/// `0.5 * a + 0.5 * b` of two float32 arrays.
fn half_and_half(a: Vec<f32>, b: &[f32]) -> Vec<f32> {
    crate::parx::collect_range(a.len(), |i| 0.5 * a[i] + 0.5 * b[i])
}

fn exec_palette(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PaletteParams = de(v)?;
    let Some(name) = canonical_palette(&p.palette) else {
        return Err(Error::param("perfectpalette", format!("unknown palette {}", p.palette)));
    };
    let given = |f: &Option<String>| f.as_deref().filter(|s| !s.trim().is_empty()).map(str::to_string);
    let files = [given(&p.ha), given(&p.oiii), given(&p.sii), given(&p.osc1), given(&p.osc2)];
    let narrow = files[..3].iter().filter(|f| f.is_some()).count();
    let colour = files[3..].iter().filter(|f| f.is_some()).count();
    if colour == 0 && narrow < 2 {
        return Err(Error::param("perfectpalette", "Load any two of Ha / OIII / SII, or one OSC image."));
    }
    let read = |f: &Option<String>| f.as_deref().map(|path| read_top_down(e, path)).transpose();
    let frames = crate::parx::tasks(&files, read).into_iter().collect::<Result<Vec<Option<Image>>>>()?;
    let sizes: Vec<(usize, usize)> = frames.iter().flatten().map(|i| (i.width(), i.height())).collect();
    let (w, h) = sizes[0];
    if sizes.iter().any(|s| *s != (w, h)) {
        return Err(Error::param("perfectpalette", "The loaded channels have different image dimensions, aborting."));
    }
    for (i, f) in frames.iter().enumerate().skip(3) {
        if f.as_ref().is_some_and(|img| img.channels() < 3) {
            return Err(Error::param("perfectpalette", format!("the OSC frame {} has no colour", files[i].as_deref().unwrap_or_default())));
        }
    }
    // `_picked_inputs`: the stretched copies when "Linear input" is on
    let inputs = frames
        .iter()
        .map(|f| {
            f.as_ref()
                .map(|img| if p.stretch { stretch_input(img, p.target) } else { Ok((0..img.channels()).map(|c| plane(img, c)).collect()) })
                .transpose()
        })
        .collect::<Result<Vec<Option<Vec<Vec<f32>>>>>>()?;
    let mono = |i: usize| inputs[i].as_ref().map(|planes| planes[0].clone());
    let (mut ha, mut oo, mut si) = (mono(0), mono(1), mono(2));
    // `_ppp_synth`
    for (k, slot) in [(3usize, 0usize), (4, 2)] {
        let Some(planes) = inputs[k].as_ref() else { continue };
        let red = planes[0].clone();
        let (g, b) = (&planes[1], &planes[2]);
        let gb = crate::parx::collect_range(g.len(), |i| (g[i] + b[i]) / 2.0);
        let line = if slot == 0 { &mut ha } else { &mut si };
        *line = Some(match line.take() {
            Some(prev) => half_and_half(prev, &red),
            None => red,
        });
        oo = Some(match oo.take() {
            Some(prev) => half_and_half(prev, &gb),
            None => gb,
        });
    }
    // `_ppp_scaled`: the balancing factors, Python floats on float32 arrays
    let scale = |v: Option<Vec<f32>>, f: f64| v.map(|v| if f == 1.0 { v } else { crate::parx::map_collect(&v[..], |x| x * f as f32) });
    let (ha, oo, si) = (scale(ha, p.hafactor), scale(oo, p.oiiifactor), scale(si, p.siifactor));
    let ch = Channels {
        ha: ha.as_deref().map(|d| Channel { data: d }),
        oiii: oo.as_deref().map(|d| Channel { data: d }),
        sii: si.as_deref().map(|d| Channel { data: d }),
    };
    // the image of the gallery click, or the one of the balancing dialog once a factor moved
    let balanced = [p.hafactor, p.oiiifactor, p.siifactor].iter().any(|f| *f != 1.0);
    let planes = if balanced { render_palette_balanced(name, &ch) } else { render_palette(name, &ch) }
        .ok_or_else(|| Error::param("perfectpalette", format!("Could not build palette {name}.")))?;
    let mut out = Image::from_planar(w, h, 3, crate::parx::concat(&planes))?;
    // the header of the current image, or of the first frame; rows stored as it stores them
    let template = e.image().ok().map(|img| img.meta.clone()).or_else(|| frames.iter().flatten().next().map(|img| img.meta.clone()));
    out.meta.display_top_down = true;
    if let Some(mut meta) = template {
        let bottom_up = !meta.display_top_down;
        if bottom_up {
            astrot_ops::mirror_x(&mut out);
        }
        meta.display_top_down = !bottom_up;
        out.meta = meta;
    }
    let stretch_note = if p.stretch { format!(", inputs stretched to {:.2}", p.target) } else { String::new() };
    if !p.out.trim().is_empty() {
        let path = if std::path::Path::new(&p.out).extension().is_some() {
            e.resolve(&p.out)
        } else {
            e.resolve(&format!("{}.{}", p.out, e.fits_ext))
        };
        astrot_io::save_as_shown(&path, &out, &astrot_io::SaveOptions { sample: e.save_format, ..Default::default() })?;
        return Ok(Outcome {
            messages: vec![format!("Palette {name} written to {}{stretch_note}", path.display())],
            data: Some(json!({ "palette": name, "path": path.display().to_string() })),
        });
    }
    e.image = Some(out);
    Ok(Outcome {
        messages: vec![format!(
            "Perfect Palette {name}{stretch_note} (Ha x{:.2}, OIII x{:.2}, SII x{:.2})",
            p.hafactor, p.oiiifactor, p.siifactor
        )],
        data: Some(json!({ "palette": name, "width": w, "height": h })),
    })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "perfectpalette",
        // the four pickers of the suites are this one
        aliases: &["palette_pick", "perfect_palette", "ppp"],
        usage: USAGE,
        summary: "Perfect Palette Picker: paint Ha/OIII/SII or OSC frames with one of the palettes, stretched and balanced",
        origins: &[Origin::Toolkit, Origin::Application],
        needs_image: false,
        records_history: true,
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
