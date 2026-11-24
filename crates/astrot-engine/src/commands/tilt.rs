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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use astrot_stats::robust::trmean_from_sorted_data_f32;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::sequence::load_sequence;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// The share of the samples `compute_tilt_values` trims away on either side.
const TRIM: f32 = 0.25;

/// The six numbers of `compute_tilt_values`: the truncated mean of the full width at half
/// maximum of every star, of the four quadrants of the image, of its middle and of its
/// corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TiltValues {
    /// `m`: every star of the image.
    pub mean: f32,
    /// `m1` to `m4`: the stars of the four quadrants, bottom left, bottom right, top left and
    /// top right of the centre of the image.
    pub quadrants: [f32; 4],
    /// `mr1`: the stars nearer to the centre than a quarter of its distance to a corner.
    pub centre: f32,
    /// `mr2`: the stars farther than three quarters of it.
    pub corner: f32,
}

/// the engine `compute_tilt_values`: the four quadrants and the two rings of the image, each holding
/// at least one star, or nothing at all.
fn compute_tilt_values(rx: usize, ry: usize, stars: &[astrot_register::PsfStar]) -> Option<TiltValues> {
    let (cx, cy) = (rx as f32 / 2.0, ry as f32 / 2.0);
    let r = cx.hypot(cy);
    let (r1, r2) = (0.25 * r, 0.75 * r);
    let (r1sq, r2sq) = (r1 * r1, r2 * r2);
    let mut all = Vec::with_capacity(stars.len());
    let mut quadrants: [Vec<f32>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let (mut centre, mut corner) = (Vec::new(), Vec::new());
    for s in stars {
        let fwhm = (s.fwhmx as f32 + s.fwhmy as f32) * 0.5;
        all.push(fwhm);
        let (x, y) = (s.xpos as f32, s.ypos as f32);
        if x < cx && y < cy {
            quadrants[0].push(fwhm);
        } else if x > cx && y < cy {
            quadrants[1].push(fwhm);
        } else if x < cx && y > cy {
            quadrants[2].push(fwhm);
        } else if x > cx && y > cy {
            quadrants[3].push(fwhm);
        }
        let dsq = (x - cx) * (x - cx) + (y - cy) * (y - cy);
        if dsq < r1sq {
            centre.push(fwhm);
        } else if dsq > r2sq {
            corner.push(fwhm);
        }
    }
    // the engine asks every one of the six to hold a star: without it nothing is measured.
    let enough = !all.is_empty() && quadrants.iter().all(|q| !q.is_empty()) && !centre.is_empty() && !corner.is_empty();
    if !enough {
        return None;
    }
    let sorted = |v: &mut Vec<f32>| {
        crate::parx::sort_total(&mut v[..]);
        trmean_from_sorted_data_f32(TRIM, v)
    };
    let mean = sorted(&mut all);
    let quadrants = quadrants.map(|mut q| sorted(&mut q));
    let (centre, corner) = (sorted(&mut centre), sorted(&mut corner));
    Some(TiltValues { mean, quadrants, centre, corner })
}

/// The stars of one image as `draw_sensor_tilt` and `compute_tilt_to_image` ask the finder for
/// them, with the line `peaker` logs: the green layer of a colour image, the only one of a
/// monochrome one. The green pixels of an undebayered image are not interpolated here, the way
/// `findstar` interpolates them, because the engine does not do it either on this path.
fn find_stars(e: &Engine, img: &Image) -> Result<(Vec<astrot_register::PsfStar>, Vec<String>)> {
    let layer = if img.channels() > 1 { 1 } else { 0 };
    super::stars::peaker_stars(e, img, layer)
}

/// The line the engine logs, the one the tilt of the sensor and the aberration of the corners are
/// read on.
fn tilt_message(stars: i64, v: &TiltValues) -> String {
    let (best, worst) =
        (v.quadrants.iter().copied().fold(f32::INFINITY, f32::min), v.quadrants.iter().copied().fold(f32::NEG_INFINITY, f32::max));
    let reference = v.quadrants.iter().sum::<f32>() / 4.0;
    format!(
        "Stars: {}, Truncated mean[FWHM]: {:.2}, Sensor tilt[FWHM]: {:.2} ({:.0}%), Off-axis aberration[FWHM]: {:.2}",
        stars,
        v.mean,
        worst - best,
        ((worst - best) / reference * 100.0).round(),
        v.corner - v.centre
    )
}

fn tilt_data(stars: i64, v: &TiltValues) -> Value {
    json!({
        "stars": stars,
        "mean_fwhm": v.mean,
        "tilt_fwhm": v.quadrants.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - v.quadrants.iter().copied().fold(f32::INFINITY, f32::min),
        "quadrants": v.quadrants,
        "centre_fwhm": v.centre,
        "corner_fwhm": v.corner,
        "aberration_fwhm": v.corner - v.centre,
    })
}

/// the engine `tilt`: the stars of the loaded image are measured, `tilt clear` forgetting what the
/// last run found.
#[derive(Debug, Serialize, Deserialize)]
struct TiltParams {
    #[serde(default)]
    clear: bool,
}

fn parse_tilt(args: &[String]) -> Result<Value> {
    match args.first().map(String::as_str) {
        None => ser(&TiltParams { clear: false }),
        Some("clear") if args.len() == 1 => ser(&TiltParams { clear: true }),
        Some(other) => Err(Error::param("tilt", format!("Unknown parameter {other}, aborting."))),
    }
}

fn exec_tilt(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: TiltParams = de(v)?;
    if p.clear {
        // the engine takes the polygon it drew over the image away; AstroT draws nothing.
        return Ok(Outcome::msg("Clearing tilt information"));
    }
    let img = e.image()?;
    let (stars, mut messages) = find_stars(e, img)?;
    let n = stars.len() as i64;
    // the engine says nothing when one of the four quadrants or of the two rings holds no star.
    if let Some(values) = compute_tilt_values(img.width(), img.height(), &stars) {
        messages.push(tilt_message(n, &values));
        return Ok(Outcome { messages, data: Some(tilt_data(n, &values)) });
    }
    Ok(Outcome { messages, data: None })
}

/// the engine `seqtilt`: the same six numbers on every selected frame, and the mean of them.
#[derive(Debug, Serialize, Deserialize)]
struct SeqTiltParams {
    sequence: String,
}

fn parse_seqtilt(args: &[String]) -> Result<Value> {
    let sequence = args
        .first()
        .cloned()
        .ok_or_else(|| Error::param("seqtilt", "Sequence name is required as first argument (use '.' for current sequence)"))?;
    if args.len() > 1 {
        return Err(Error::param("seqtilt", format!("Unknown parameter {}, aborting.", args[1])));
    }
    ser(&SeqTiltParams { sequence })
}

fn exec_seqtilt(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqTiltParams = de(v)?;
    let seq = load_sequence(e, &p.sequence)?;
    let n = seq.number.max(0) as usize;
    let selected = seq.imgparam.iter().take(n).filter(|i| i.incl).count().max(1);
    let mut sum = TiltValues { mean: 0.0, quadrants: [0.0; 4], centre: 0.0, corner: 0.0 };
    let mut stars = 0i64;
    let mut frames = 0usize;
    let mut messages: Vec<String> = Vec::new();
    for i in (0..n).filter(|&i| i < seq.imgparam.len() && seq.imgparam[i].incl) {
        let path =
            seq.image_path(i).ok_or_else(|| Error::param("seqtilt", format!("image {} of sequence {} not found", i + 1, seq.name)))?;
        let img = astrot_io::load(&path)?;
        let (found, found_messages) = find_stars(e, &img)?;
        messages.extend(found_messages);
        // the engine leaves a frame out of the mean when one of its regions holds no star.
        let Some(v) = compute_tilt_values(img.width(), img.height(), &found) else {
            continue;
        };
        stars += found.len() as i64;
        frames += 1;
        sum.mean += v.mean;
        crate::parx::each_mut_zip(&mut (sum.quadrants)[..], &(v.quadrants)[..], |q, s| {
            *q += s;
        });
        sum.centre += v.centre;
        sum.corner += v.corner;
    }
    if frames == 0 {
        return Ok(Outcome { messages, data: None });
    }
    // `tilt_finalize_hook`: the mean over the selected images, the count of the stars too.
    let f = frames as f32;
    let mean = TiltValues {
        mean: sum.mean / f,
        quadrants: [sum.quadrants[0] / f, sum.quadrants[1] / f, sum.quadrants[2] / f, sum.quadrants[3] / f],
        centre: sum.centre / f,
        corner: sum.corner / f,
    };
    let stars = stars / selected as i64;
    messages.push(tilt_message(stars, &mean));
    Ok(Outcome { messages, data: Some(tilt_data(stars, &mean)) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "tilt",
            // the "Show tilt" of the image menu is this command
            aliases: &["showtilt"],
            usage: "tilt [clear]",
            summary: "Pipeline tilt: sensor tilt and off-axis aberration from the stars of the image",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_tilt,
            exec: exec_tilt,
            params: &[],
        },
        CommandSpec {
            name: "seqtilt",
            aliases: &[],
            usage: "seqtilt sequencename",
            summary: "Pipeline tilt on every selected image of a sequence",
            origins: &[Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_seqtilt,
            exec: exec_seqtilt,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A fitted star at `(x, y)`, round and as wide as `fwhm`, with nothing else of it that the
    /// tilt of the sensor reads.
    fn star(x: f64, y: f64, fwhm: f64) -> astrot_register::PsfStar {
        astrot_register::PsfStar {
            profile: astrot_register::psf::Profile::Gaussian,
            b: 0.05,
            a: 0.5,
            x0: x,
            y0: y,
            beta: 0.0,
            sx: 1.6,
            sy: 1.6,
            fwhmx: fwhm,
            fwhmy: fwhm,
            angle: 0.0,
            mag: 0.0,
            rmse: 0.0,
            xpos: x,
            ypos: y,
            layer: 0,
            sat: 0.0,
            r: 0,
            has_saturated: false,
            fwhmx_arcsec: fwhm,
            fwhmy_arcsec: fwhm,
            ra: 0.0,
            dec: 0.0,
        }
    }

    /// A 200 x 200 monochrome image with five Gaussian stars on it: one at the centre, which
    /// alone falls in the inner ring, and four at the corners, which alone fall in the outer
    /// one, one per quadrant.
    fn tilt_image() -> Image {
        let n = 200usize;
        let mut img = Image::new(n, n, 1).expect("the image");
        let stars = [(100.0, 100.0), (10.0, 10.0), (190.0, 10.0), (10.0, 190.0), (190.0, 190.0)];
        for (k, v) in img.planes_mut().next().expect("the plane").iter_mut().enumerate() {
            let (x, y) = (k % n, k / n);
            let mut level = 0.05f32;
            for (px, py) in stars {
                let dx = x as f64 + 0.5 - px;
                let dy = y as f64 + 0.5 - py;
                level += 0.5 * (-(dx * dx + dy * dy) / (2.0 * 1.6 * 1.6)).exp() as f32;
            }
            *v = level;
        }
        img
    }

    /// `compute_tilt_values`: the truncated mean of the full width at half maximum of the whole
    /// image, of the four quadrants and of the two rings, and nothing when a region is empty.
    #[test]
    fn the_values_of_the_quadrants_and_of_the_rings() {
        // The four corners are farther from the centre than three quarters of its distance to
        // a corner, so they are the ring of the corners and the four quadrants at once; the
        // fifth star sits on the centre, inside a quarter of that distance.
        let stars =
            vec![star(20.0, 20.0, 1.0), star(180.0, 20.0, 2.0), star(20.0, 180.0, 3.0), star(180.0, 180.0, 4.0), star(100.0, 100.0, 5.0)];
        let v = compute_tilt_values(200, 200, &stars).expect("the values");
        assert_eq!(v.quadrants, [1.0, 2.0, 3.0, 4.0], "{:?}", v.quadrants);
        // The inner ring holds the star of the centre alone, the outer one the four corners.
        assert_eq!(v.centre, 5.0, "{:?}", v);
        // [1, 2, 3, 4] trimmed of a quarter on either side keeps [2, 3].
        assert_eq!(v.corner, 2.5, "{:?}", v);
        // Every star of the image: [1, 2, 3, 4, 5] trimmed of a quarter keeps [2, 3, 4].
        assert!((v.mean - 3.0).abs() < 1e-6, "{}", v.mean);
        // the engine measures nothing when one of the six regions holds no star.
        let few = vec![star(50.0, 50.0, 1.0), star(150.0, 150.0, 4.0)];
        assert!(compute_tilt_values(200, 200, &few).is_none());
        assert!(compute_tilt_values(200, 200, &[]).is_none());
    }

    /// The line of the log: the count of the stars, the truncated mean, the tilt of the sensor
    /// with its share of the reference, and the aberration of the corners.
    #[test]
    fn the_line_of_the_tilt() {
        let v = TiltValues { mean: 3.25, quadrants: [1.0, 2.0, 3.0, 4.0], centre: 5.0, corner: 6.0 };
        let line = tilt_message(6, &v);
        assert_eq!(line, "Stars: 6, Truncated mean[FWHM]: 3.25, Sensor tilt[FWHM]: 3.00 (120%), Off-axis aberration[FWHM]: 1.00");
    }

    /// `tilt`: the stars of the loaded image are measured, and the six values come back in the
    /// data of the outcome.
    #[test]
    fn the_tilt_of_a_synthetic_image() {
        let mut e = crate::Engine::new();
        e.image = Some(tilt_image());
        let out = e.exec_line("tilt").expect("the tilt runs");
        let text = out.messages.join("\n");
        assert!(text.contains("Findstar: processing for channel 0..."), "{text}");
        let line = text.lines().last().unwrap_or_default();
        assert!(line.contains("Sensor tilt[FWHM]:"), "{text}");
        assert!(line.contains("Off-axis aberration[FWHM]:"), "{text}");
        let data = out.data.expect("the data");
        assert!(data["stars"].as_i64().expect("the stars") >= 5, "{data}");
        assert!(data["mean_fwhm"].as_f64().expect("the mean") > 0.0, "{data}");
        assert!(data["aberration_fwhm"].is_number(), "{data}");
        for i in 0..4 {
            assert!(data["quadrants"][i].as_f64().expect("a quadrant") > 0.0, "{data}");
        }
    }

    /// `tilt clear`: the polygon the engine drew over the image is forgotten, and nothing is found.
    #[test]
    fn the_tilt_is_cleared() {
        let mut e = crate::Engine::new();
        e.image = Some(tilt_image());
        let out = e.exec_line("tilt clear").expect("the tilt runs");
        assert_eq!(out.messages.join("\n"), "Clearing tilt information");
        assert!(out.data.is_none());
        // A word that is not `clear` is refused, as the engine refuses it.
        assert!(e.exec_line("tilt other").is_err());
    }

    /// `seqtilt`: the same six numbers on every selected frame of the sequence.
    #[test]
    fn the_tilt_of_every_frame_of_a_sequence() {
        let dir = std::env::temp_dir().join(format!("astrot_seqtilt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the directory");
        for i in 0..3 {
            let path = dir.join(format!("tilt_{i:05}.fit"));
            astrot_fits::write_image(&path, &tilt_image(), astrot_core::SampleFormat::U16).expect("the frame");
        }
        astrot_seq::create_one_regular_seq(&dir, "tilt_", ".fit").expect("the sequence").expect("three frames");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("seqtilt tilt_").expect("the sequence runs");
        let text = out.messages.join("\n");
        assert!(text.contains("Sensor tilt[FWHM]:"), "{text}");
        assert_eq!(text.lines().filter(|l| l.contains("Off-axis aberration[FWHM]:")).count(), 1, "{text}");
        let data = out.data.expect("the data");
        assert!(data["stars"].as_i64().expect("the stars") >= 5, "{data}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
