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
use astrot_ops::pupil_psf::{self, PupilSpec, SpikeConfig, SpikeStar};
use astrot_register::sep;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SpikesParams {
    radius: f64,
    obstruction: f64,
    vanes: usize,
    vane_width: f64,
    rotation: f64,
    flux_min: f64,
    flux_max: f64,
    bscale_min: f64,
    bscale_max: f64,
    shrink_min: f64,
    shrink_max: f64,
    boost: f64,
    blur: f64,
    threshold: f64,
    /// 0 circular, 1 the segmented pupil
    #[serde(default)]
    aperture: i64,
    out: String,
}

fn parse_star_spikes(args: &[String]) -> Result<Value> {
    let allowed = [
        "radius",
        "obstruction",
        "vanes",
        "vane_width",
        "rotation",
        "flux_min",
        "flux_max",
        "bscale",
        "shrink",
        "boost",
        "blur",
        "threshold",
        "aperture",
        "out",
    ];
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !allowed.contains(&key) {
                return Err(Error::param("star_spikes", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    let mut p = SpikesParams {
        radius: 128.0,
        obstruction: 0.2,
        vanes: 4,
        vane_width: 4.0,
        rotation: 0.0,
        flux_min: 30.0,
        flux_max: 300.0,
        bscale_min: 10.0,
        bscale_max: 30.0,
        shrink_min: 1.0,
        shrink_max: 5.0,
        boost: 1.5,
        blur: 2.0,
        threshold: 5.0,
        aperture: 0,
        out: String::new(),
    };
    let num = |k: &str, p: &mut SpikesParams| -> Result<()> {
        let Some(v) = words::opt(args, k) else { return Ok(()) };
        let x: f64 = v.parse().map_err(|_| Error::param("star_spikes", format!("Bad value for -{k}")))?;
        match k {
            "radius" => p.radius = x,
            "obstruction" => p.obstruction = x,
            "vane_width" => p.vane_width = x,
            "rotation" => p.rotation = x,
            "flux_min" => p.flux_min = x,
            "flux_max" => p.flux_max = x,
            "boost" => p.boost = x,
            "blur" => p.blur = x,
            "threshold" => p.threshold = x,
            _ => {}
        }
        Ok(())
    };
    for k in ["radius", "obstruction", "vane_width", "rotation", "flux_min", "flux_max", "boost", "blur", "threshold"] {
        num(k, &mut p)?;
    }
    if let Some(v) = words::opt(args, "vanes") {
        p.vanes = v.parse().map_err(|_| Error::param("star_spikes", "Bad value for -vanes"))?;
    }
    if let Some(v) = words::opt(args, "bscale") {
        let (a, b) = v.split_once(',').ok_or_else(|| Error::param("star_spikes", "-bscale takes two values separated by a comma"))?;
        p.bscale_min = a.trim().parse().map_err(|_| Error::param("star_spikes", "Bad number in -bscale"))?;
        p.bscale_max = b.trim().parse().map_err(|_| Error::param("star_spikes", "Bad number in -bscale"))?;
    }
    if let Some(v) = words::opt(args, "shrink") {
        let (a, b) = v.split_once(',').ok_or_else(|| Error::param("star_spikes", "-shrink takes two values separated by a comma"))?;
        p.shrink_min = a.trim().parse().map_err(|_| Error::param("star_spikes", "Bad number in -shrink"))?;
        p.shrink_max = b.trim().parse().map_err(|_| Error::param("star_spikes", "Bad number in -shrink"))?;
    }
    if let Some(v) = words::opt(args, "aperture") {
        p.aperture = match v.to_ascii_lowercase().as_str() {
            "circular" | "0" => 0,
            "jwst" | "segmented" | "1" => 1,
            other => return Err(Error::param("aperture", format!("unknown aperture {other} (circular, jwst)"))),
        };
    }
    p.out = words::opt(args, "out").or_else(|| words::positionals(args).first().copied()).unwrap_or("").to_string();
    if p.radius < 1.0 || p.radius > 512.0 {
        return Err(Error::param("star_spikes", "The pupil radius is within 1 and 512 pixels, aborting."));
    }
    if !(0.0..0.99).contains(&p.obstruction) {
        return Err(Error::param("star_spikes", "The obstruction is within 0 and 0.99, aborting."));
    }
    if !(2..=8).contains(&p.vanes) {
        return Err(Error::param("star_spikes", "The number of vanes is within 2 and 8, aborting."));
    }
    if !(0.0..=50.0).contains(&p.vane_width) {
        return Err(Error::param("star_spikes", "The vane width is within 0 and 50 pixels, aborting."));
    }
    if p.flux_max <= p.flux_min || p.bscale_max < p.bscale_min || p.shrink_min <= 0.0 || p.shrink_min > p.shrink_max {
        return Err(Error::param("star_spikes", "The flux range, the gain range and the shrink range must rise, aborting."));
    }
    if p.blur < 0.1 || p.blur > 10.0 || p.boost < 0.1 || p.boost > 10.0 || p.threshold < 0.5 || p.threshold > 50.0 {
        return Err(Error::param(
            "star_spikes",
            "The blur, the boost and the threshold must stay within the ranges of the dialog, aborting.",
        ));
    }
    ser(&p)
}

/// Above this many stars the field is said to be crowded.
const WARN_LIMIT: usize = 1000;
/// At most this many pixels over the threshold, or the detection climbs the ladder.
const DETECT_BUDGET_PX: usize = 200_000;
const DETECT_LADDER: [f64; 6] = [7.0, 12.0, 25.0, 50.0, 100.0, 200.0];

/// `_detect_stars`: the stars of the unstretched frame and the threshold they were found at, the
/// requested one whenever it is affordable.
fn detect(lin: &[Vec<f32>], w: usize, h: usize, threshold: f64, flux_min: f64) -> Result<(Vec<SpikeStar>, f64)> {
    let data = pupil_psf::detection_plane(lin);
    let bkg = sep::Background::new(&data, w, h, None, sep::BackgroundOptions::default());
    let back = bkg.back();
    let sub: Vec<f32> = crate::parx::collect_range(w * h, |i| data[i] - back[i]);
    let rms = f64::from(bkg.globalrms);
    let over = |s: f64| {
        let cut = (s * rms) as f32;
        crate::parx::count(&sub[..], |v| *v > cut)
    };
    let mut sigma = threshold;
    if over(threshold) > DETECT_BUDGET_PX {
        let rungs: Vec<f64> = DETECT_LADDER.into_iter().filter(|s| *s > threshold).collect();
        sigma = rungs.iter().copied().find(|s| over(*s) <= DETECT_BUDGET_PX).or(rungs.last().copied()).unwrap_or(threshold);
    }
    sep::extract::reset_rand();
    let found = sep::extract(&sub, w, h, sigma as f32, sep::Noise::StdDev(rms), &sep::ExtractOptions::default()).map_err(|_| {
        Error::param("star_spikes", "Star detection failed: internal pixel buffer full. Increase detection threshold or minimum flux.")
    })?;
    let stars = found
        .iter()
        .filter(|s| f64::from(s.flux) >= flux_min && s.a.max(s.b) >= 1.0)
        .map(|s| SpikeStar { x: s.x as i64, y: s.y as i64, flux: f64::from(s.flux), a: f64::from(s.a), b: f64::from(s.b) })
        .collect();
    Ok((stars, sigma))
}

fn exec_star_spikes(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SpikesParams = de(v)?;
    let img = e.image()?.clone();
    let cfg = SpikeConfig {
        flux_min: p.flux_min,
        flux_max: p.flux_max,
        bscale_min: p.bscale_min,
        bscale_max: p.bscale_max,
        shrink_min: p.shrink_min,
        shrink_max: p.shrink_max,
        color_boost: p.boost,
        blur_sigma: p.blur,
    };
    let pupil = PupilSpec {
        size: 1024,
        radius: p.radius,
        obstruction: p.obstruction,
        vane_width: p.vane_width,
        num_vanes: p.vanes,
        rotation: p.rotation,
        segmented: p.aperture == 1,
    };
    let lin = pupil_psf::unstretched(&img);
    let (stars, sigma) = detect(&lin, img.width(), img.height(), p.threshold, p.flux_min)?;
    if stars.is_empty() {
        return Err(Error::param("star_spikes", "No star was found above the flux floor, aborting."));
    }
    let out = pupil_psf::render(&img, &lin, &stars, &pupil, &cfg)?;
    *e.image_mut()? = out;
    if !p.out.is_empty() {
        super::top_down::save_like_source(e, &p.out, e.image()?)?;
    }
    let shape = if pupil.segmented {
        format!("segmented pupil, rotation {:.1} deg", p.rotation)
    } else {
        format!(
            "pupil radius {} px, obstruction {:.2}, {} vanes of width {} px, rotation {:.1} deg",
            p.radius, p.obstruction, p.vanes, p.vane_width, p.rotation
        )
    };
    let mut messages = vec![format!("Diffraction spikes: {} star(s), {shape}", stars.len())];
    if sigma != p.threshold {
        messages.push(format!(
            "The stars were detected at {sigma} sigma: this field has too much faint signal over {} sigma to detect it quickly.",
            p.threshold
        ));
    }
    if stars.len() > WARN_LIMIT {
        // `_on_detected`: the threshold the reference suggests for a crowded field.
        let from = p.threshold.max(sigma);
        let suggested = (from * (stars.len() as f64 / WARN_LIMIT as f64).sqrt()).max(from + 1.0).min(50.0);
        messages.push(format!(
            "{} stars detected (limit {WARN_LIMIT}): a detection threshold of {suggested:.2} sigma reduces the clutter.",
            stars.len()
        ));
    }
    Ok(Outcome {
        messages,
        data: Some(json!({
            "stars": stars.len(),
            "sigma": sigma,
            "radius": p.radius,
            "obstruction": p.obstruction,
            "vanes": p.vanes,
            "vane_width": p.vane_width,
            "rotation": p.rotation,
            "boost": p.boost,
            "blur": p.blur,
            "threshold": p.threshold,
            "star_list": crate::parx::map_collect(&stars[..], |s| json!({
                "x": s.x, "y": s.y, "flux": s.flux, "a": s.a, "b": s.b,
            })),
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "star_spikes",
        aliases: &["diffraction_spikes"],
        usage: "star_spikes [-radius=128] [-obstruction=0.2] [-vanes=4] [-vane_width=4] [-rotation=0] [-flux_min=30] [-flux_max=300] [-bscale=10,30] [-shrink=1,5] [-boost=1.5] [-blur=2] [-threshold=5] [-aperture=circular|jwst] [-out=file.fit]",
        summary: "Diffraction Spikes: simulate the pupil of the telescope and add its spikes to every star",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse: parse_star_spikes,
        exec: exec_star_spikes,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-spikes-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_spikes_of_a_star_are_added() {
        let dir = scratch("add");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let mut img = Image::filled(96, 96, 1, 0.1).expect("the frame");
        for y in 0..96 {
            for x in 0..96 {
                let d2 = (x as f32 - 48.0).powi(2) + (y as f32 - 48.0).powi(2);
                // a little grain, the background mesh needs a spread
                let grain = 0.01 * (((x * 37 + y * 101) % 17) as f32 / 17.0);
                let _ = img.set(x, y, 0, 0.1 + grain + 0.85 * (-d2 / 12.0).exp());
            }
        }
        e.image = Some(img);
        let out = e.exec_line("star_spikes -radius=32 -vanes=4 -blur=1 -flux_min=1").expect("the spikes");
        assert!(out.messages[0].contains("1 star(s)"), "{}", out.messages[0]);
        // The frame keeps its size and its range.
        assert!(e.image().expect("the frame").data().iter().all(|v| (0.0..=1.0).contains(v)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_line_is_checked_against_the_ranges_of_the_dialog() {
        let dir = scratch("ranges");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::filled(16, 16, 1, 0.5).expect("the frame"));
        assert!(e.exec_line("star_spikes -radius=0").is_err());
        assert!(e.exec_line("star_spikes -radius=600").is_err());
        assert!(e.exec_line("star_spikes -obstruction=1").is_err());
        assert!(e.exec_line("star_spikes -vanes=1").is_err());
        assert!(e.exec_line("star_spikes -vanes=9").is_err());
        assert!(e.exec_line("star_spikes -blur=20").is_err());
        assert!(e.exec_line("star_spikes -threshold=0").is_err());
        assert!(e.exec_line("star_spikes -bscale=30,10").is_err());
        assert!(e.exec_line("star_spikes -shrink=5,1").is_err());
        assert!(e.exec_line("star_spikes -model=jwst").is_err());
        // A flat frame holds no star, and the command says so rather than inventing one.
        let err = e.exec_line("star_spikes -radius=32 -flux_min=5").expect_err("no star");
        assert!(format!("{err}").contains("No star"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
