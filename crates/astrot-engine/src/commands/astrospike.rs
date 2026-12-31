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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use astrot_ops::spikes::{DEFAULT_PLACED_STAR, SpikeConfig, SpikeStar};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The light above the background at which the extent of a fitted star is read, on the 0..1
/// scale: the window its centre is looked for in and the reach two detections of it share.
const SIZE_LEVEL: f64 = 0.1;

/// The longest side the detection works on: a larger frame is binned down to it first (the
/// stars that get spikes are far larger than a binned pixel, and the fits stay fast).
const DETECT_SIDE: usize = 4096;

/// `findstar` on the luminance of the image as it is, binned to [`DETECT_SIDE`]: the fitted
/// stars with their centre in image pixels, and the binning factor.
pub(crate) fn luminance_fits(img: &Image) -> (Vec<(f32, f32, astrot_register::PsfStar)>, usize) {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if w == 0 || h == 0 || c == 0 {
        return (Vec::new(), 1);
    }
    let planes: Vec<&[f32]> = img.planes().collect();
    let lum = |i: usize| if c >= 3 { 0.2126 * planes[0][i] + 0.7152 * planes[1][i] + 0.0722 * planes[2][i] } else { planes[0][i] };
    let f = w.max(h).div_ceil(DETECT_SIDE).max(1);
    let (bw, bh) = (w / f, h / f);
    if bw < 8 || bh < 8 {
        return (Vec::new(), f);
    }
    let binned: Vec<f32> = crate::parx::collect_range(bw * bh, |i| {
        let (x0, y0) = ((i % bw) * f, (i / bw) * f);
        let mut sum = 0.0f32;
        for y in y0..y0 + f {
            for x in x0..x0 + f {
                sum += lum(y * w + x);
            }
        }
        sum / (f * f) as f32
    });
    let Ok(mut grey) = Image::from_planar(bw, bh, 1, binned) else {
        return (Vec::new(), f);
    };
    grey.meta = img.meta.clone();
    grey.meta.plan_float = true;
    grey.meta.remove("BAYERPAT");
    let k = f as f32;
    let fits = super::stars::findstar_fits(&grey, Some(0), &astrot_register::FinderParams::default());
    (fits.into_iter().map(|(x, y, s)| ((x + 0.5) * k - 0.5, (y + 0.5) * k - 0.5, s)).collect(), f)
}

/// The centre of the core of a star found at (`x`, `y`) with radius `r`: the centroid of the
/// pixels above the half light between the darkest and the brightest pixel of a window of half
/// the radius, weighted by their light above that level, taken twice. The fit of a burnt star
/// reads only its wings, which halos and neighbours pull aside; the core is where the spikes
/// start. The centre moves by half the radius at most.
fn core_centre(lum: &dyn Fn(usize) -> f32, w: usize, h: usize, x: f32, y: f32, r: f32) -> (f32, f32) {
    let reach = (r * 0.5).max(3.0);
    let (mut cx, mut cy) = (x, y);
    for _ in 0..2 {
        let (x0, x1) = ((cx - reach).floor().max(0.0) as usize, ((cx + reach).ceil() as usize).min(w - 1));
        let (y0, y1) = ((cy - reach).floor().max(0.0) as usize, ((cy + reach).ceil() as usize).min(h - 1));
        if x0 > x1 || y0 > y1 {
            break;
        }
        let (mut top, mut low) = (f32::MIN, f32::MAX);
        for yy in y0..=y1 {
            for xx in x0..=x1 {
                let v = lum(yy * w + xx);
                top = top.max(v);
                low = low.min(v);
            }
        }
        let half = low + 0.5 * (top - low);
        let (mut sx, mut sy, mut sw) = (0.0f64, 0.0f64, 0.0f64);
        for yy in y0..=y1 {
            for xx in x0..=x1 {
                let v = lum(yy * w + xx);
                if v >= half {
                    let k = f64::from(v - half) + 1e-6;
                    sx += xx as f64 * k;
                    sy += yy as f64 * k;
                    sw += k;
                }
            }
        }
        if sw <= 0.0 {
            break;
        }
        (cx, cy) = ((sx / sw) as f32, (sy / sw) as f32);
    }
    let (dx, dy) = (cx - x, cy - y);
    let d = (dx * dx + dy * dy).sqrt();
    let limit = (r * 0.5).max(1.0);
    if d > limit { (x + dx * limit / d, y + dy * limit / d) } else { (cx, cy) }
}

