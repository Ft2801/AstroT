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

/// One view of the path: the point of the source at the centre of the frame, and the number of
/// source pixels every output pixel spans.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x: f64,
    pub y: f64,
    /// Source pixels per output pixel: 1 shows the source at its own scale, 4 shows a quarter of
    /// it at four times the size.
    pub zoom: f64,
}

impl View {
    fn mix(self, other: View, t: f64) -> View {
        let eased = 0.5 - 0.5 * (std::f64::consts::PI * t.clamp(0.0, 1.0)).cos();
        View {
            x: self.x + (other.x - self.x) * eased,
            y: self.y + (other.y - self.y) * eased,
            // The magnification interpolates geometrically: the camera zooms at a constant rate.
            zoom: self.zoom * (other.zoom / self.zoom).powf(eased),
        }
    }
}

/// Bilinear sample of one plane, clamped at the borders.
fn sample(plane: &[f32], w: usize, h: usize, x: f64, y: f64) -> f32 {
    let x = x.clamp(0.0, w as f64 - 1.0);
    let y = y.clamp(0.0, h as f64 - 1.0);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
    let top = plane[y0 * w + x0] * (1.0 - tx) + plane[y0 * w + x1] * tx;
    let bottom = plane[y1 * w + x0] * (1.0 - tx) + plane[y1 * w + x1] * tx;
    top * (1.0 - ty) + bottom * ty
}

/// One frame of the path: the source seen from a view.
pub fn render(source: &Image, view: View, width: usize, height: usize) -> Result<Image> {
    if width == 0 || height == 0 {
        return Err(Error::param("flythrough", "the frames must have a size"));
    }
    if !(view.zoom.is_finite() && view.zoom > 0.0) {
        return Err(Error::param("zoom", "the magnification of a view is positive"));
    }
    let (sw, sh, c) = (source.width(), source.height(), source.channels());
    let mut data = vec![0.0f32; width * height * c];
    for channel in 0..c {
        let plane = source
            .plane(channel)
            .ok_or_else(|| Error::Internal { op: "flythrough".into(), message: format!("channel {channel} is missing") })?;
        crate::parx::simd(|| {
            for row in 0..height {
                for column in 0..width {
                    let x = view.x + (column as f64 - width as f64 / 2.0) * view.zoom;
                    let y = view.y + (row as f64 - height as f64 / 2.0) * view.zoom;
                    data[channel * width * height + row * width + column] = sample(plane, sw, sh, x, y);
                }
            }
        });
    }
    Image::from_planar(width, height, c, data)
}

