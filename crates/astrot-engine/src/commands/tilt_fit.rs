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
use astrot_ops::stars::detect_stars_hq;
use astrot_ops::tilt_fit::{TiltFit, field_curvature_mosaic, fit_tilt_paraboloid, focal_plane_surfaces, tilt_plane};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Params {
    pixel: f64,
    focal: f64,
    aperture: f64,
    sigma: f64,
    thresh: f64,
    stars: usize,
    catalog: String,
    plane: String,
    save: bool,
}

fn parse_tilt(args: &[String]) -> Result<Value> {
    let allowed = ["pixel", "focal", "aperture", "sigma", "thresh", "stars", "catalog", "plane", "save"];
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !allowed.contains(&key) {
                return Err(Error::param("tilt_analysis", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    let mut p = Params {
        pixel: 0.0,
        focal: 0.0,
        aperture: 0.0,
        sigma: 2.5,
        thresh: 5.0,
        stars: 1000,
        catalog: String::new(),
        plane: String::new(),
        save: false,
    };
    if let Some(v) = words::opt(args, "pixel") {
        p.pixel = words::num(v, "pixel")?;
    }
    if let Some(v) = words::opt(args, "focal") {
        p.focal = words::num(v, "focal")?;
    }
    if let Some(v) = words::opt(args, "sigma") {
        p.sigma = words::num(v, "sigma")?;
    }
    if let Some(v) = words::opt(args, "thresh") {
        p.thresh = words::num(v, "thresh")?;
    }
    if let Some(v) = words::opt(args, "aperture") {
        p.aperture = words::num(v, "aperture")?;
    }
    if let Some(v) = words::opt(args, "stars") {
        p.stars = words::num(v, "stars")? as usize;
    }
    if let Some(v) = words::opt(args, "catalog") {
        p.catalog = v.to_string();
    }
    if let Some(v) = words::opt(args, "plane") {
        p.plane = v.to_string();
    }
    p.save = words::flag(args, "save");
    if p.pixel <= 0.0 {
        return Err(Error::param("tilt_analysis", "-pixel is the pixel size in microns and must be positive"));
    }
    if p.focal <= 0.0 || p.aperture <= 0.0 {
        return Err(Error::param("tilt_analysis", "-focal and -aperture are the focal length and the aperture in millimetres"));
    }
    if p.sigma <= 0.0 {
        return Err(Error::param("tilt_analysis", "-sigma must be positive"));
    }
    if p.stars < 15 {
        return Err(Error::param("tilt_analysis", "-stars is at least 15: the paraboloid needs a stable sample"));
    }
    ser(&p)
}

/// Read a catalogue of `x,y,a,b` lines, the shape SEP hands the reference.
fn read_catalog(path: &std::path::Path) -> Result<(Vec<f64>, Vec<f64>, Vec<f64>)> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Error::param("tilt_analysis", format!("Cannot read the catalogue {}: {e}", path.display())))?;
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let mut ab = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("x,") {
            continue;
        }
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() < 4 {
            continue;
        }
        let parse =
            |s: &str| s.trim().parse::<f64>().map_err(|_| Error::param("tilt_analysis", format!("Bad number {s} in the catalogue")));
        xs.push(parse(parts[0])?);
        ys.push(parse(parts[1])?);
        let a = parse(parts[2])?;
        let b = parse(parts[3])?;
        ab.push((a, b));
    }
    let (a, b): (Vec<f64>, Vec<f64>) = ab.into_iter().unzip();
    Ok((xs, ys, [a, b].concat()))
}

type ShapeColumns = (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>);

/// A star catalogue of `x,y,a,b[,theta]` lines: the shape the reference measures with SEP.
fn read_shapes(path: &std::path::Path, cmd: &str) -> Result<ShapeColumns> {
    let text =
        std::fs::read_to_string(path).map_err(|e| Error::param(cmd, format!("Cannot read the catalogue {}: {e}", path.display())))?;
    let (mut xs, mut ys, mut a, mut b, mut th) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("x,") {
            continue;
        }
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() < 4 {
            continue;
        }
        let parse = |v: &str| v.trim().parse::<f64>().map_err(|_| Error::param(cmd, format!("Bad number {v} in the catalogue")));
        xs.push(parse(parts[0])?);
        ys.push(parse(parts[1])?);
        a.push(parse(parts[2])?);
        b.push(parse(parts[3])?);
        th.push(if parts.len() > 4 { parse(parts[4])? } else { 0.0 });
    }
    Ok((xs, ys, a, b, th))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SurfaceParams {
    pixel: f64,
    deg: usize,
    coarse: usize,
    catalog: String,
    prefix: String,
}