/// The stars AstroSpike draws on, from two searches on the image as it is.
///
/// `findstar` on the luminance gives the stars it can fit, so a cloud of nebula is background and
/// not a star; the centre of each is taken on its core. The fit loses stars that touch each
/// other or sit in the glow of a brighter one, and burnt stars it cannot fit; the cores grown
/// from their peaks (`core_stars`) keep them, and a core with no fitted star on it is added.
///
/// The size of every star is then measured the same way, as the area of its core above each
/// level of the Threshold slider (`measure_areas`): a large burnt star gets long spikes, a small
/// one short spikes, whatever the search that found it.
pub fn spike_stars(img: &Image) -> Vec<SpikeStar> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if w == 0 || h == 0 || c == 0 {
        return Vec::new();
    }
    let ((fits, f), cores) = std::thread::scope(|scope| {
        let cores = scope.spawn(|| astrot_ops::spikes::core_stars(img));
        let fits = luminance_fits(img);
        (fits, cores.join().unwrap_or_default())
    });
    let planes: Vec<&[f32]> = img.planes().collect();
    let lum = |i: usize| if c >= 3 { 0.2126 * planes[0][i] + 0.7152 * planes[1][i] + 0.0722 * planes[2][i] } else { planes[0][i] };
    let mut stars: Vec<SpikeStar> = crate::parx::map_collect(&fits[..], |(x, y, s)| {
        let sigma = (s.fwhmx + s.fwhmy) * 0.5 / astrot_register::psf::TWO_SQRT_2_LOG2 * f as f64;
        let radius = sigma * (2.0 * (1.0 + s.a.max(0.0) / SIZE_LEVEL).ln()).sqrt();
        let (x, y) = core_centre(&lum, w, h, *x, *y, radius as f32);
        SpikeStar {
            x,
            y,
            brightness: (s.b + s.a).clamp(0.0, 1.0) as f32,
            radius: radius.max(0.5) as f32,
            color: [255; 3],
            areas: [0; 11],
            manual: false,
        }
    });
    // A core and a fit are the same star when their centres (both on the core) nearly meet; the
    // cores no fit took are added, centred on their core like the fits.
    let largest = stars.iter().map(|s| s.radius).fold(0.0f32, f32::max);
    let mut places = astrot_core::near::Grid::new(24.0);
    stars.iter().for_each(|s| places.push(s.x.into(), s.y.into()));
    let extra: Vec<SpikeStar> = cores
        .iter()
        .filter(|core| {
            let reach = f64::from(0.15 * core.radius.max(largest)).max(3.0);
            !places.any(core.x.into(), core.y.into(), reach, |i| {
                let s = &stars[i];
                ((s.x - core.x).powi(2) + (s.y - core.y).powi(2)).sqrt() <= (0.15 * core.radius.max(s.radius)).max(3.0)
            })
        })
        .map(|core| {
            let (x, y) = core_centre(&lum, w, h, core.x, core.y, core.radius);
            SpikeStar { x, y, ..*core }
        })
        .collect();
    stars.extend(extra);
    astrot_ops::spikes::measure_areas(img, &mut stars);
    // A star with no core above the lowest level (found only by the fit, in a faint spot) keeps
    // no size and is dropped.
    stars.retain(|s| s.areas[0] > 0);
    for s in &mut stars {
        s.radius = (s.areas[0] as f32 / std::f32::consts::PI).sqrt().max(0.5);
    }
    astrot_ops::spikes::colour_stars(img, &mut stars);
    crate::parx::sort_stable(&mut stars[..], |a, b| crate::parx::cmp_nan_last(b.brightness * b.radius, a.brightness * a.radius));
    stars
}