fn parse(args: &[String]) -> Result<Value> {
    let number = |key: &str| -> Result<Option<f64>> { words::opt(args, key).map(|v| words::num(v, key)).transpose() };
    let from = (number("fromx")?, number("fromy")?, number("fromzoom")?);
    let to = (number("tox")?, number("toy")?, number("tozoom")?);
    let frames = number("frames")?.unwrap_or(60.0);
    if frames < 2.0 {
        return Err(Error::param("frames", "a path needs at least two frames"));
    }
    let size = number("size")?.unwrap_or(0.0);
    Ok(json!({
        "fromx": from.0,
        "fromy": from.1,
        "fromzoom": from.2,
        "tox": to.0,
        "toy": to.1,
        "tozoom": to.2,
        "frames": frames as usize,
        "size": size as usize,
        "prefix": words::opt(args, "prefix").unwrap_or("flythrough"),
        "out": words::opt(args, "out").unwrap_or("flythrough"),
    }))
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let source = e.image()?.clone();
    let (w, h) = (source.width(), source.height());
    let field = |key: &str, fallback: f64| p.get(key).and_then(Value::as_f64).unwrap_or(fallback);
    let from = View { x: field("fromx", w as f64 / 2.0), y: field("fromy", h as f64 / 2.0), zoom: field("fromzoom", 1.0) };
    let to = View { x: field("tox", w as f64 / 2.0), y: field("toy", h as f64 / 2.0), zoom: field("tozoom", 1.0) };
    let frames = p.get("frames").and_then(Value::as_u64).unwrap_or(60).max(2) as usize;
    // A size of zero keeps the size of the source.
    let size = p.get("size").and_then(Value::as_u64).unwrap_or(0) as usize;
    let (width, height) = if size == 0 { (w, h) } else { (size, size) };
    let prefix = p.get("prefix").and_then(Value::as_str).unwrap_or("flythrough");
    let dir = e.resolve(p.get("out").and_then(Value::as_str).unwrap_or("flythrough"));
    std::fs::create_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
    let mut names = Vec::with_capacity(frames);
    for index in 0..frames {
        let t = index as f64 / (frames - 1) as f64;
        let view = from.mix(to, t);
        let frame = render(&source, view, width, height)?;
        let name = format!("{prefix}_{index:04}.fit");
        let path = dir.join(&name);
        astrot_io::save(&path, &frame, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })?;
        names.push(name);
    }
    // The sequence file lists the frames in the order they play: the name of the frames is the
    // prefix and a four digit number from zero, which is what `image_path` rebuilds.
    let mut sequence = astrot_seq::seqfile::Sequence::new_regular(&dir, format!("{prefix}_"), 0, frames as i32, 4);
    sequence.rx = width;
    sequence.ry = height;
    sequence.nb_layers = source.channels() as i32;
    sequence.write()?;
    let sequence_path = sequence.seq_path();
    let mut outcome = Outcome::msg(format!(
        "flythrough: {frames} frames of {width}x{height} written to {} with {}",
        dir.display(),
        sequence_path.file_name().and_then(|n| n.to_str()).unwrap_or("the sequence")
    ));
    outcome.data = Some(json!({
        "frames": frames,
        "width": width,
        "height": height,
        "folder": dir.display().to_string(),
        "sequence": sequence_path.display().to_string(),
        "files": names,
    }));
    Ok(outcome)
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "fromx",
            label: "Start X",
            kind: ParamKind::Float { min: 0.0, max: 100_000.0, default: 0.0, step: 1.0, decimals: 2 },
            tooltip: "Column of the source at the centre of the first frame",
        },
        Param {
            key: "fromy",
            label: "Start Y",
            kind: ParamKind::Float { min: 0.0, max: 100_000.0, default: 0.0, step: 1.0, decimals: 2 },
            tooltip: "Row of the source at the centre of the first frame",
        },
        Param {
            key: "fromzoom",
            label: "Start zoom",
            kind: ParamKind::Float { min: 0.05, max: 64.0, default: 4.0, step: 0.05, decimals: 3 },
            tooltip: "Source pixels per output pixel at the start: above one magnifies",
        },
        Param {
            key: "tox",
            label: "End X",
            kind: ParamKind::Float { min: 0.0, max: 100_000.0, default: 0.0, step: 1.0, decimals: 2 },
            tooltip: "Column of the source at the centre of the last frame",
        },
        Param {
            key: "toy",
            label: "End Y",
            kind: ParamKind::Float { min: 0.0, max: 100_000.0, default: 0.0, step: 1.0, decimals: 2 },
            tooltip: "Row of the source at the centre of the last frame",
        },
        Param {
            key: "tozoom",
            label: "End zoom",
            kind: ParamKind::Float { min: 0.05, max: 64.0, default: 1.0, step: 0.05, decimals: 3 },
            tooltip: "Source pixels per output pixel at the end",
        },
        Param {
            key: "frames",
            label: "Frames",
            kind: ParamKind::Int { min: 2, max: 2000, default: 60 },
            tooltip: "How many frames the path renders",
        },
        Param {
            key: "size",
            label: "Frame size (px)",
            kind: ParamKind::Int { min: 0, max: 8192, default: 0 },
            tooltip: "Side of the square output frames; 0 keeps the size of the source",
        },
        Param {
            key: "prefix",
            label: "File prefix",
            kind: ParamKind::Text { default: "flythrough", multiline: false },
            tooltip: "Start of the name of every frame",
        },
        Param {
            key: "out",
            label: "Output folder",
            kind: ParamKind::Path { optional: false },
            tooltip: "Where the frames and the sequence are written",
        },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "flythrough",
        aliases: &[],
        usage: "flythrough [-fromx=] [-fromy=] [-fromzoom=4] [-tox=] [-toy=] [-tozoom=1] [-frames=60] [-size=0] [-prefix=name] [-out=folder]",
        summary: "Render a camera path across the frame into a numbered sequence",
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

    /// A frame whose value is the column it sits in, so a view can be checked from the picture.
    fn ramp() -> Image {
        let mut img = Image::filled(64, 64, 1, 0.0).unwrap();
        for y in 0..64 {
            for x in 0..64 {
                let _ = img.set(x, y, 0, x as f32 / 63.0);
            }
        }
        img
    }

    #[test]
    fn a_view_puts_the_point_it_names_at_the_centre() {
        let source = ramp();
        let frame = render(&source, View { x: 20.0, y: 32.0, zoom: 1.0 }, 64, 64).expect("the frame renders");
        // The centre of the output is the sample at column 20 of the source.
        let centre = frame.get(32, 32, 0).unwrap();
        assert!((centre - 20.0 / 63.0).abs() < 1e-6, "{centre}");
        // At a zoom of two the output spans more than the source, so both edges clamp to its
        // border columns.
        let zoomed = render(&source, View { x: 20.0, y: 32.0, zoom: 2.0 }, 64, 64).expect("the frame renders");
        assert!(zoomed.get(0, 32, 0).unwrap() < 0.02, "{}", zoomed.get(0, 32, 0).unwrap());
        assert!(zoomed.get(63, 32, 0).unwrap() > 0.98, "{}", zoomed.get(63, 32, 0).unwrap());
        // At half the scale the output spans exactly half of the source: 32 columns.
        let wide = render(&source, View { x: 20.0, y: 32.0, zoom: 0.5 }, 64, 64).expect("the frame renders");
        let span = (wide.get(63, 32, 0).unwrap() - wide.get(0, 32, 0).unwrap()) * 63.0;
        assert!((span - 31.5).abs() < 1.0, "{span}");
    }

    #[test]
    fn the_path_is_eased_and_the_frames_land_where_they_were_asked_to() {
        let start = View { x: 10.0, y: 10.0, zoom: 4.0 };
        let end = View { x: 50.0, y: 40.0, zoom: 1.0 };
        let first = start.mix(end, 0.0);
        let last = start.mix(end, 1.0);
        assert!((first.x - start.x).abs() < 1e-12 && (first.zoom - start.zoom).abs() < 1e-12);
        assert!((last.x - end.x).abs() < 1e-9 && (last.zoom - end.zoom).abs() < 1e-9);
        // Halfway the camera is halfway, and the magnification is the geometric mean.
        let middle = start.mix(end, 0.5);
        assert!((middle.x - 30.0).abs() < 1e-9, "{}", middle.x);
        assert!((middle.zoom - 2.0).abs() < 1e-9, "{}", middle.zoom);
        // The easing leaves slowly: a tenth of the way is less than a tenth of the distance.
        let early = start.mix(end, 0.1);
        assert!(early.x - start.x < 0.1 * (end.x - start.x), "{}", early.x);
    }

    #[test]
    fn a_path_becomes_a_sequence_of_frames() {
        let dir = std::env::temp_dir().join(format!("astrot_flythrough_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(ramp());
        let out = e
            .exec_line(&format!(
                "flythrough -fromx=10 -fromy=32 -fromzoom=2 -tox=50 -toy=32 -tozoom=1 -frames=8 -size=32 -prefix=fly -out={}",
                dir.display()
            ))
            .expect("the path renders");
        let data = out.data.expect("a result");
        assert_eq!(data["frames"], json!(8));
        let files = data["files"].as_array().unwrap();
        assert_eq!(files.len(), 8);
        for index in 0..8 {
            let path = dir.join(format!("fly_{index:04}.fit"));
            assert!(path.is_file(), "{}", path.display());
            let frame = astrot_io::load(&path).expect("the frame");
            assert_eq!((frame.width(), frame.height()), (32, 32));
        }
        // The first frame is centred on column 10, the last on column 50.
        let first = astrot_io::load(dir.join("fly_0000.fit")).expect("the first frame");
        let last = astrot_io::load(dir.join("fly_0007.fit")).expect("the last frame");
        assert!((first.get(16, 16, 0).unwrap() - 10.0 / 63.0).abs() < 1e-3, "{}", first.get(16, 16, 0).unwrap());
        assert!((last.get(16, 16, 0).unwrap() - 50.0 / 63.0).abs() < 1e-3, "{}", last.get(16, 16, 0).unwrap());
        // The sequence lists every frame; its name carries the underscore of the frames.
        let sequence = astrot_seq::seqfile::Sequence::read(dir.join("fly_.seq")).expect("the sequence");
        assert_eq!(sequence.number, 8);
        assert_eq!(
            sequence.image_path(0).map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
            Some("fly_0000.fit".to_string())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_path_is_checked() {
        let mut e = Engine::new();
        e.image = Some(ramp());
        assert!(e.exec_line("flythrough -frames=1").is_err());
        assert!(e.exec_line("flythrough -fromzoom=0").is_err());
    }
}
