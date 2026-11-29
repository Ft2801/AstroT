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

//! The optics of the frame from the shapes of its stars: `tilt_analysis` (sensor tilt and field
//! curvature) and `focal_plane` (maps of width, ellipticity and orientation, with the diagnosis).

use std::collections::BTreeMap;

use astrot_core::{Error, Image, Result};
use astrot_ops::focal_plane as fp;
use astrot_register::sep;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Params {
    /// Microns; zero takes the header.
    #[serde(default)]
    pixel: f64,
    /// Millimetres; zero takes the header.
    #[serde(default)]
    focal: f64,
    #[serde(default)]
    aperture: f64,
    #[serde(default = "default_thresh")]
    thresh: f64,
    #[serde(default = "default_stars")]
    stars: usize,
    /// Where the surfaces go, empty for none.
    #[serde(default)]
    prefix: String,
    /// The longest side of the pictures given back, zero for none.
    #[serde(default)]
    maps: usize,
}

fn default_thresh() -> f64 {
    3.0
}

fn default_stars() -> usize {
    1000
}

fn parse(cmd: &'static str, args: &[String]) -> Result<Value> {
    let mut p =
        Params { pixel: 0.0, focal: 0.0, aperture: 0.0, thresh: default_thresh(), stars: default_stars(), prefix: String::new(), maps: 0 };
    for a in args {
        let (key, v) = a.trim_start_matches('-').split_once('=').unwrap_or((a.trim_start_matches('-'), ""));
        match key {
            "pixel" => p.pixel = words::num(v, "pixel")?,
            "focal" => p.focal = words::num(v, "focal")?,
            "aperture" => p.aperture = words::num(v, "aperture")?,
            "thresh" => p.thresh = words::num(v, "thresh")?,
            "stars" => p.stars = words::uint(v, "stars")? as usize,
            "prefix" => p.prefix = v.to_string(),
            "maps" => p.maps = words::uint(v, "maps")? as usize,
            _ => return Err(Error::param(cmd, format!("Unknown parameter {a}, aborting."))),
        }
    }
    if p.pixel < 0.0 || p.focal < 0.0 || p.aperture < 0.0 {
        return Err(Error::param(cmd, "The pixel size, the focal length and the aperture cannot be negative."));
    }
    if p.thresh <= 0.0 {
        return Err(Error::param(cmd, "-thresh must be positive"));
    }
    if p.stars < 15 {
        return Err(Error::param(cmd, "-stars is at least 15"));
    }
    ser(&p)
}

/// The optics of the run: what was given, or the header.
struct Optics {
    pixel: f64,
    focal: f64,
    aperture: f64,
}

fn optics(p: &Params, img: &Image) -> Optics {
    let get = |k: &str| img.meta.get_f64(k).filter(|v| *v > 0.0);
    let or = |given: f64, keys: &[&str]| if given > 0.0 { given } else { keys.iter().find_map(|k| get(k)).unwrap_or(0.0) };
    let pixel = or(p.pixel, &["XPIXSZ", "PIXSIZE1"]);
    let focal = or(p.focal, &["FOCALLEN", "FOCAL"]);
    let mut aperture = or(p.aperture, &["APTDIA"]);
    if aperture <= 0.0
        && let Some(n) = get("FOCRATIO")
    {
        aperture = focal / n;
    }
    Optics { pixel, focal, aperture }
}

/// The thresholds of the detection, in sigma of the background.
pub(super) const LADDER: [f64; 6] = [100.0, 50.0, 25.0, 12.0, 6.0, 3.0];

/// The descending thresholds over one background: `keep` takes the detections of a threshold
/// (with the noise of the background and the threshold) and gives what it keeps of them, if
/// anything, and whether it is enough. The last thing kept is the result.
pub(super) fn waterfall<T>(
    gray: &[f32],
    w: usize,
    h: usize,
    ladder: &[f64],
    keep: impl Fn(&[sep::Source], f64, f64) -> Option<(T, bool)>,
) -> Option<T> {
    let bkg = sep::Background::new(gray, w, h, None, sep::BackgroundOptions::default());
    let back = bkg.back();
    let sub: Vec<f32> = crate::parx::collect_range(w * h, |i| gray[i] - back[i]);
    let rms = f64::from(bkg.globalrms);
    let options = sep::ExtractOptions { pixstack: 20_000_000, ..sep::ExtractOptions::default() };
    sep::extract::reset_rand();
    let mut best = None;
    for &sigma in ladder {
        let Ok(found) = sep::extract(&sub, w, h, sigma as f32, sep::Noise::StdDev(rms), &options) else { break };
        let Some((kept, enough)) = keep(&found, rms, sigma) else { continue };
        best = Some(kept);
        if enough {
            break;
        }
    }
    best
}