/// One point of the canvas (`-add_star=x,y` or `-erase_star=x,y`).
fn parse_point(v: &str, key: &str) -> Result<[f32; 2]> {
    let (x, y) = v.split_once(',').ok_or_else(|| Error::param(key, format!("{key} needs x,y pixels, aborting.")))?;
    Ok([words::num(x, key)? as f32, words::num(y, key)? as f32])
}

/// The points of the canvas of the dialog: the stars placed by hand and the ones brushed away,
/// with the radius of a hand-placed star and the radius of the eraser.
#[derive(Debug, Clone, Copy)]
struct SpikeEdits {
    star_size: f32,
    erase_radius: f32,
}

impl Default for SpikeEdits {
    fn default() -> Self {
        // A placed star starts at DEFAULT_PLACED_STAR, the eraser at 20 pixels.
        Self { star_size: DEFAULT_PLACED_STAR, erase_radius: 20.0 }
    }
}

/// The `[x, y]` pairs of a canvas list (`add_stars` / `erase_stars`), in image pixels.
fn point_list(v: &Value, key: &str) -> Result<Vec<[f32; 2]>> {
    let mut out = Vec::new();
    let Some(list) = v.get(key) else { return Ok(out) };
    let Some(items) = list.as_array() else { return Ok(out) };
    for item in items {
        let pair = match item {
            Value::Array(a) if a.len() >= 2 => {
                let x = a[0].as_f64().ok_or_else(|| Error::param(key, format!("{key} needs x,y pixels, aborting.")))?;
                let y = a[1].as_f64().ok_or_else(|| Error::param(key, format!("{key} needs x,y pixels, aborting.")))?;
                [x as f32, y as f32]
            }
            Value::Object(_) => {
                let get = |k: &str| item.get(k).and_then(Value::as_f64);
                let (x, y) = (get("x"), get("y"));
                match (x, y) {
                    (Some(x), Some(y)) => [x as f32, y as f32],
                    _ => return Err(Error::param(key, format!("{key} needs x,y pixels, aborting."))),
                }
            }
            _ => return Err(Error::param(key, format!("{key} needs x,y pixels, aborting."))),
        };
        out.push(pair);
    }
    Ok(out)
}

