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
use astrot_ops::peeker::{SipPolynomials, histogram};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SipGridParams {
    grid: usize,
    amplify: f64,
    pixel: f64,
    scale: f64,
    bins: usize,
    threshold: f64,
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = SipGridParams { grid: 10, amplify: 20.0, pixel: 3.76, scale: 1.0, bins: 30, threshold: 5.0 };
    for a in args {
        if !a.starts_with('-') {
            return Err(Error::param("astrometric_distortion", format!("Unexpected argument {a}, aborting.")));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "grid" => p.grid = words::int(words::opt(args, "grid").unwrap_or("10"), "grid")?.clamp(0, 200) as usize,
            "amplify" => p.amplify = words::num(words::opt(args, "amplify").unwrap_or("20"), "amplify")?,
            "pixel" => p.pixel = words::num(words::opt(args, "pixel").unwrap_or("3.76"), "pixel")?,
            "scale" => p.scale = words::num(words::opt(args, "scale").unwrap_or("1"), "scale")?,
            "bins" => p.bins = words::int(words::opt(args, "bins").unwrap_or("30"), "bins")?.clamp(1, 4096) as usize,
            "threshold" => p.threshold = words::num(words::opt(args, "threshold").unwrap_or("5"), "threshold")?,
            _ => return Err(Error::param("astrometric_distortion", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if p.grid < 2 {
        return Err(Error::param("astrometric_distortion", "-grid must be at least 2"));
    }
    if !(0.0..=200.0).contains(&p.amplify) {
        return Err(Error::param("astrometric_distortion", "-amplify runs from 0 to 200"));
    }
    if p.pixel <= 0.0 || !p.pixel.is_finite() || p.scale <= 0.0 || !p.scale.is_finite() {
        return Err(Error::param("astrometric_distortion", "-pixel and -scale must be positive"));
    }
    ser(&p)
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SipGridParams = de(v)?;
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let sip = SipPolynomials::from_cards(&img.meta.cards).ok_or_else(|| {
        Error::param("astrometric_distortion", "The frame has no SIP polynomials in its header: plate solve it first, or unwarp it")
    })?;
    let grid = sip.displacement_grid(w, h, p.grid);
    let mut max_pix: f64 = 0.0;
    for g in &grid {
        max_pix = max_pix.max(g.magnitude);
    }
    let stars = astrot_ops::pupil_psf::detect_stars(img, p.threshold as f32, 0.0, 0.0);
    let mut residuals_pix: Vec<f64> = Vec::with_capacity(stars.len());
    let mut samples: Vec<Value> = Vec::new();
    for s in &stars {
        let (dx, dy) = sip.at_point(f64::from(s.x), f64::from(s.y));
        let m = (dx * dx + dy * dy).sqrt();
        if m.is_finite() {
            residuals_pix.push(m);
            if samples.len() < 200 {
                samples.push(json!({ "x": s.x, "y": s.y, "dx_pix": dx, "dy_pix": dy, "micron": m * p.pixel }));
            }
        }
    }
    let residuals_arcsec: Vec<f64> = crate::parx::map_collect(&residuals_pix[..], |m| m * p.scale);
    let bins = histogram(&residuals_arcsec, p.bins);
    let mean = if residuals_arcsec.is_empty() { 0.0 } else { residuals_arcsec.iter().sum::<f64>() / residuals_arcsec.len() as f64 };
    let arrows: Vec<Value> = grid
        .iter()
        .map(|g| json!({ "x": g.x, "y": g.y, "dx": g.dx * p.amplify, "dy": g.dy * p.amplify, "magnitude": g.magnitude }))
        .collect();
    Ok(Outcome {
        messages: vec![format!(
            "SIP order {}, largest displacement {:.3} pixel(s), {} star(s), mean residual {:.4} arcsec",
            sip.order,
            max_pix,
            residuals_arcsec.len(),
            mean
        )],
        data: Some(json!({
            "order": sip.order,
            "grid": arrows,
            "amplify": p.amplify,
            "max_pixels": max_pix,
            "max_micron": max_pix * p.pixel,
            "stars": residuals_arcsec.len(),
            "residuals_arcsec": residuals_arcsec,
            "histogram": crate::parx::map_collect(&bins[..], |b| json!({ "left": b.left, "right": b.right, "count": b.count })),
            "star_samples": samples,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "astrometric_distortion",
        aliases: &[],
        usage: "astrometric_distortion [-grid=10] [-amplify=20] [-pixel=3.76] [-scale=1] [-bins=30] [-threshold=5]",
        summary: "Image Peeker: the SIP distortion grid, the star residuals and their histogram",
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
    use astrot_core::{Card, CardValue};

    fn engine(tag: &str, sip: bool) -> Engine {
        let dir = std::env::temp_dir().join(format!("astrot-sipgrid-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let mut e = Engine::new();
        e.cwd = dir;
        let mut img = astrot_core::Image::filled(64, 48, 1, 0.1).expect("the frame");
        for (cx, cy) in [(12usize, 10usize), (40, 20), (22, 36)] {
            for dy in 0..3 {
                for dx in 0..3 {
                    let _ = img.set(cx + dx, cy + dy, 0, 0.9);
                }
            }
        }
        if sip {
            for (k, v) in [("CRPIX1", 32.0), ("CRPIX2", 24.0), ("A_0_0", 0.0), ("A_2_0", 5e-5), ("B_0_2", -5e-5)] {
                img.meta.cards.push(Card::new(k, CardValue::Real(v), ""));
            }
        }
        e.image = Some(img);
        e
    }

    #[test]
    fn the_grid_is_reported() {
        let mut e = engine("grid", true);
        let out = e.exec_line("astrometric_distortion -grid=5 -pixel=4").expect("the grid");
        let data = out.data.clone().unwrap_or(Value::Null);
        assert_eq!(data["order"], json!(2));
        assert_eq!(data["grid"].as_array().map(Vec::len), Some(25));
        let max_pix = data["max_pixels"].as_f64().unwrap_or(0.0);
        // The left edge of the mesh sits 32 pixels from the reference column, the right edge 31.
        assert!((max_pix - 5e-5 * 32.0 * 32.0).abs() < 1e-9, "{max_pix}");
        assert!((data["max_micron"].as_f64().unwrap_or(0.0) - max_pix * 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_frame_without_sip_is_refused() {
        let mut e = engine("nosip", false);
        assert!(e.exec_line("astrometric_distortion").is_err());
        assert!(e.exec_line("astrometric_distortion -grid=1").is_err());
        assert!(e.exec_line("astrometric_distortion -amplify=300").is_err());
        assert!(e.exec_line("astrometric_distortion -pixel=0").is_err());
    }

    #[test]
    fn the_histogram_of_the_residuals_holds_every_bin() {
        let mut e = engine("hist", true);
        let out = e.exec_line("astrometric_distortion -grid=3 -bins=6").expect("the grid");
        let data = out.data.clone().unwrap_or(Value::Null);
        let hist = data["histogram"].as_array().cloned().unwrap_or_default();
        assert_eq!(hist.len(), 6);
        let total: u64 = hist.iter().filter_map(|b| b["count"].as_u64()).sum();
        assert_eq!(total as usize, data["stars"].as_u64().unwrap_or(0) as usize);
    }
}
