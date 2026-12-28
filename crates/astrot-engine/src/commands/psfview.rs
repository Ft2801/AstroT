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

//! `psf_viewer`: the shapes of the stars of the frame (half flux radius, width, eccentricity,
//! axes, angle, flux), their statistics, and the median star at the resolution of the pixels.

use astrot_core::{Error, Image, Result};
use astrot_register::sep;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::focal_plane::{LADDER, waterfall};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Params {
    /// The threshold goes down by itself until enough stars are found.
    auto: bool,
    /// The threshold when it does not, in sigma of the background.
    thresh: f64,
    stars: usize,
    /// Where the median star goes, empty for nowhere.
    out: String,
    /// Give the values of every star back.
    list: bool,
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = Params { auto: true, thresh: 15.0, stars: 1000, out: String::new(), list: false };
    for a in args {
        let (key, v) = a.trim_start_matches('-').split_once('=').unwrap_or((a.trim_start_matches('-'), ""));
        match key {
            "auto" => {
                p.auto = match v.to_ascii_lowercase().as_str() {
                    "0" | "off" | "false" | "no" => false,
                    "" | "1" | "on" | "true" | "yes" => true,
                    _ => return Err(Error::param("auto", format!("`{v}` is not on or off"))),
                }
            }
            "thresh" => {
                p.thresh = words::num(v, "thresh")?;
                p.auto = false;
            }
            "stars" => p.stars = words::uint(v, "stars")? as usize,
            "out" => p.out = v.to_string(),
            "list" => p.list = true,
            _ => return Err(Error::param("psf_viewer", format!("Unknown parameter {a}, aborting."))),
        }
    }
    // a threshold given with -auto=on stays the one of the manual mode
    if args.iter().any(|a| matches!(a.to_ascii_lowercase().as_str(), "-auto=on" | "-auto=1" | "-auto=true" | "-auto")) {
        p.auto = true;
    }
    if p.thresh <= 0.0 {
        return Err(Error::param("psf_viewer", "-thresh must be positive"));
    }
    if p.stars == 0 {
        return Err(Error::param("psf_viewer", "at least one star is needed"));
    }
    ser(&p)
}