/// `-key=value` options of the dialog; unknown keys are rejected.
fn parse_astrospike(args: &[String]) -> Result<Value> {
    let mut p = SpikeConfig::default();
    let mut edits = SpikeEdits::default();
    let mut add: Vec<[f32; 2]> = Vec::new();
    let mut erase: Vec<[f32; 2]> = Vec::new();
    for a in args {
        let Some(opt) = a.strip_prefix('-') else {
            return Err(Error::param("arguments", format!("Unexpected argument {a}, aborting.")));
        };
        let (key, val) = opt.split_once('=').ok_or_else(|| Error::param("arguments", format!("{a} needs a value, aborting.")))?;
        let fin = |v: f64| -> Result<f32> {
            if !v.is_finite() {
                return Err(Error::param(key, format!("{key} must be a finite number, aborting.")));
            }
            Ok(v as f32)
        };
        match key {
            "threshold" => p.threshold = fin(words::num(val, key)?)?,
            "star_amount" => p.star_amount = fin(words::num(val, key)?)?,
            "min_star_size" => p.min_star_size = fin(words::num(val, key)?)?,
            "max_star_size" => p.max_star_size = fin(words::num(val, key)?)?,
            "quantity" => p.quantity = fin(words::num(val, key)?)?,
            "length" => p.length = fin(words::num(val, key)?)?,
            "global_scale" => p.global_scale = fin(words::num(val, key)?)?,
            "angle" => p.angle = fin(words::num(val, key)?)?,
            "intensity" => p.intensity = fin(words::num(val, key)?)?,
            "spike_width" => p.spike_width = fin(words::num(val, key)?)?,
            "color_saturation" => p.color_saturation = fin(words::num(val, key)?)?,
            "hue_shift" => p.hue_shift = fin(words::num(val, key)?)?,
            "secondary_intensity" => p.secondary_intensity = fin(words::num(val, key)?)?,
            "secondary_length" => p.secondary_length = fin(words::num(val, key)?)?,
            "secondary_offset" => p.secondary_offset = fin(words::num(val, key)?)?,
            "soft_flare_intensity" => p.soft_flare_intensity = fin(words::num(val, key)?)?,
            "soft_flare_size" => p.soft_flare_size = fin(words::num(val, key)?)?,
            "halo" => p.enable_halo = words::boolean(val, key)?,
            "halo_intensity" => p.halo_intensity = fin(words::num(val, key)?)?,
            "halo_scale" => p.halo_scale = fin(words::num(val, key)?)?,
            "halo_width" => p.halo_width = fin(words::num(val, key)?)?,
            "halo_blur" => p.halo_blur = fin(words::num(val, key)?)?,
            "halo_saturation" => p.halo_saturation = fin(words::num(val, key)?)?,
            "rainbow" => p.enable_rainbow = words::boolean(val, key)?,
            "rainbow_spikes" => p.rainbow_spikes = words::boolean(val, key)?,
            "rainbow_intensity" => p.rainbow_intensity = fin(words::num(val, key)?)?,
            "rainbow_frequency" => p.rainbow_frequency = fin(words::num(val, key)?)?,
            "rainbow_length" => p.rainbow_length = fin(words::num(val, key)?)?,
            "star_size" => edits.star_size = fin(words::num(val, key)?)?,
            "erase_radius" => edits.erase_radius = fin(words::num(val, key)?)?,
            "add_star" => add.push(parse_point(val, key)?),
            "erase_star" => erase.push(parse_point(val, key)?),
            _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
        }
    }
    let mut v = ser(&p)?;
    if let Some(map) = v.as_object_mut() {
        map.insert("add_stars".into(), serde_json::json!(add));
        map.insert("erase_stars".into(), serde_json::json!(erase));
        map.insert("star_size".into(), serde_json::json!(edits.star_size));
        map.insert("erase_radius".into(), serde_json::json!(edits.erase_radius));
    }
    Ok(v)
}