/// `_detect_stars_waterfall`: the threshold goes down until enough stars carry a shape.
fn detect(img: &Image, thresh: f64, target: usize) -> Option<fp::Stars> {
    let planes: Vec<&[f32]> = img.planes().collect();
    let gray = fp::to_gray(&planes);
    let sat = fp::saturation_level(&gray);
    let mut ladder: Vec<f64> = LADDER.into_iter().filter(|s| *s >= thresh).collect();
    if ladder.is_empty() {
        ladder.push(thresh);
    }
    waterfall(&gray, img.width(), img.height(), &ladder, |found, rms, sigma| {
        let found: Vec<fp::Detection> = found
            .iter()
            .map(|s| fp::Detection {
                x: s.x,
                y: s.y,
                a: s.a,
                b: s.b,
                theta: s.theta,
                flux: s.flux,
                peak: s.peak,
                npix: s.npix,
                flag: s.flag,
            })
            .collect();
        let stars = fp::select(&found, rms, sigma, sat);
        let enough = stars.len() >= target;
        (!stars.is_empty()).then_some((stars, enough))
    })
}

fn write_surface(e: &Engine, name: &str, data: &[f32], like: &Image) -> Result<()> {
    let mut img = Image::filled(like.width(), like.height(), 1, 0.0)?;
    img.data_mut().copy_from_slice(data);
    img.meta = like.meta.clone();
    super::top_down::save_like_source(e, name, &img)
}