fn median32(v: &mut [f32]) -> f32 {
    let n = v.len();
    if n == 0 {
        return f32::NAN;
    }
    v.sort_by(f32::total_cmp);
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

fn median64(v: &[f64]) -> f64 {
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

/// Median, smallest, largest and standard deviation.
fn statistics(v: &[f64]) -> [f64; 4] {
    if v.is_empty() {
        return [0.0; 4];
    }
    let n = v.len() as f64;
    let mean = astrot_cv::fops::pairwise_sum64(v) / n;
    let d: Vec<f64> = v.iter().map(|x| (x - mean) * (x - mean)).collect();
    let sd = (astrot_cv::fops::pairwise_sum64(&d) / n).sqrt();
    let fold = |f: fn(f64, f64) -> f64, s: f64| v.iter().copied().fold(s, f);
    [median64(v), fold(f64::min, f64::INFINITY), fold(f64::max, f64::NEG_INFINITY), sd]
}

/// `median_star_stamp`: the median of the cutouts around the stars, each without its background
/// and divided by its peak.
fn median_stamp(gray: &[f32], w: usize, h: usize, xs: &[f64], ys: &[f64], half: usize) -> Option<Vec<f32>> {
    const MOST: usize = 500;
    let n = xs.len();
    let idx: Vec<usize> = if n > MOST {
        let step = (n - 1) as f64 / (MOST - 1) as f64;
        (0..MOST).map(|i| if i + 1 == MOST { n - 1 } else { (i as f64 * step) as usize }).collect()
    } else {
        (0..n).collect()
    };
    let side = 2 * half + 1;
    let stamps: Vec<Vec<f32>> = crate::parx::tasks(&idx[..], |&i| {
        let (x0, y0) = (xs[i].round_ties_even() as i64 - half as i64, ys[i].round_ties_even() as i64 - half as i64);
        if x0 < 0 || y0 < 0 || x0 + side as i64 > w as i64 || y0 + side as i64 > h as i64 {
            return Vec::new();
        }
        let (x0, y0) = (x0 as usize, y0 as usize);
        let mut s: Vec<f32> = (0..side).flat_map(|y| gray[(y0 + y) * w + x0..(y0 + y) * w + x0 + side].iter().copied()).collect();
        let on_rim = |k: usize| k < side || k >= side * (side - 1) || k.is_multiple_of(side) || k % side == side - 1;
        let mut border: Vec<f32> = s.iter().enumerate().filter(|(k, _)| on_rim(*k)).map(|(_, v)| *v).collect();
        let bg = median32(&mut border);
        s.iter_mut().for_each(|v| *v -= bg);
        let peak = s.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if peak > 0.0 {
            s.iter_mut().for_each(|v| *v /= peak);
            s
        } else {
            Vec::new()
        }
    })
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    if stamps.is_empty() {
        return None;
    }
    Some(crate::parx::task_range(side * side, |k| median32(&mut stamps.iter().map(|s| s[k]).collect::<Vec<f32>>())))
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let planes: Vec<&[f32]> = img.planes().collect();
    let gray: Vec<f32> = if planes.len() >= 3 {
        crate::parx::collect_range(w * h, |i| (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0)
    } else {
        planes[0].to_vec()
    };
    let (ladder, target) = if p.auto { (LADDER.to_vec(), p.stars) } else { (vec![p.thresh], usize::MAX) };
    let found = waterfall(&gray, w, h, &ladder, |found, _, sigma| {
        let good: Vec<sep::Source> =
            found.iter().filter(|s| s.flag == 0 && s.npix >= 5 && s.a > 0.0 && s.b > 0.0 && s.b <= s.a).cloned().collect();
        let enough = good.len() >= target;
        (!good.is_empty()).then_some(((good, found.len(), sigma), enough))
    });
    let Some((stars, raw, sigma)) = found else {
        return Err(Error::param("psf_viewer", "No star detected."));
    };
    let col = |f: &dyn Fn(&sep::Source) -> f64| -> Vec<f64> { stars.iter().map(f).collect() };
    let hfr = col(&|s| f64::from(2.0f32 * s.a));
    let fwhm = col(&|s| f64::from(2.3548f32 * s.a));
    let ecc = col(&|s| {
        let q = f64::from(s.b) / f64::from(s.a).max(1e-9);
        (1.0 - q * q).max(0.0).sqrt()
    });
    let (a, b) = (col(&|s| f64::from(s.a)), col(&|s| f64::from(s.b)));
    let (theta, flux) = (col(&|s| f64::from(s.theta)), col(&|s| f64::from(s.flux)));
    let half = (2.5 * median64(&fwhm).max(1.0)).ceil().clamp(5.0, 25.0) as usize;
    let stamp = median_stamp(&gray, w, h, &col(&|s| s.x), &col(&|s| s.y), half);
    let side = 2 * half + 1;
    let mut messages = vec![format!("{} stars at {} sigma, {} detected", stars.len(), sigma, raw)];
    let columns: [(&str, &[f64]); 7] =
        [("HFR", &hfr), ("FWHM", &fwhm), ("eccentricity", &ecc), ("a", &a), ("b", &b), ("theta", &theta), ("flux", &flux)];
    for (name, v) in columns {
        let s = statistics(v);
        messages.push(format!("{name}: median {:.3}, min {:.3}, max {:.3}, standard deviation {:.3}", s[0], s[1], s[2], s[3]));
    }
    if !p.out.is_empty() {
        let Some(s) = &stamp else {
            return Err(Error::param("psf_viewer", "No star of the frame is far enough from the borders for the median star."));
        };
        // the kernel of a deconvolution: the samples add up to one
        let total: f32 = s.iter().sum();
        let kernel: Vec<f32> = if total > 0.0 { s.iter().map(|v| v / total).collect() } else { s.clone() };
        super::top_down::save_like_source(e, &p.out, &Image::from_planar(side, side, 1, kernel)?)?;
        messages.push(format!("Median star written to {}", e.resolve(&p.out).display()));
    }
    let mut data = json!({
        "stars": stars.len(), "detected": raw, "sigma": sigma, "auto": p.auto,
        "stats": columns.iter().map(|(name, v)| json!({ "name": name, "values": statistics(v) })).collect::<Vec<_>>(),
        "a": median64(&a), "b": median64(&b), "theta": median64(&theta), "fwhm": median64(&fwhm), "hfr": median64(&hfr),
        "eccentricity": median64(&ecc), "stamp_side": side, "stamp": stamp,
    });
    if p.list {
        data["hfr_list"] = json!(hfr);
        data["flux_list"] = json!(flux);
    }
    Ok(Outcome { messages, data: Some(data) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "psf_viewer",
        aliases: &[],
        usage: "psf_viewer [-auto=on] [-thresh=15] [-stars=1000] [-out=psf.fit] [-list]",
        summary: "The shapes of the stars of the frame, their statistics and the median star",
        origins: &[Origin::Toolkit],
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

    fn stars_frame(sigma: f64) -> Image {
        let (w, h) = (256usize, 200usize);
        let mut img = Image::filled(w, h, 1, 0.0).unwrap();
        let mut noise = 99u64;
        for v in img.data_mut() {
            noise = noise.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *v = 0.02 + ((noise >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 2e-3;
        }
        for j in 0..5 {
            for i in 0..6 {
                let (cx, cy) = (24 + 40 * i, 20 + 38 * j);
                for y in cy - 12..=cy + 12 {
                    for x in cx - 12..=cx + 12 {
                        let r2 = (x as f64 - cx as f64).powi(2) + (y as f64 - cy as f64).powi(2);
                        img.data_mut()[y * w + x] += (0.5 * (-r2 / (2.0 * sigma * sigma)).exp()) as f32;
                    }
                }
            }
        }
        img
    }

    #[test]
    fn the_statistics_and_the_median_star_of_a_frame() {
        let dir = std::env::temp_dir().join(format!("astrot-psfview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(stars_frame(1.8));
        let data = e.exec_line("psf_viewer -out=psf.fit -list").expect("the viewer runs").data.expect("a result");
        assert_eq!(data["stars"], json!(30));
        assert_eq!(data["hfr_list"].as_array().unwrap().len(), 30);
        let fwhm = data["fwhm"].as_f64().unwrap();
        assert!((fwhm - 2.3548 * 1.8).abs() < 0.5, "FWHM {fwhm}");
        let side = data["stamp_side"].as_u64().unwrap() as usize;
        let stamp: Vec<f64> = data["stamp"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!((stamp[side * side / 2] - 1.0).abs() < 1e-6, "the peak is the middle sample");
        let psf = astrot_io::load(dir.join("psf.fit")).expect("the file");
        assert!((psf.data().iter().sum::<f32>() - 1.0).abs() < 1e-4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_threshold_is_taken_literally_without_auto() {
        let mut e = Engine::new();
        e.image = Some(stars_frame(1.8));
        let d = e.exec_line("psf_viewer -thresh=20").expect("the viewer runs").data.unwrap();
        assert_eq!((d["sigma"].as_f64(), d["auto"].as_bool()), (Some(20.0), Some(false)));
        let d = e.exec_line("psf_viewer -thresh=20 -auto=on").expect("the viewer runs").data.unwrap();
        assert_eq!(d["auto"], json!(true));
    }

    #[test]
    fn a_frame_without_stars_is_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(64, 64, 1, 0.1).unwrap());
        assert!(e.exec_line("psf_viewer").is_err());
        assert!(e.exec_line("psf_viewer -stars=0").is_err());
        assert!(e.exec_line("psf_viewer -thresh=0").is_err());
    }
}