fn exec_astrospike(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SpikeConfig = de(v)?;
    let mut edits = SpikeEdits::default();
    if let Some(size) = v.get("star_size").and_then(Value::as_f64) {
        edits.star_size = size as f32;
    }
    if let Some(r) = v.get("erase_radius").and_then(Value::as_f64) {
        edits.erase_radius = r as f32;
    }
    let add = point_list(v, "add_stars")?;
    let erase = point_list(v, "erase_stars")?;
    let placed: Vec<(f32, f32, f32)> = crate::parx::map_collect(&add[..], |[x, y]| (*x, *y, edits.star_size));
    let erased: Vec<(f32, f32)> = crate::parx::map_collect(&erase[..], |[x, y]| (*x, *y));
    let detected = spike_stars(e.image()?);
    let drawn = astrot_ops::spikes::apply_with_edits(e.image_mut()?, &p, &detected, &placed, &erased, edits.erase_radius)?;
    if drawn == 0 {
        if add.is_empty() {
            return Err(Error::param("astrospike", "no star passed the threshold and size filters; the image is unchanged, aborting."));
        }
        return Err(Error::param("astrospike", "no star left to draw: the placed stars were erased or fall outside the image, aborting."));
    }
    Ok(Outcome::msg(format!("AstroSpike: diffraction spikes drawn on {drawn} star(s)")))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "astrospike",
        aliases: &["spikes", "diffraction"],
        usage: "astrospike [-threshold=1..100] [-star_amount=] [-min_star_size=] [-max_star_size=] [-add_star=x,y] [-erase_star=x,y] [-star_size=] [-erase_radius=] \
                [-quantity=] [-length=] [-global_scale=] [-angle=] [-intensity=] [-spike_width=] \
                [-color_saturation=] [-hue_shift=] \
                [-secondary_intensity=] [-secondary_length=] [-secondary_offset=] \
                [-soft_flare_intensity=] [-soft_flare_size=] \
                [-halo=on|off] [-halo_intensity=] [-halo_scale=] [-halo_width=] [-halo_blur=] [-halo_saturation=] \
                [-rainbow=on|off] [-rainbow_spikes=on|off] [-rainbow_intensity=] [-rainbow_frequency=] [-rainbow_length=]",
        summary: "AstroSpike: detect the stars and draw diffraction spikes, glow, halo and rainbow over the image",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_astrospike,
        exec: exec_astrospike,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_the_dialog_options() {
        let v = parse_astrospike(&args(&["-quantity=6", "-length=250", "-angle=30", "-halo=on", "-rainbow=off", "-star_amount=40"]))
            .unwrap_or_default();
        let p: SpikeConfig = serde_json::from_value(v).unwrap_or_default();
        assert_eq!(p.quantity, 6.0);
        assert_eq!(p.length, 250.0);
        assert_eq!(p.angle, 30.0);
        assert!(p.enable_halo);
        assert!(!p.enable_rainbow);
        assert_eq!(p.star_amount, 40.0);
    }

    #[test]
    fn defaults_match_the_window() {
        let v = parse_astrospike(&args(&[])).unwrap_or_default();
        let p: SpikeConfig = serde_json::from_value(v).unwrap_or_default();
        assert_eq!(p, SpikeConfig::default());
        assert_eq!(p.threshold, 100.0);
        assert_eq!(p.quantity, 4.0);
        assert_eq!(p.angle, 45.0);
        assert_eq!(p.secondary_offset, 45.0);
    }

    /// The canvas of the dialog: `-add_star=` / `-erase_star=` are parsed into the lists the
    /// renderer takes, with the size of a hand-placed star and the eraser radius.
    #[test]
    fn the_canvas_points_are_parsed_into_the_renderer_lists() {
        let v =
            parse_astrospike(&args(&["-add_star=12,34", "-add_star=5.5,6.5", "-erase_star=40,20", "-star_size=27", "-erase_radius=33"]))
                .expect("the canvas options");
        assert_eq!(v["add_stars"], serde_json::json!([[12.0, 34.0], [5.5, 6.5]]));
        assert_eq!(v["erase_stars"], serde_json::json!([[40.0, 20.0]]));
        assert_eq!(v["star_size"], serde_json::json!(27.0));
        assert_eq!(v["erase_radius"], serde_json::json!(33.0));
        // The defaults are the sliders of the window (Size 20, Erase 20).
        let v = parse_astrospike(&args(&[])).expect("the defaults");
        assert_eq!(v["star_size"], serde_json::json!(20.0));
        let v = parse_astrospike(&args(&["-star_size=4"])).expect("a small brush");
        assert_eq!(v["star_size"], serde_json::json!(4.0));
        assert_eq!(v["erase_radius"], serde_json::json!(20.0));
        // A malformed point is an argument error, not a silent skip.
        assert!(parse_astrospike(&args(&["-add_star=12"])).is_err());
        assert!(parse_astrospike(&args(&["-add_star=a,b"])).is_err());
    }

    /// A star placed on the canvas is drawn even when the detection finds nothing, and erasing
    /// the only star of the frame leaves the image unchanged (the command says so).
    #[test]
    fn the_edits_of_the_canvas_reach_the_renderer() {
        let dir = std::env::temp_dir().join(format!("astrot_astrospike_edits_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let img = astrot_core::Image::filled(64, 64, 3, 0.02).unwrap_or_else(|_| unreachable!());
        astrot_io::save(dir.join("flat.fit"), &img, &astrot_io::SaveOptions::default()).expect("the flat frame");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.exec_line("load flat").expect("the frame loads");
        let p = serde_json::json!({ "add_stars": [[32.0, 32.0]], "intensity": 1.0, "soft_flare_intensity": 0.0 });
        let out = e.exec_json("astrospike", &p).expect("the placed star is drawn");
        assert!(out.messages.join("\n").contains("drawn on 1 star"), "{:?}", out.messages);
        // The ray that leaves the placed star is drawn.
        let after = e.image().expect("the document").clone();
        let ray = after.get((32.0f64 + 6.0 * 0.707) as usize, (32.0f64 + 6.0 * 0.707) as usize, 0).unwrap_or(0.0);
        assert!(ray > 0.1, "the ray of the placed star is drawn: {ray}");
        // A star placed where a stroke of the eraser is: it is drawn, the eraser acts on the
        // detected stars (the canvas takes placed stars off its list when it erases them).
        e.exec_line("load flat").expect("the frame loads again");
        let p = serde_json::json!({ "add_stars": [[32.0, 32.0]], "erase_stars": [[32.0, 32.0]], "erase_radius": 10.0, "intensity": 1.0, "soft_flare_intensity": 0.0 });
        e.exec_json("astrospike", &p).expect("the placed star is drawn over the erased spot");
        let after = e.image().expect("the document").clone();
        let ray = after.get((32.0f64 + 6.0 * 0.707) as usize, (32.0f64 + 6.0 * 0.707) as usize, 0).unwrap_or(0.0);
        assert!(ray > 0.1, "the ray of the star placed on the erased spot is drawn: {ray}");
        // With nothing detected and nothing placed, the frame aborts instead of drawing nothing.
        e.exec_line("load flat").expect("the frame loads again");
        let p = serde_json::json!({ "erase_stars": [[32.0, 32.0]], "erase_radius": 10.0 });
        let err = e.exec_json("astrospike", &p).expect_err("no star to draw");
        assert!(err.to_string().contains("no star"), "{err}");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    /// A synthetic stretched frame: sky with a little noise, a bright cloud `(x, y, amplitude,
    /// width, height)` and Gaussian stars `(x, y, amplitude, sigma)` (an amplitude above the top
    /// burns the core).
    pub(super) fn frame(
        w: usize,
        h: usize,
        sky: f32,
        cloud: Option<(f32, f32, f32, f32, f32)>,
        stars: &[(f32, f32, f32, f32)],
    ) -> astrot_core::Image {
        let mut img = astrot_core::Image::filled(w, h, 3, sky).unwrap_or_else(|_| unreachable!());
        let mut seed = 12_345u32;
        for y in 0..h {
            for x in 0..w {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let mut v = sky + ((seed >> 16) as f32 / 65_536.0 - 0.5) * 0.02;
                if let Some((cx, cy, amp, sx, sy)) = cloud {
                    v += amp * (-((x as f32 - cx).powi(2) / (2.0 * sx * sx) + (y as f32 - cy).powi(2) / (2.0 * sy * sy))).exp();
                }
                for &(cx, cy, amp, s) in stars {
                    v += amp * (-((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)) / (2.0 * s * s)).exp();
                }
                for c in 0..3 {
                    let _ = img.set(x, y, c, v.clamp(0.0, 1.0));
                }
            }
        }
        img
    }

    /// The stars are found at their centre, a burnt large star is larger than a small sharp one
    /// of the same peak, and a bright cloud of nebula is not a star.
    #[test]
    fn findstar_gives_the_stars_and_not_the_clouds() {
        let stars = [(60.3, 60.6, 3.0, 6.0), (160.4, 60.2, 0.8, 1.5), (100.0, 150.0, 0.6, 2.0)];
        let img = frame(240, 220, 0.15, Some((180.0, 160.0, 0.55, 40.0, 12.0)), &stars);
        let found = super::spike_stars(&img);
        for (cx, cy, _, _) in stars {
            let best = found.iter().map(|s| ((s.x - cx).powi(2) + (s.y - cy).powi(2)).sqrt()).fold(f32::MAX, f32::min);
            assert!(best < 0.6, "star at ({cx}, {cy}) found {best:.2} px away: {found:?}");
        }
        assert!(!found.iter().any(|s| (s.x - 180.0).abs() < 15.0 && (s.y - 160.0).abs() < 15.0), "the cloud is a star: {found:?}");
        let near = |cx: f32| found.iter().find(|s| (s.x - cx).abs() < 2.0).copied().expect("found");
        let (big, small) = (near(60.3), near(160.4));
        assert!(big.radius > 3.0 * small.radius, "{big:?} {small:?}");
        assert_eq!(found[0], big, "the largest light comes first");
    }

    /// A star inside a bright cloud is found and keeps its own size; a linear frame (faint
    /// peaks) passes no threshold.
    #[test]
    fn stars_inside_clouds_and_linear_frames() {
        let img = frame(200, 200, 0.2, Some((100.0, 100.0, 0.45, 60.0, 20.0)), &[(100.0, 100.0, 0.25, 1.6)]);
        let found = super::spike_stars(&img);
        let star = found.iter().find(|s| (s.x - 100.0).abs() < 1.0 && (s.y - 100.0).abs() < 1.0).expect("the star in the cloud");
        assert!(star.radius < 6.0, "{star:?}");
        let linear = frame(120, 120, 0.004, None, &[(60.0, 60.0, 0.05, 1.5)]);
        assert!(astrot_ops::spikes::filter_stars(&super::spike_stars(&linear), 1.0).is_empty());
    }

    /// Two stars close together are two stars; a star cut by the edge is kept where it is; a
    /// burnt star with a neighbour inside its glow stays centred on its own core and the
    /// neighbour is found too; a lone hot pixel is no star.
    #[test]
    fn edge_cases_of_the_detection() {
        let stars =
            [(60.0, 60.0, 0.7, 2.0), (67.0, 60.0, 0.6, 2.0), (1.5, 140.0, 0.8, 2.5), (160.0, 120.0, 4.0, 7.0), (180.0, 120.0, 0.5, 1.8)];
        let mut img = frame(240, 200, 0.12, None, &stars);
        for c in 0..3 {
            let _ = img.set(120, 30, c, 1.0);
        }
        let found = super::spike_stars(&img);
        let at = |cx: f32, cy: f32, tol: f32| found.iter().find(|s| (s.x - cx).abs() < tol && (s.y - cy).abs() < tol).copied();
        assert!(at(60.0, 60.0, 1.0).is_some() && at(67.0, 60.0, 1.0).is_some(), "the close pair: {found:?}");
        let big = at(160.0, 120.0, 0.5).expect("the burnt star is centred on its core");
        assert!(at(180.0, 120.0, 1.0).is_some(), "the neighbour in the glow: {found:?}");
        assert!(big.radius > 10.0, "{big:?}");
        assert!(at(120.0, 30.0, 3.0).is_none(), "the hot pixel is a star: {found:?}");
        if let Some(edge) = at(1.5, 140.0, 3.0) {
            assert!(edge.x < 4.0, "{edge:?}");
        }
    }

    #[test]
    fn rejects_unknown_and_malformed_options() {
        let err = |s: &str| parse_astrospike(&args(&[s])).is_err();
        assert!(err("-nope=1"));
        assert!(err("-angle"));
        assert!(err("-angle=abc"));
        assert!(err("-angle=inf"));
        assert!(err("-halo=maybe"));
        assert!(!err("-halo=on"));
    }
}
