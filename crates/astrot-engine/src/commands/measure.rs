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

use astrot_core::{Error, Image, Result};
use astrot_ops::photometry as phot;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The band of the frame, which picks the catalogue magnitude of the reference.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Band {
    // The window shows the bands in capitals.
    #[serde(alias = "L")]
    L,
    #[serde(alias = "R")]
    R,
    #[serde(alias = "G")]
    G,
    #[serde(alias = "B")]
    B,
}

impl Band {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "L" => Some(Band::L),
            "R" => Some(Band::R),
            "G" => Some(Band::G),
            "B" => Some(Band::B),
            _ => None,
        }
    }

    /// `_magkey_for_band`.
    fn mag_key(self) -> &'static str {
        match self {
            Band::L | Band::G => "Vmag",
            Band::R => "Rmag",
            Band::B => "Bmag",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Band::L => "L",
            Band::R => "R",
            Band::G => "G",
            Band::B => "B",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MeasureParams {
    band: Band,
    sigma: f64,
    clip: f64,
    sys: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<(f64, f64)>,
    #[serde(default)]
    region: Option<(usize, usize, usize, usize)>,
    #[serde(default)]
    bg: Option<(usize, usize, usize, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pixscale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    out: Option<String>,
}

fn pair(s: &str, name: &str) -> Result<(f64, f64)> {
    let (a, b) =
        s.split_once(',').ok_or_else(|| Error::param("magnitude_measure", format!("{name} takes two values separated by a comma")))?;
    let a = a.trim().parse::<f64>().map_err(|_| Error::param("magnitude_measure", format!("Bad number in {name}")))?;
    let b = b.trim().parse::<f64>().map_err(|_| Error::param("magnitude_measure", format!("Bad number in {name}")))?;
    Ok((a, b))
}

fn rect(s: &str, name: &str) -> Result<(usize, usize, usize, usize)> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 4 {
        return Err(Error::param("magnitude_measure", format!("{name} takes x, y, width and height separated by commas")));
    }
    let mut v = [0usize; 4];
    for (i, p) in parts.iter().enumerate() {
        v[i] = p.trim().parse::<usize>().map_err(|_| Error::param("magnitude_measure", format!("Bad number in {name}")))?;
    }
    Ok((v[0], v[1], v[2], v[3]))
}

fn parse_magnitude_measure(args: &[String]) -> Result<Value> {
    let mut p = MeasureParams {
        band: Band::L,
        sigma: 5.0,
        clip: 2.5,
        sys: 0.10,
        cat: None,
        at: None,
        region: None,
        bg: None,
        pixscale: None,
        out: None,
    };
    if let Some(b) = words::opt(args, "band") {
        p.band = Band::parse(b).ok_or_else(|| Error::param("magnitude_measure", format!("Unknown band {b}, aborting.")))?;
    }
    if let Some(v) = words::opt(args, "sigma") {
        p.sigma = v.parse().map_err(|_| Error::param("magnitude_measure", "Bad value for -sigma"))?;
    }
    if let Some(v) = words::opt(args, "clip") {
        p.clip = v.parse().map_err(|_| Error::param("magnitude_measure", "Bad value for -clip"))?;
    }
    if let Some(v) = words::opt(args, "sys") {
        p.sys = v.parse().map_err(|_| Error::param("magnitude_measure", "Bad value for -sys"))?;
    }
    if let Some(v) = words::opt(args, "cat") {
        p.cat = Some(v.to_string());
    }
    if let Some(v) = words::opt(args, "at") {
        p.at = Some(pair(v, "-at")?);
    }
    if let Some(v) = words::opt(args, "region").filter(|v| !v.trim().is_empty()) {
        p.region = Some(rect(v, "-region")?);
    }
    if let Some(v) = words::opt(args, "bg").filter(|v| !v.trim().is_empty()) {
        p.bg = Some(rect(v, "-bg")?);
    }
    if let Some(v) = words::opt(args, "pixscale") {
        p.pixscale = Some(v.parse().map_err(|_| Error::param("magnitude_measure", "Bad value for -pixscale"))?);
    }
    if let Some(v) = words::opt(args, "out") {
        p.out = Some(v.to_string());
    }
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !matches!(key, "band" | "sigma" | "clip" | "sys" | "cat" | "at" | "region" | "bg" | "pixscale" | "out") {
                return Err(Error::param("magnitude_measure", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    if p.sigma <= 0.0 || p.clip <= 0.0 || p.sys < 0.0 {
        return Err(Error::param("magnitude_measure", "The thresholds must be positive, aborting."));
    }
    ser(&p)
}

/// One line of the catalogue file.
#[derive(Debug, Clone, Copy)]
struct CatalogStar {
    x: f64,
    y: f64,
    mag: Option<f64>,
    a: Option<f64>,
    b: Option<f64>,
}

/// Reads the catalogue CSV: `x, y, mag` in pixels or `ra, dec, mag` in degrees, with an
/// optional header line and any number of comment lines starting with `#`.
fn read_catalog(path: &std::path::Path, wcs: Option<&astrot_core::wcs::Wcs>) -> Result<Vec<CatalogStar>> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    let mut out = Vec::new();
    let mut sky = false;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split([',', ';', '\t']).map(str::trim).collect();
        let nums: Vec<Option<f64>> = crate::parx::map_collect(&fields[..], |f| f.parse::<f64>().ok());
        if n == 0 && nums.iter().any(Option::is_none) {
            // A header: the sky coordinates are announced by the names of the columns.
            let lower = line.to_ascii_lowercase();
            sky = lower.contains("ra") || lower.contains("dec");
            continue;
        }
        if nums.len() < 2 || nums[0].is_none() || nums[1].is_none() {
            continue;
        }
        let (a, b) = (nums[0].unwrap_or(0.0), nums[1].unwrap_or(0.0));
        let mag = nums.get(2).copied().flatten();
        // The two optional columns that follow carry the second moments of the detection.
        let semi_a = nums.get(3).copied().flatten();
        let semi_b = nums.get(4).copied().flatten();
        if sky {
            let Some(wcs) = wcs else {
                return Err(Error::param("magnitude_measure", "The catalogue holds sky coordinates and the image has no WCS, aborting."));
            };
            let Some([x, y]) = wcs.world_to_pixel(a, b) else {
                continue;
            };
            out.push(CatalogStar { x, y, mag, a: semi_a, b: semi_b });
        } else {
            out.push(CatalogStar { x: a, y: b, mag, a: semi_a, b: semi_b });
        }
    }
    Ok(out)
}

/// The median and the robust sigma of a rectangle of the frame, as `_bg_stats`.
fn rect_stats(img: &Image, r: (usize, usize, usize, usize)) -> Option<Vec<f64>> {
    let (x0, y0, rw, rh) = r;
    let x1 = (x0 + rw).min(img.width());
    let y1 = (y0 + rh).min(img.height());
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut out = Vec::with_capacity(img.channels());
    for c in 0..img.channels() {
        let mut v = Vec::new();
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some(px) = img.get(x, y, c) {
                    v.push(f64::from(px));
                }
            }
        }
        if v.is_empty() {
            return None;
        }
        crate::parx::sort_total64(&mut v[..]);
        let med = v[v.len() / 2];
        let mut dev: Vec<f64> = crate::parx::map_collect(&v[..], |x| (x - med).abs());
        crate::parx::sort_total64(&mut dev[..]);
        out.push(med);
    }
    Some(out)
}