fn parse_surface(cmd: &str, args: &[String]) -> Result<Value> {
    let allowed = ["pixel", "deg", "coarse", "catalog", "prefix"];
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !allowed.contains(&key) {
                return Err(Error::param(cmd, format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    let mut p = SurfaceParams { pixel: 1.0, deg: 3, coarse: 128, catalog: String::new(), prefix: String::new() };
    if let Some(v) = words::opt(args, "pixel") {
        p.pixel = words::num(v, "pixel")?;
    }
    if let Some(v) = words::opt(args, "deg") {
        p.deg = words::num(v, "deg")? as usize;
    }
    if let Some(v) = words::opt(args, "coarse") {
        p.coarse = words::num(v, "coarse")? as usize;
    }
    if let Some(v) = words::opt(args, "catalog") {
        p.catalog = v.to_string();
    }
    if let Some(v) = words::opt(args, "prefix") {
        p.prefix = v.to_string();
    }
    if p.pixel <= 0.0 {
        return Err(Error::param(cmd, "-pixel must be positive"));
    }
    if !(1..=6).contains(&p.deg) {
        return Err(Error::param(cmd, "-deg runs from 1 to 6"));
    }
    if p.coarse < 4 {
        return Err(Error::param(cmd, "-coarse is at least four samples"));
    }
    ser(&p)
}

fn write_surface(e: &Engine, name: &str, data: &[f32], w: usize, h: usize, meta: &astrot_core::Metadata) -> Result<()> {
    let mut img = astrot_core::Image::filled(w, h, 1, 0.0)?;
    img.data_mut().copy_from_slice(data);
    img.meta = meta.clone();
    astrot_io::save(e.resolve(name), &img, &astrot_io::SaveOptions::default())
}

fn exec_focal_plane(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SurfaceParams = de(v)?;
    let img = e.image()?.clone();
    let (w, h) = (img.width(), img.height());
    if p.catalog.is_empty() {
        return Err(Error::param(
            "focal_plane",
            "The focal plane surfaces need the star shapes of the reference: pass -catalog=x,y,a,b,theta",
        ));
    }
    let (xs, ys, a, b, th) = read_shapes(&e.resolve(&p.catalog), "focal_plane")?;
    let plane = focal_plane_surfaces(&xs, &ys, &a, &b, &th, p.pixel, w, h, p.deg, p.coarse)
        .ok_or_else(|| Error::param("focal_plane", "Not enough stars for the surfaces"))?;
    if !p.prefix.is_empty() {
        write_surface(e, &format!("{}_fwhm.fit", p.prefix), &plane.fwhm_norm, w, h, &img.meta)?;
        write_surface(e, &format!("{}_ell.fit", p.prefix), &plane.ell_norm, w, h, &img.meta)?;
        write_surface(e, &format!("{}_theta.fit", p.prefix), &plane.theta_norm, w, h, &img.meta)?;
    }
    Ok(Outcome {
        messages: vec![format!(
            "Focal plane: {} star(s), FWHM {:.3} to {:.3} um, ellipticity {:.4} to {:.4}",
            xs.len(),
            plane.fwhm_range.0,
            plane.fwhm_range.1,
            plane.ell_range.0,
            plane.ell_range.1
        )],
        data: Some(json!({
            "stars": xs.len(),
            "fwhm_range": [plane.fwhm_range.0, plane.fwhm_range.1],
            "ell_range": [plane.ell_range.0, plane.ell_range.1],
        })),
    })
}

fn exec_field_curvature(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SurfaceParams = de(v)?;
    let img = e.image()?.clone();
    let (w, h) = (img.width(), img.height());
    if p.catalog.is_empty() {
        return Err(Error::param("field_curvature", "The mosaic needs the star shapes: pass -catalog=x,y,a,b[,theta]"));
    }
    let (xs, ys, a, b, _th) = read_shapes(&e.resolve(&p.catalog), "field_curvature")?;
    if xs.len() < 4 {
        return Err(Error::param("field_curvature", "The mosaic needs at least four stars"));
    }
    let map = field_curvature_mosaic(&xs, &ys, &a, &b, p.pixel, w, h, p.deg);
    if !p.prefix.is_empty() {
        write_surface(e, &format!("{}.fit", p.prefix), &map, w, h, &img.meta)?;
    }
    Ok(Outcome {
        messages: vec![format!("Field curvature: {} star(s) in a {} cell mosaic", xs.len(), p.deg)],
        data: Some(json!({ "stars": xs.len(), "grid": p.deg })),
    })
}

fn exec_tilt(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?.clone();
    let (w, h) = (img.width(), img.height());
    let f_number = p.focal / p.aperture;

    let (xs, ys, fwhm_um): (Vec<f64>, Vec<f64>, Vec<f64>) = if p.catalog.is_empty() {
        let data = img.data().to_vec();
        let stars = detect_stars_hq(&data, w, h, img.channels(), -1);
        let limited: Vec<_> = stars.iter().take(p.stars).collect();
        let xs = limited.iter().map(|s| f64::from(s.x)).collect::<Vec<_>>();
        let ys = limited.iter().map(|s| f64::from(s.y)).collect::<Vec<_>>();
        // The detector reports the half width at half maximum; the reference measures the two
        // second moments, so the width here is twice that radius.
        let fw = limited.iter().map(|s| 2.0 * f64::from(s.radius) * p.pixel).collect::<Vec<_>>();
        (xs, ys, fw)
    } else {
        let path = e.resolve(&p.catalog);
        let (xs, ys, ab) = read_catalog(&path)?;
        let n = xs.len();
        let fw = (0..n).map(|i| 2.3548200450309493 * (ab[i] * ab[n + i]).sqrt() * p.pixel).collect::<Vec<_>>();
        (xs, ys, fw)
    };

    if xs.len() < 15 {
        return Err(Error::param("tilt_analysis", format!("The tilt analysis needs at least 15 stars, the frame gave {}", xs.len())));
    }
    let fit: TiltFit = fit_tilt_paraboloid(&xs, &ys, &fwhm_um, f_number, p.sigma, 5)
        .ok_or_else(|| Error::param("tilt_analysis", "The paraboloid fit did not converge on this frame"))?;

    if !p.plane.is_empty() || p.save {
        let plane = tilt_plane(fit.p, fit.q, fit.r, w, h, 64);
        let mut out = astrot_core::Image::filled(w, h, 1, 0.0)?;
        out.data_mut().copy_from_slice(&plane);
        out.meta = img.meta.clone();
        if p.save {
            *e.image_mut()? = out.clone();
        }
        if !p.plane.is_empty() {
            let path = e.resolve(&p.plane);
            astrot_io::save(&path, &out, &astrot_io::SaveOptions::default())?;
        }
    }

    let corner = |x: f64, y: f64| fit.p * x + fit.q * y + fit.r;
    let (cw, ch) = (w as f64 - 1.0, h as f64 - 1.0);
    Ok(Outcome {
        messages: vec![format!(
            "Sensor tilt: p={:.4} um/px, q={:.4} um/px, r={:.4} um, baseline {:.3} um, {} star(s), rms {:.4}{}",
            fit.p,
            fit.q,
            fit.r,
            fit.fwhm_baseline,
            fit.n_used,
            fit.rms_residual,
            if fit.well_defined { "" } else { " (plane fallback, no paraboloid)" }
        )],
        data: Some(json!({
            "p": fit.p,
            "q": fit.q,
            "r": fit.r,
            "fwhm_baseline": fit.fwhm_baseline,
            "rms_residual": fit.rms_residual,
            "n_used": fit.n_used,
            "well_defined": fit.well_defined,
            "f_number": f_number,
            "corners": [corner(0.0, 0.0), corner(cw, 0.0), corner(0.0, ch), corner(cw, ch)],
            "stars": xs.len(),
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "tilt_analysis",
            aliases: &[],
            usage: "tilt_analysis -pixel=3.76 -focal=750 -aperture=150 [-sigma=2.5] [-thresh=5] [-stars=1000] [-catalog=list.csv] [-plane=out.fit] [-save]",
            summary: "Image Peeker: fit the defocus paraboloid of the sensor from the widths of the stars",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: true,
            parse: parse_tilt,
            exec: exec_tilt,
            params: &[],
        },
        CommandSpec {
            name: "focal_plane",
            aliases: &[],
            usage: "focal_plane -pixel=3.76 -catalog=stars.csv [-deg=3] [-coarse=128] [-prefix=out]",
            summary: "Image Peeker: the smooth surfaces of width, ellipticity and orientation of the focal plane",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: false,
            parse: |a| parse_surface("focal_plane", a),
            exec: exec_focal_plane,
            params: &[],
        },
        CommandSpec {
            name: "field_curvature",
            aliases: &[],
            usage: "field_curvature -pixel=3.76 -grid=4 -catalog=stars.csv [-prefix=out]",
            summary: "Image Peeker: the median width of the stars in every cell of a mosaic",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: false,
            parse: |a| parse_surface("field_curvature", a),
            exec: exec_field_curvature,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-tilt-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn catalog(dir: &std::path::Path, p: f64, q: f64, r: f64, base: f64) -> std::path::PathBuf {
        // A grid of twenty by twenty stars whose widths follow the plane exactly.
        let mut text = String::from("x,y,a,b\n");
        for iy in 0..20 {
            for ix in 0..20 {
                let x = 10.0 + 5.0 * ix as f64;
                let y = 10.0 + 5.0 * iy as f64;
                let d = (p * x + q * y + r) / 4.0;
                let fw = (base * base + d * d).sqrt();
                let a = fw / 2.3548200450309493;
                text.push_str(&format!("{x},{y},{a},{a}\n"));
            }
        }
        let path = dir.join("stars.csv");
        std::fs::write(&path, text).expect("the catalogue");
        path
    }

    #[test]
    fn the_plane_of_a_catalogue_is_recovered() {
        let dir = scratch("plane");
        let path = catalog(&dir, 0.02, -0.01, 1.5, 2.0);
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::filled(128, 128, 1, 0.0).expect("the frame"));
        let line = format!("tilt_analysis -pixel=1 -focal=400 -aperture=100 -catalog={} -plane=plane.fit", path.display());
        let out = e.exec_line(&line).expect("the tilt");
        let data = out.data.clone().unwrap_or(Value::Null);
        let p = data.get("p").and_then(Value::as_f64).unwrap_or(0.0);
        let q = data.get("q").and_then(Value::as_f64).unwrap_or(0.0);
        let r = data.get("r").and_then(Value::as_f64).unwrap_or(0.0);
        assert!((p - 0.02).abs() < 1e-4, "p {p}");
        assert!((q + 0.01).abs() < 1e-4, "q {q}");
        assert!((r - 1.5).abs() < 1e-3, "r {r}");
        assert!(data.get("well_defined").and_then(Value::as_bool).unwrap_or(false));
        assert!(dir.join("plane.fit").exists());
    }

    #[test]
    fn a_frame_without_stars_is_refused() {
        let dir = scratch("empty");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::filled(64, 64, 1, 0.1).expect("the frame"));
        let err = e.exec_line("tilt_analysis -pixel=3.76 -focal=750 -aperture=150").expect_err("no star");
        assert!(format!("{err}").contains("at least 15"), "{err}");
    }

    #[test]
    fn the_physical_parameters_are_required() {
        let dir = scratch("params");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::filled(32, 32, 1, 0.1).expect("the frame"));
        assert!(e.exec_line("tilt_analysis -focal=750 -aperture=150").is_err());
        assert!(e.exec_line("tilt_analysis -pixel=3.76 -aperture=150").is_err());
        assert!(e.exec_line("tilt_analysis -pixel=3.76 -focal=750 -aperture=0").is_err());
        assert!(e.exec_line("tilt_analysis -pixel=3.76 -focal=750 -aperture=150 -sigma=0").is_err());
        assert!(e.exec_line("tilt_analysis -pixel=3.76 -focal=750 -aperture=150 -stars=5").is_err());
    }
}