/// The size of a picture whose longest side is at most `side`.
fn picture_size(w: usize, h: usize, side: usize) -> (usize, usize) {
    let k = (side as f64 / w.max(h) as f64).min(1.0);
    (((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1))
}

/// A picture of the frame at the size `(pw, ph)`, as base64 of its RGB bytes.
fn picture(w: usize, h: usize, (pw, ph): (usize, usize), colour: impl Fn(usize) -> [u8; 3] + Sync + Send) -> String {
    let bytes: Vec<[u8; 3]> = crate::parx::collect_range(pw * ph, |i| {
        let (x, y) = (((2 * (i % pw) + 1) * w) / (2 * pw), ((2 * (i / pw) + 1) * h) / (2 * ph));
        colour(y.min(h - 1) * w + x.min(w - 1))
    });
    base64::engine::general_purpose::STANDARD.encode(bytes.concat())
}

fn defocus_json(d: &fp::Defocus, w: usize, h: usize) -> Value {
    json!({
        "fwhm0_um": d.fwhm0_um, "p": d.p, "q": d.q, "tilt_um": d.tilt_um, "tilt_se": d.tilt_se, "tilt_sig": d.tilt_sig,
        "tilt_angle_deg": d.tilt_angle_deg, "curvature_um": d.curvature_um, "curvature_se": d.curvature_se,
        "curvature_sig": d.curvature_sig, "r_um": d.r_um, "n_used": d.n_used, "rms_um": d.rms_um, "f_number": d.f_number,
        "corners": fp::corners(d, w, h).iter().map(|(v, se)| json!([v, se])).collect::<Vec<_>>(),
        "penalty": fp::blur_penalty(d.fwhm0_um, d.tilt_um / 2.0, d.f_number),
    })
}

fn attrition_json(a: &fp::Attrition) -> Value {
    json!({ "raw": a.raw, "flag": a.flag, "area": a.area, "shape": a.shape, "undersampled": a.undersampled, "kept": a.kept })
}

fn need_optics(cmd: &'static str, o: &Optics) -> Result<()> {
    if o.pixel <= 0.0 || o.focal <= 0.0 || o.aperture <= 0.0 {
        return Err(Error::param(cmd, "The header has no optics: give the pixel size, the focal length and the aperture."));
    }
    Ok(())
}

fn exec_tilt(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?.clone();
    let (w, h) = (img.width(), img.height());
    let o = optics(&p, &img);
    need_optics("tilt_analysis", &o)?;
    let stars = detect(&img, p.thresh, p.stars).unwrap_or_default();
    if stars.len() < 15 {
        return Err(Error::param("tilt_analysis", "Not enough stars for a reliable tilt fit."));
    }
    let d = fp::fit_defocus(&stars.x, &stars.y, &stars.fwhm_um(o.pixel), o.focal / o.aperture, w, h)
        .ok_or_else(|| Error::param("tilt_analysis", "Not enough stars for a reliable tilt fit."))?;
    let mut data = json!({
        "width": w, "height": h, "stars": stars.len(), "sigma": stars.sigma, "attrition": attrition_json(&stars.attrition),
        "optics": { "pixel": o.pixel, "focal": o.focal, "aperture": o.aperture }, "defocus": defocus_json(&d, w, h),
    });
    if p.maps > 0 || !p.prefix.is_empty() {
        let plane = fp::tilt_plane(&d, w, h);
        if !p.prefix.is_empty() {
            write_surface(e, &format!("{}_tilt.fit", p.prefix), &plane, &img)?;
        }
        if p.maps > 0 {
            let size = picture_size(w, h, p.maps);
            data["maps"] = json!({ "w": size.0, "h": size.1, "plane": picture(w, h, size, |i| fp::Palette::Gray.colour(plane[i], 1.0)) });
        }
    }
    let corners = fp::corners(&d, w, h);
    Ok(Outcome {
        messages: vec![
            format!("Tilt, corner to corner: {:.1} +/- {:.1} um ({:.1} sigma)", d.tilt_um, d.tilt_se, d.tilt_sig),
            format!("Corners against the centre: {}", corners.iter().map(|c| format!("{:.1}", c.0)).collect::<Vec<_>>().join(", ")),
            format!("Curvature, centre to corner: {:.1} +/- {:.1} um ({:.1} sigma)", d.curvature_um, d.curvature_se, d.curvature_sig),
            format!("Baseline FWHM: {:.2} um, {} stars, RMS residual {:.2} um", d.fwhm0_um, d.n_used, d.rms_um),
        ],
        data: Some(data),
    })
}

fn exec_focal_plane(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?.clone();
    let (w, h) = (img.width(), img.height());
    let o = optics(&p, &img);
    if o.pixel <= 0.0 {
        return Err(Error::param("focal_plane", "The header has no pixel size: give it in microns."));
    }
    let stars = detect(&img, p.thresh, p.stars).unwrap_or_default();
    if stars.len() < 12 {
        return Err(Error::param("focal_plane", "Not enough well-shaped stars for a reliable focal plane fit."));
    }
    let plane = fp::focal_plane(&stars, w, h, o.pixel);
    let diagnosis =
        if o.focal > 0.0 && o.aperture > 0.0 { fp::diagnose(&stars, w, h, o.pixel, o.focal, o.aperture) } else { fp::Diagnosis::default() };
    if !p.prefix.is_empty() {
        write_surface(e, &format!("{}_fwhm.fit", p.prefix), &plane.fwhm.norm, &img)?;
        write_surface(e, &format!("{}_ellipticity.fit", p.prefix), &plane.ellipticity.norm, &img)?;
        if let Ok((_, map)) = &plane.orientation {
            write_surface(e, &format!("{}_orientation.fit", p.prefix), &map.norm, &img)?;
        }
    }
    let mut messages = vec![format!("{} stars at {} sigma, {} detected", stars.len(), stars.sigma, stars.attrition.raw)];
    messages.push(format!(
        "FWHM {:.2} to {:.2} um, ellipticity {:.3} to {:.3}",
        plane.fwhm.range.0, plane.fwhm.range.1, plane.ellipticity.range.0, plane.ellipticity.range.1
    ));
    for f in &diagnosis.findings {
        messages.push(f.headline.clone());
    }
    let findings: Vec<Value> = diagnosis
        .findings
        .iter()
        .map(|f| {
            let severity = match f.severity {
                fp::Severity::Major => "major",
                fp::Severity::Minor => "minor",
                fp::Severity::Ok => "ok",
            };
            json!({ "severity": severity, "headline": f.headline, "detail": f.detail })
        })
        .collect();
    let mut data = json!({
        "width": w, "height": h, "stars": stars.len(), "sigma": stars.sigma, "attrition": attrition_json(&stars.attrition),
        "sat_level": stars.sat_level, "coverage": plane.coverage,
        "optics": { "pixel": o.pixel, "focal": o.focal, "aperture": o.aperture },
        "fwhm_range": [plane.fwhm.range.0, plane.fwhm.range.1],
        "ell_range": [plane.ellipticity.range.0, plane.ellipticity.range.1],
        "findings": findings,
        "defocus": diagnosis.defocus.as_ref().map(|d| defocus_json(d, w, h)),
        "pattern": diagnosis.pattern.map(|p| json!({
            "uniform_e": p.uniform_e, "uniform_angle_deg": p.uniform_angle_deg, "uniform_sig": p.uniform_sig,
            "radial_corner": p.radial_corner, "radial_centre": p.radial_centre, "radial_sig": p.radial_sig,
            "cross_corner": p.cross_corner, "cross_sig": p.cross_sig, "asymmetry": p.asymmetry,
            "asymmetry_angle_deg": p.asymmetry_angle_deg, "asymmetry_sig": p.asymmetry_sig, "n_used": p.n_used,
        })),
    });
    match &plane.orientation {
        Ok((ori, map)) => {
            let (nx, ny) = fp::TICK_GRID;
            let cells: Vec<Value> = ori
                .cells
                .iter()
                .enumerate()
                .map(|(k, c)| {
                    // a cell without enough stars shows the fitted field
                    let x = ((k % nx) as f64 + 0.5) * w as f64 / nx as f64;
                    let y = ((k / nx) as f64 + 0.5) * h as f64 / ny as f64;
                    let i = (y as usize).min(h - 1) * w + (x as usize).min(w - 1);
                    let (e, t) = if c.ok { (c.e_mag, c.theta) } else { (f64::from(ori.emag[i]), f64::from(ori.theta[i])) };
                    json!({ "x": x, "y": y, "n": c.n, "e": e, "theta": t, "measured": c.ok, "confidence": map.confidence[i] })
                })
                .collect();
            let zones: Vec<Value> = ori
                .zones
                .iter()
                .zip(fp::ZONE_NAMES)
                .map(|(z, name)| json!({ "name": name, "n": z.n, "e": z.e_mag, "angle": z.angle_deg, "sig": z.sig, "ok": z.ok }))
                .collect();
            data["orientation"] = json!({
                "stars": ori.n_used, "sigma_deg": ori.sigma_deg, "theta_range": [ori.theta_range.0, ori.theta_range.1],
                "emag_range": [ori.emag_range.0, ori.emag_range.1], "cells": cells, "zones": zones,
            });
            messages.push(format!("Orientation: {} stars, +/-{:.0} degrees", ori.n_used, ori.sigma_deg));
        }
        Err((n, sigma)) => {
            data["no_orientation"] = json!({ "stars": n, "sigma_deg": sigma });
            messages.push(format!(
                "No orientation map: only {n} of {} stars are elongated enough for their axis to mean anything.",
                stars.len()
            ));
        }
    }
    if p.maps > 0 {
        let size = picture_size(w, h, p.maps);
        let of = |m: &fp::Map, c: fp::Palette| picture(w, h, size, |i| c.colour(m.norm[i], m.confidence[i]));
        let mut maps =
            BTreeMap::from([("fwhm", of(&plane.fwhm, fp::Palette::Viridis)), ("ellipticity", of(&plane.ellipticity, fp::Palette::Magma))]);
        if let Ok((_, map)) = &plane.orientation {
            maps.insert("orientation", of(map, fp::Palette::Hue));
            // the frame behind the axis ticks: stretched between two percentiles and dimmed
            let planes: Vec<&[f32]> = img.planes().collect();
            let n = planes.len() as f32;
            let gray: Vec<f32> = crate::parx::collect_range(w * h, |i| planes.iter().map(|p| p[i]).sum::<f32>() / n);
            let mut sample: Vec<f32> = gray.iter().copied().filter(|v| v.is_finite()).collect();
            let lo = fp::percentile_f32(&mut sample, 20.0);
            let hi = fp::percentile_f32(&mut sample, 99.3);
            let span = (hi - lo).max(1e-9);
            maps.insert("frame", picture(w, h, size, |i| fp::Palette::Gray.colour(((gray[i] - lo) / span).clamp(0.0, 1.0) * 0.45, 1.0)));
        }
        let mut m = json!(maps);
        m["w"] = json!(size.0);
        m["h"] = json!(size.1);
        data["maps"] = m;
    }
    Ok(Outcome { messages, data: Some(data) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "tilt_analysis",
            aliases: &[],
            usage: "tilt_analysis [-pixel=um] [-focal=mm] [-aperture=mm] [-thresh=3] [-stars=1000] [-prefix=out] [-maps=side]",
            summary: "Sensor tilt and field curvature, fitted together on the widths of the stars",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: false,
            parse: |a| parse("tilt_analysis", a),
            exec: exec_tilt,
            params: &[],
        },
        CommandSpec {
            name: "focal_plane",
            aliases: &["field_curvature"],
            usage: "focal_plane [-pixel=um] [-focal=mm] [-aperture=mm] [-thresh=3] [-stars=1000] [-prefix=out] [-maps=side]",
            summary: "Maps of the width, the ellipticity and the orientation of the stars, with the diagnosis of the optics",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: false,
            parse: |a| parse("focal_plane", a),
            exec: exec_focal_plane,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of gaussian stars whose width grows with the defocus `p xn` of a tilted sensor.
    fn tilted(p: f64) -> Image {
        let (w, h) = (600usize, 480usize);
        let mut img = Image::filled(w, h, 1, 0.0).expect("the frame");
        let mut noise = 12345u64;
        for v in img.data_mut() {
            noise = noise.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *v = 0.01 + ((noise >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 2e-3;
        }
        for j in 0..10 {
            for i in 0..12 {
                let (cx, cy) = (25.3 + 50.0 * i as f64, 24.7 + 48.0 * j as f64);
                let dz = p * (cx - 300.0) / 300.0;
                let s = (1.6f64.powi(2) + (dz / 5.0).powi(2)).sqrt();
                for y in (cy as usize).saturating_sub(16)..(cy as usize + 17).min(h) {
                    for x in (cx as usize).saturating_sub(16)..(cx as usize + 17).min(w) {
                        let r2 = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2);
                        img.data_mut()[y * w + x] += (0.4 * (-r2 / (2.0 * s * s)).exp()) as f32;
                    }
                }
            }
        }
        img
    }

    #[test]
    fn the_tilt_of_a_frame_is_measured() {
        let mut e = Engine::new();
        e.image = Some(tilted(10.0));
        let out = e.exec_line("tilt_analysis -pixel=1 -focal=500 -aperture=100").expect("the tilt");
        let d = out.data.expect("the data");
        let t = d["defocus"]["tilt_um"].as_f64().unwrap_or(0.0);
        // FWHM = 2.355 sigma, so the defocus read on the width is 2.355 times the one on sigma
        assert!((t - 2.0 * 10.0 * 2.355).abs() < 8.0, "{t}");
        assert!(d["defocus"]["tilt_sig"].as_f64().unwrap_or(0.0) > 5.0);
    }

    #[test]
    fn the_focal_plane_gives_maps_and_a_diagnosis() {
        let mut e = Engine::new();
        e.image = Some(tilted(10.0));
        let out = e.exec_line("focal_plane -pixel=1 -focal=500 -aperture=100 -maps=100").expect("the maps");
        let d = out.data.expect("the data");
        assert_eq!((d["maps"]["w"].as_u64(), d["maps"]["h"].as_u64()), (Some(100), Some(80)));
        let bytes = base64::engine::general_purpose::STANDARD.decode(d["maps"]["fwhm"].as_str().unwrap_or("")).expect("the picture");
        assert_eq!(bytes.len(), 100 * 80 * 3);
        assert!(!d["findings"].as_array().expect("the findings").is_empty());
        // the old name reaches the same command
        assert!(e.exec_line("field_curvature -pixel=1").is_ok());
    }

    #[test]
    fn the_optics_come_from_the_header() {
        let mut e = Engine::new();
        let mut img = tilted(5.0);
        assert!(
            optics(&Params { pixel: 0.0, focal: 0.0, aperture: 0.0, thresh: 3.0, stars: 100, prefix: String::new(), maps: 0 }, &img).pixel
                == 0.0
        );
        e.image = Some(img.clone());
        assert!(e.exec_line("tilt_analysis").is_err());
        for (k, v) in [("XPIXSZ", 1.0), ("FOCALLEN", 500.0), ("FOCRATIO", 5.0)] {
            img.meta.set(k, astrot_core::CardValue::Real(v), "");
        }
        e.image = Some(img);
        let d = e.exec_line("tilt_analysis").expect("the tilt").data.expect("the data");
        assert_eq!(d["defocus"]["f_number"].as_f64(), Some(5.0));
    }

    #[test]
    fn a_frame_without_stars_is_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(64, 64, 1, 0.1).expect("the frame"));
        assert!(e.exec_line("tilt_analysis -pixel=3.76 -focal=750 -aperture=150").is_err());
        assert!(e.exec_line("focal_plane -pixel=3.76").is_err());
        assert!(e.exec_line("focal_plane -pixel=3.76 -stars=5").is_err());
        assert!(e.exec_line("focal_plane -bogus=1").is_err());
    }
}