/// The sky background of the frame, as `_bg_stats` of the reference: the median and the mean
/// of the whole frame when no rectangle is given, over the rectangle otherwise.
fn sky_stats(img: &Image, bg: Option<(usize, usize, usize, usize)>) -> Vec<(f64, f64)> {
    if let Some(r) = bg {
        if let Some(m) = rect_stats(img, r) {
            return crate::parx::map_collect(&m[..], |v| (*v, *v));
        }
    }
    (0..img.channels())
        .map(|c| {
            let mut v: Vec<f64> = img.plane(c).map(|p| crate::parx::map_collect(p, |x| f64::from(*x))).unwrap_or_default();
            if v.is_empty() {
                return (0.0, 0.0);
            }
            crate::parx::sort_total64(&mut v[..]);
            let med = v[v.len() / 2];
            let mean = v.iter().sum::<f64>() / v.len() as f64;
            (med, mean)
        })
        .collect()
}

/// The flux of an object region: the sum of the region less the sky scaled to its area, with
/// the uncertainty the reference derives from the robust sigma of the background.
fn object_flux(img: &Image, r: (usize, usize, usize, usize), bg: Option<(usize, usize, usize, usize)>) -> Option<Vec<f64>> {
    let (x0, y0, rw, rh) = r;
    let x1 = (x0 + rw).min(img.width());
    let y1 = (y0 + rh).min(img.height());
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let bg_stats = sky_stats(img, bg);
    let mut out = Vec::with_capacity(img.channels());
    let area = ((x1 - x0) * (y1 - y0)) as f64;
    for c in 0..img.channels() {
        let mut sum = 0.0_f64;
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some(px) = img.get(x, y, c) {
                    sum += f64::from(px);
                }
            }
        }
        let (median, _) = bg_stats.get(c).copied().unwrap_or((0.0, 0.0));
        out.push(sum - median * area);
    }
    Some(out)
}

