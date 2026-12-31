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

//! `snr_tool`: the signal to noise ratio of a target against a region of empty sky.

use astrot_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::region::{Region, any_region};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The floor of the noise and of the ratio, so that a flat background does not divide by zero.
const EPS: f64 = 1e-12;
/// The smallest region measured.
const MIN_PIXELS: usize = 25;
/// The bins of the distributions.
const BINS: usize = 80;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Params {
    #[serde(default, deserialize_with = "any_region")]
    roi: Option<Region>,
    /// Nothing looks for the darkest box of the frame.
    #[serde(default, deserialize_with = "any_region")]
    bg: Option<Region>,
    #[serde(default = "default_box")]
    bgbox: usize,
}

fn default_box() -> usize {
    50
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = Params { roi: None, bg: None, bgbox: default_box() };
    for a in args {
        let (key, v) = a.trim_start_matches('-').split_once('=').unwrap_or((a.trim_start_matches('-'), ""));
        match key {
            "roi" => p.roi = Region::parse("snr_tool", v)?,
            "bg" => p.bg = Region::parse("snr_tool", v)?,
            "bgbox" => p.bgbox = words::uint(v, "bgbox")? as usize,
            _ => return Err(words::usage_err("snr_tool -roi=x,y,width,height [-bg=x,y,width,height] [-bgbox=50]")),
        }
    }
    ser(&p)
}

/// `np.median` and `np.std(ddof=1)` of a single precision sample.
fn median_std(v: &[f32]) -> (f64, f64) {
    let n = v.len();
    let mut s = v.to_vec();
    // the middle pair by selection: the values the sorted buffer holds there
    let (lo, hi) = crate::parx::mid_pair_total(&mut s[..]).unwrap_or((f32::NAN, f32::NAN));
    let median = if n % 2 == 1 { hi } else { (lo + hi) / 2.0 };
    let mean = astrot_cv::fops::pairwise_sum(v) / n as f32;
    let d: Vec<f32> = crate::parx::map_collect(v, |x| (x - mean) * (x - mean));
    let var = astrot_cv::fops::pairwise_sum(&d) / (n as f32 - 1.0);
    (f64::from(median), f64::from(var.sqrt()))
}