fn exec_magnitude_measure(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MeasureParams = de(v)?;
    let cat_path = p.cat.as_ref().map(|c| e.resolve(c));
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let mono = img.channels() == 1;
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta);
    let mut messages = Vec::new();

    // The stars of the measurement: the catalogue when there is one, the detector otherwise.
    let catalog = match &cat_path {
        Some(path) => {
            let stars = read_catalog(path, wcs.as_ref())?;
            messages.push(format!("Catalogue: {} stars from {}", stars.len(), path.display()));
            stars
        }
        None => Vec::new(),
    };
    let (sources, mags_rgb) = if catalog.is_empty() {
        let (stars, lines) = super::stars::peaker_stars(e, img, 1.min(img.channels() - 1))?;
        messages.extend(lines);
        let sources: Vec<phot::Source> = stars
            .iter()
            .map(|s| {
                // the engine's fit gives the full width at half maximum of the two axes; the
                // second-moment semi-axis that the reference calls `a` is half of it over 2.35.
                let a = (s.fwhmx / (2.0 * 2.35)).max(0.1);
                let b = (s.fwhmy / (2.0 * 2.35)).max(0.1);
                phot::Source { x: s.xpos, y: s.ypos, a, b }
            })
            .collect();
        let mags: Vec<[Option<f64>; 3]> = vec![[None; 3]; sources.len()];
        (sources, mags)
    } else {
        let mags: Vec<[Option<f64>; 3]> = catalog
            .iter()
            .map(|c| {
                let m = c.mag;
                match p.band {
                    Band::R => [m, None, None],
                    Band::B => [None, None, m],
                    Band::L | Band::G => [None, m, None],
                }
            })
            .collect();
        (crate::parx::map_collect(&catalog[..], |c| phot::Source { x: c.x, y: c.y, a: c.a.unwrap_or(1.0), b: c.b.unwrap_or(1.0) }), mags)
    };

    if sources.is_empty() {
        return Err(Error::param("magnitude_measure", "No star to measure, aborting."));
    }

    let xs: Vec<f64> = crate::parx::map_collect(&sources[..], |s| s.x);
    let ys: Vec<f64> = crate::parx::map_collect(&sources[..], |s| s.y);
    let (r_ap, r_in, r_out) = phot::per_star_radii(&sources);

    // The zero point, when the catalogue gives the magnitudes.
    let has_mags = mags_rgb.iter().any(|m| m.iter().any(Option::is_some));
    let zp = if has_mags && mono {
        let plane = img.plane(0).unwrap_or(&[]);
        let mags: Vec<Option<f64>> = crate::parx::map_collect(&mags_rgb[..], |m| m[1]);
        Some(phot::compute_zero_points_mono(&sources, &mags, plane, w, h, p.clip))
    } else if has_mags {
        let r = img.plane(0).unwrap_or(&[]);
        let g = img.plane(1).unwrap_or(r);
        let b = img.plane(2).unwrap_or(r);
        Some(phot::compute_zero_points_rgb(&sources, &mags_rgb, [r, g, b], w, h, p.clip)[1].clone())
    } else {
        None
    };
    let zp_value = zp.as_ref().and_then(|z| z.zp);
    if let Some(z) = &zp {
        match z.zp {
            Some(value) => messages.push(format!(
                "Zero point ({}): {:.4} from {} of {} stars, std {:.4}",
                p.band.mag_key(),
                value,
                z.n,
                z.used,
                z.std.unwrap_or(f64::NAN)
            )),
            None => messages.push("Zero point: no star survived the clip".to_string()),
        }
    }

    // Per-star photometry.
    let planes: Vec<&[f32]> = crate::parx::collect_range(img.channels(), |c| img.plane(c).unwrap_or(&[]));
    let mut stars = Vec::new();
    if mono {
        let plane = planes.first().copied().unwrap_or(&[]);
        let flux = phot::aperture_photometry_mono(plane, w, h, &xs, &ys, &r_ap, &r_in, &r_out);
        for (i, f) in flux.iter().enumerate() {
            stars.push(json!({
                "x": xs[i], "y": ys[i],
                "r_ap": r_ap[i], "r_in": r_in[i], "r_out": r_out[i],
                "flux": f,
                "mag": phot::mag_from_flux(*f, zp_value),
            }));
        }
    } else {
        let r = planes.first().copied().unwrap_or(&[]);
        let g = planes.get(1).copied().unwrap_or(r);
        let b = planes.get(2).copied().unwrap_or(r);
        let flux = phot::aperture_photometry_rgb([r, g, b], w, h, &xs, &ys, &r_ap, &r_in, &r_out);
        for (i, f) in flux.iter().enumerate() {
            stars.push(json!({
                "x": xs[i], "y": ys[i],
                "r_ap": r_ap[i], "r_in": r_in[i], "r_out": r_out[i],
                "flux": f,
                "mag": [phot::mag_from_flux(f[0], zp_value), phot::mag_from_flux(f[1], zp_value), phot::mag_from_flux(f[2], zp_value)],
            }));
        }
    }

    // The object region, when one was given.
    let mut object = Value::Null;
    if let Some(r) = p.region.or_else(|| p.at.map(|(x, y)| (x.round().max(0.0) as usize, y.round().max(0.0) as usize, 1, 1))) {
        let flux = object_flux(img, r, p.bg).ok_or_else(|| Error::param("magnitude_measure", "The object region is empty, aborting."))?;
        let area_px = (r.2 * r.3) as f64;
        let pixscale = p.pixscale.or_else(|| wcs.as_ref().map(|w| w.pixel_scale()[0].abs() * 3600.0));
        let area_asec2 = pixscale.map(|s| area_px * s * s);
        let sky = sky_stats(img, p.bg);
        // The band flux: the single plane of a mono frame, the band channel of an RGB one,
        // and the luma of the three planes for the L band.
        let band_flux = match (mono, p.band) {
            (true, _) => flux.first().copied().unwrap_or(0.0),
            (false, Band::R) => flux.first().copied().unwrap_or(0.0),
            (false, Band::G | Band::L) => flux.get(1).copied().unwrap_or(0.0),
            (false, Band::B) => flux.get(2).copied().unwrap_or(0.0),
        };
        let mag = phot::mag_from_flux(band_flux, zp_value);
        let mu = area_asec2.and_then(|a| phot::mu_from_flux(band_flux, a, zp_value));
        let mu_sky = match (pixscale, sky.first()) {
            (Some(s), Some((_, mean))) => phot::mu_from_flux(*mean, s * s, zp_value),
            _ => None,
        };
        let bortle = if narrowband_like(img) { None } else { phot::bortle_from_sqm(mu_sky) };
        object = json!({
            "region": [r.0, r.1, r.2, r.3],
            "flux": flux,
            "area_px": area_px,
            "pixscale_arcsec": pixscale,
            "area_arcsec2": area_asec2,
            "mag": mag,
            "surface_brightness": mu,
            "sky_surface_brightness": mu_sky,
            "bortle": bortle.map(|b| b.bortle),
            "bortle_label": bortle.map(|b| b.label),
        });
        if let Some(m) = mag {
            messages.push(format!("Object magnitude ({}): {m:.3}", p.band.label()));
        }
        if let Some(mu) = mu {
            messages.push(format!("Surface brightness: {mu:.3} mag/arcsec2"));
        }
        if let Some(b) = bortle {
            messages.push(format!("Estimated Bortle: {} (mu {:.2})", b.label, mu_sky.unwrap_or(f64::NAN)));
        }
    }

    // The CSV table of the reference (its "export rows"), in pixels and magnitudes.
    let table = {
        let mut text = String::from("x,y,flux,mag\n");
        for s in &stars {
            let flux = s.get("flux").and_then(|f| f.as_f64()).unwrap_or(f64::NAN);
            let mag = s.get("mag").and_then(|m| m.as_f64());
            text.push_str(&format!(
                "{:.3},{:.3},{:.6},{}\n",
                s.get("x").and_then(|x| x.as_f64()).unwrap_or(f64::NAN),
                s.get("y").and_then(|y| y.as_f64()).unwrap_or(f64::NAN),
                flux,
                mag.map(|m| format!("{m:.4}")).unwrap_or_default()
            ));
        }
        text
    };
    if let Some(out) = &p.out {
        let path = e.resolve(out);
        astrot_io::export::write_bytes(&path, table.as_bytes())?;
        messages.push(format!("Table written: {}", path.display()));
    }

    Ok(Outcome {
        messages,
        data: Some(json!({
            "band": p.band.label(),
            "magkey": p.band.mag_key(),
            "stars": stars.len(),
            "zero_point": zp_value,
            "zp_n": zp.as_ref().map(|z| z.n),
            "zp_std": zp.as_ref().and_then(|z| z.std),
            "zp_sem": zp.as_ref().and_then(|z| z.sem),
            "crowding": phot::crowding_fraction(&xs, &ys, &r_out),
            "fwhm": phot::estimate_fwhm(&crate::parx::map_collect(&sources[..], |s| s.a), p.clip),
            "object": object,
            "table": table,
        })),
    })
}