/// `np.histogram(v, BINS, (lo, hi), density=True)`.
fn density(v: &[f32], lo: f64, hi: f64) -> Vec<f64> {
    let norm = BINS as f64 / (hi - lo);
    let counts = crate::parx::histogram(v, BINS, |x| {
        let x = f64::from(*x);
        (x >= lo && x <= hi).then(|| (((x - lo) * norm) as usize).min(BINS - 1))
    });
    let total: u64 = counts.iter().sum();
    let width = (hi - lo) / BINS as f64;
    counts.iter().map(|c| if total > 0 { *c as f64 / total as f64 / width } else { 0.0 }).collect()
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let bottom_up = !img.meta.display_top_down;
    let take = if img.channels() < 3 { 1 } else { 3 };
    // the reference reads the frame top down
    let planes: Vec<Vec<f32>> = img
        .planes()
        .take(take)
        .map(|pl| {
            if bottom_up {
                let mut out = vec![0.0f32; w * h];
                crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
                    row.copy_from_slice(&pl[(h - 1 - y) * w..(h - y) * w]);
                });
                out
            } else {
                pl.to_vec()
            }
        })
        .collect();
    let held = |r: &Region| if bottom_up { r.turned(h) } else { r.clone() };
    let roi = p.roi.as_ref().map(held).map(|r| r.samples(w, h)).unwrap_or_default();
    if roi.len() < MIN_PIXELS {
        return Err(Error::param("snr_tool", "No target selected. The target region holds fewer than 25 pixels."));
    }
    let found = p.bg.is_none();
    let bg_region = match &p.bg {
        Some(b) => held(b),
        None => {
            let refs: Vec<&[f32]> = if take == 1 { vec![&planes[0]; 3] } else { planes.iter().map(Vec::as_slice).collect() };
            let lum = astrot_color::color_ops::auto_rect_luminance(&refs);
            let (x, y, bw, bh) = astrot_color::color_ops::auto_rect_box(&lum, w, h, p.bgbox.max(1), 100);
            Region::Box([x, y, bw, bh])
        }
    };
    let bg = bg_region.samples(w, h);
    if bg.len() < MIN_PIXELS {
        return Err(Error::param("snr_tool", "Background region too small."));
    }
    let names: &[&str] = if take == 1 { &["L"] } else { &["R", "G", "B"] };
    let mut messages: Vec<String> = vec!["Calculating Improved SNR".to_string()];
    let mut channels = Vec::new();
    let (mut ratios, mut decibels) = (Vec::new(), Vec::new());
    let measured = crate::parx::task_range(planes.len().min(names.len()), |c| {
        let (plane, name) = (&planes[c], names[c]);
        let pick = |idx: &[usize]| -> Vec<f32> { crate::parx::map_collect(idx, |&i| plane[i]) };
        let (obj, sky) = (pick(&roi), pick(&bg));
        let (stotal, _) = median_std(&obj);
        let (bmed, bstd) = median_std(&sky);
        let so = (stotal - bmed).max(0.0);
        let snr = so / bstd.max(EPS);
        let db = 10.0 * snr.max(EPS).log10();
        // more digits than the window shows, so that they can be compared
        let message =
            format!("{name}: Stotal(med)={stotal:.6}  B(med)={bmed:.6}  noise(std)={bstd:.6}  So={so:.6}  SNR={snr:.6e}  {db:.4} dB");
        // the distributions of the two regions
        let mut all: Vec<f32> = obj.iter().chain(&sky).copied().collect();
        let lo = f64::from(astrot_ops::focal_plane::percentile_f32(&mut all, 0.5));
        let mut hi = f64::from(astrot_ops::focal_plane::percentile_f32(&mut all, 99.5));
        if hi <= lo {
            hi = lo + 1e-6;
        }
        let values = json!({
            "name": name, "signal": stotal, "background": bmed, "noise": bstd, "so": so, "snr": snr, "db": db,
            "lo": lo, "hi": hi, "object_density": density(&obj, lo, hi), "background_density": density(&sky, lo, hi),
        });
        (snr, db, message, values)
    });
    for (snr, db, message, values) in measured {
        ratios.push(snr);
        decibels.push(db);
        messages.push(message);
        channels.push(values);
    }
    messages.push("Done.".to_string());
    Ok(Outcome {
        messages,
        data: Some(json!({
            "channels": ratios.len(), "snr": ratios, "snr_db": decibels, "values": channels,
            "roi_pixels": roi.len(), "bg_pixels": bg.len(), "bg_found": found, "bg": held(&bg_region).text(),
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "snr_tool",
        aliases: &[],
        usage: "snr_tool -roi=x,y,width,height|ellipse:x,y,w,h|path:x,y;x,y;... [-bg=x,y,width,height] [-bgbox=50]",
        summary: "Signal to noise ratio of a target against a region of empty sky",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    /// A target of 0.5 in the bottom left of the store over a background of two levels.
    fn frame() -> Image {
        let (w, h) = (300usize, 260usize);
        let mut img = Image::filled(w, h, 1, 0.0).expect("the frame");
        for (i, v) in img.data_mut().iter_mut().enumerate() {
            *v = if (i % w + i / w) % 2 == 0 { 0.1 } else { 0.12 };
        }
        for y in 10..40 {
            for x in 10..40 {
                img.data_mut()[y * w + x] = 0.5;
            }
        }
        img
    }

    #[test]
    fn the_ratio_of_a_target() {
        let mut e = Engine::new();
        e.image = Some(frame());
        let d = e.exec_line("snr_tool -roi=10,10,30,30 -bg=200,200,50,50").expect("runs").data.expect("data");
        let v = &d["values"][0];
        // the background alternates between two levels: median 0.11, deviation 0.01
        assert!((v["so"].as_f64().unwrap_or(0.0) - 0.39).abs() < 1e-4, "{v}");
        assert!((v["noise"].as_f64().unwrap_or(0.0) - 0.01).abs() < 1e-4, "{v}");
        assert!((d["snr"][0].as_f64().unwrap_or(0.0) - 39.0).abs() < 0.1);
        let area: f64 = v["object_density"].as_array().expect("bins").iter().filter_map(Value::as_f64).sum();
        assert!(area > 0.0);
    }

    #[test]
    fn the_background_is_found_by_itself_and_the_shapes_are_taken() {
        let mut e = Engine::new();
        e.image = Some(frame());
        let d = e.exec_line("snr_tool -roi=ellipse:10,10,30,30").expect("runs").data.expect("data");
        assert_eq!(d["bg_found"], json!(true));
        assert!((d["roi_pixels"].as_u64().unwrap_or(0) as f64 - std::f64::consts::PI * 225.0).abs() < 20.0);
        let d = e.exec_line("snr_tool -roi=path:10,10;40,10;40,40").expect("runs").data.expect("data");
        assert!((d["roi_pixels"].as_u64().unwrap_or(0) as i64 - 450).abs() < 40);
    }

    #[test]
    fn what_cannot_be_measured_is_refused() {
        let mut e = Engine::new();
        e.image = Some(frame());
        for line in ["snr_tool", "snr_tool -roi=0,0,4,4", "snr_tool -roi=0,0,30,30 -bg=0,0,2,2", "snr_tool -roi=1,2", "snr_tool -bogus=1"] {
            assert!(e.exec_line(line).is_err(), "{line}");
        }
    }
}