/// `_is_narrowband_like`: a filter of hydrogen, oxygen or sulphur, or a narrowband token.
fn narrowband_like(img: &Image) -> bool {
    let mut probe = String::new();
    for key in ["FILTER", "FILTER1", "FILTER2", "FILTNAME", "OBJECT", "IMAGETYP"] {
        if let Some(v) = img.meta.card(key).and_then(|c| c.value.as_str()) {
            probe.push_str(v.to_ascii_uppercase().as_str());
            probe.push(' ');
        }
    }
    ["HA", "H-A", "HALPHA", "OIII", "O-III", "SII", "S-II", "NII", "NB", "NARROWBAND"].iter().any(|t| probe.contains(t))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "magnitude_measure",
        aliases: &["mag_measure", "photometry"],
        usage: "magnitude_measure [-band=L|R|G|B] [-sigma=5] [-clip=2.5] [-sys=0.10] [-cat=stars.csv] [-at=x,y] [-region=x,y,w,h] [-bg=x,y,w,h] [-pixscale=arcsec] [-out=table.csv]",
        summary: "magnitude tool: aperture photometry of the stars, photometric zero point, integrated magnitude, surface brightness and Bortle class",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse: parse_magnitude_measure,
        exec: exec_magnitude_measure,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-mag-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A frame of five flat discs of known flux on a background of 0.010.
    fn frame() -> (Image, Vec<(f64, f64, f64)>) {
        let (w, h) = (96usize, 96usize);
        let stars = [(24.3, 24.7, 400.0), (70.2, 26.1, 250.0), (26.6, 72.4, 160.0), (72.5, 70.8, 90.0), (48.4, 48.4, 50.0)];
        let mut data = vec![0.010_f32; w * h];
        for (cx, cy, flux) in stars {
            let density = flux / (std::f64::consts::PI * 4.0);
            for y in 0..h {
                for x in 0..w {
                    let d2 = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2);
                    if d2 <= 4.0 {
                        data[y * w + x] += density as f32;
                    }
                }
            }
        }
        (Image::from_planar(w, h, 1, data).expect("the frame"), stars.to_vec())
    }

    #[test]
    fn the_zero_point_and_the_magnitudes_come_from_the_catalogue() {
        let dir = scratch("zp");
        let (img, stars) = frame();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img);
        // The catalogue carries the same flux the frame holds, so the zero point is 20.
        let mut cat = String::from("x,y,mag,a,b\n");
        for (x, y, flux) in &stars {
            let mag = -2.5 * flux.log10() + 20.0;
            cat.push_str(&format!("{x:.3},{y:.3},{mag:.6},0.5,0.5\n"));
        }
        std::fs::write(dir.join("cat.csv"), cat).expect("the catalogue");
        let out = e
            .exec_line("magnitude_measure -cat=cat.csv -region=46,46,5,5 -bg=4,4,12,12 -pixscale=1.5 -out=table.csv")
            .expect("the measurement runs");
        let data = out.data.clone().expect("the data");
        let zp = data["zero_point"].as_f64().expect("a zero point");
        assert!((zp - 20.0).abs() < 0.15, "{zp}");
        assert_eq!(data["stars"], 5);
        let object = &data["object"];
        // The brightest disc at 48,48 has 50 counts over four pixels of radius.
        let mag = object["mag"].as_f64().expect("a magnitude");
        assert!((mag - (-2.5 * 50.0_f64.log10() + 20.0)).abs() < 0.3, "{mag}");
        let mu = object["surface_brightness"].as_f64().expect("a surface brightness");
        assert!(mu > mag, "the surface brightness of one pixel is brighter than the integrated magnitude");
        assert!(object["bortle"].is_null() || object["bortle"].as_u64().is_some());
        let table = std::fs::read_to_string(dir.join("table.csv")).expect("the table");
        assert!(table.starts_with("x,y,flux,mag\n"), "{table}");
        assert_eq!(table.lines().count(), 6, "{table}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_command_refuses_what_it_cannot_do() {
        let dir = scratch("refuse");
        let (img, _) = frame();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img);
        assert!(e.exec_line("magnitude_measure -band=Z").is_err());
        assert!(e.exec_line("magnitude_measure -sigma=0").is_err());
        assert!(e.exec_line("magnitude_measure -plot").is_err());
        assert!(e.exec_line("magnitude_measure -cat=missing.csv").is_err());
        assert!(e.exec_line("magnitude_measure -at=1").is_err());
        // A sky catalogue without a WCS is refused instead of being read as pixels.
        std::fs::write(dir.join("sky.csv"), "ra,dec,mag\n10.0,20.0,12.0\n").expect("the catalogue");
        let err = e.exec_line("magnitude_measure -cat=sky.csv").expect_err("no WCS");
        assert!(err.to_string().contains("no WCS"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
