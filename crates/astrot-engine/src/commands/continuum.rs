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

//! The Continuum Subtraction: the photometry of the stars gives the scale `k` of the continuum
//! frame and `NB - Q k (continuum - background)` is the result, optionally stretched (see
//! [`super::continuum_photometry`]).
//!
//! Where the stars are too few to be measured, as in a starless pair alone, the frames become an
//! RGB composite (R = narrowband, G = B = continuum): the background is neutralised by a walking
//! dark-box pedestal, the red channel is matched to the green one, the stars there are balance the
//! colours, and `R - Q (G - median G)` is the result.

#![allow(clippy::needless_range_loop)] // the three channels are indexed together, as ChannelOps does

use astrot_core::{Error, Image, Result};
use astrot_stats::imstats::STATS_BASIC;
use astrot_stretch::auto::AutoStretchParams;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::continuum_photometry as photometry;
use super::statistics::image_statistics;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::words;
use crate::{Engine, Outcome};

/// What the starry pass learned, reapplied to the starless pair.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Recipe {
    Photometry(photometry::Calibration),
    Balance(Balance),
}

/// The colours balanced on the composite (`ContinuumSubtractRecipe`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Balance {
    pub pedestal: [f32; 3],
    pub rnorm_gain: f32,
    pub rnorm_offset: f32,
    pub wb_a: [f32; 3],
    pub wb_b: [f32; 3],
    pub green_median: f32,
}

#[derive(Debug, Serialize, Deserialize)]
struct Params {
    /// The continuum frame.
    file: String,
    #[serde(default = "q_default")]
    q: f64,
    /// `outputLinear`: false stretches the result.
    #[serde(default = "yes")]
    linear: bool,
    #[serde(default = "target_default")]
    target: f64,
    #[serde(default = "contrast_default")]
    contrast: f64,
    /// Cosmic Clarity denoises the linear result, before any stretch.
    #[serde(default)]
    denoise: bool,
    /// The recipe of a starry pass: the starless pair is processed with it.
    #[serde(default)]
    recipe: Option<Recipe>,
}

/// At one the stars cancel and the emission stays whole.
const fn q_default() -> f64 {
    1.0
}
const fn yes() -> bool {
    true
}
const fn target_default() -> f64 {
    0.1
}
const fn contrast_default() -> f64 {
    0.5
}

fn parse(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else {
        return Err(words::usage_err("continuum_pipeline continuum_file [-q=1] [-nonlinear] [-target=0.1] [-contrast=0.5] [-denoise]"));
    };
    let num = |name: &str, default: f64| -> Result<f64> {
        match words::opt(args, name) {
            Some(v) => Ok(words::num(v, name)?),
            None => Ok(default),
        }
    };
    let q = num("q", q_default())?;
    if !(0.1..=2.0).contains(&q) {
        return Err(Error::param("q", "the Q factor is between 0.1 and 2"));
    }
    let recipe = match words::opt(args, "recipe") {
        Some(text) => Some(serde_json::from_str::<Recipe>(text).map_err(|e| Error::param("recipe", e.to_string()))?),
        None => None,
    };
    ser(&Params {
        file: (*file).to_string(),
        q,
        linear: !words::flag(args, "nonlinear"),
        target: num("target", target_default())?,
        contrast: num("contrast", contrast_default())?,
        denoise: words::flag(args, "denoise"),
        recipe,
    })
}

fn median(v: &[f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let [middle] = crate::parx::rank::total(v, [v.len() / 2]);
    middle
}

fn channel(rgb: &[f32], c: usize) -> Vec<f32> {
    crate::parx::map_collect(rgb.as_chunks::<3>().0, |p| p[c])
}

fn channel_median(rgb: &[f32], c: usize) -> f32 {
    median(&channel(rgb, c))
}

/// `channelMAD`: the mean absolute deviation about the mean.
fn channel_mad(rgb: &[f32], c: usize) -> f32 {
    let v = channel(rgb, c);
    if v.is_empty() {
        return 0.0;
    }
    let mean = (v.iter().map(|&x| f64::from(x)).sum::<f64>() / v.len() as f64) as f32;
    (v.iter().map(|&x| f64::from((x - mean).abs())).sum::<f64>() / v.len() as f64) as f32
}

/// `extractMono` then `normalizeIfNeeded`: the red plane, integer range data back to [0, 1].
fn mono_of(img: &Image) -> Vec<f32> {
    let mut v = img.plane(0).map(<[f32]>::to_vec).unwrap_or_default();
    let mx = crate::parx::extremes(&v).1;
    // a float image may go past 1 on its stars: the scale of a camera starts well above
    if mx > 10.0 {
        let scale = if mx > 60000.0 { 65535.0 } else { 255.0 };
        crate::parx::each_mut(&mut v[..], |x| *x /= scale);
    }
    v
}

/// R = narrowband, G = B = continuum.
fn assemble(a: &[f32], b: &[f32]) -> Vec<f32> {
    let mut rgb = vec![0.0f32; a.len().min(b.len()) * 3];
    crate::parx::chunks_exact_mut_enum(&mut rgb, 3, |i, p| p.copy_from_slice(&[a[i], b[i], b[i]]));
    rgb
}

/// A small deterministic generator for the starting boxes.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

/// `computeBackgroundPedestal`: 200 boxes of 25 px walk 25 times toward the darkest neighbour.
fn background_pedestal(rgb: &[f32], w: usize, h: usize) -> [f32; 3] {
    const BOXES: usize = 200;
    const SIZE: usize = 25;
    const ITER: usize = 25;
    let mut ped = [0.0_f32; 3];
    if w < SIZE + 2 || h < SIZE + 2 || w * h == 0 {
        return ped;
    }
    let mut rng = Lcg(42);
    let mut boxes: Vec<(i64, i64)> = (0..BOXES).map(|_| (rng.below(h - SIZE) as i64, rng.below(w - SIZE) as i64)).collect();
    let patch_median = |py: i64, px: i64| -> f32 {
        if py < 0 || py + SIZE as i64 > h as i64 || px < 0 || px + SIZE as i64 > w as i64 {
            return f32::MAX;
        }
        let mut vals = Vec::with_capacity(SIZE * SIZE * 3);
        for dy in 0..SIZE {
            for dx in 0..SIZE {
                let idx = ((py as usize + dy) * w + px as usize + dx) * 3;
                vals.extend_from_slice(&rgb[idx..idx + 3]);
            }
        }
        median(&vals)
    };
    for _ in 0..ITER {
        crate::parx::each_task(&mut boxes, |b| {
            let (mut best, mut best_d) = (f32::MAX, (0_i64, 0_i64));
            for dy in -1..=1_i64 {
                for dx in -1..=1_i64 {
                    let m = patch_median(b.0 + dy * SIZE as i64, b.1 + dx * SIZE as i64);
                    if m < best {
                        best = m;
                        best_d = (dy, dx);
                    }
                }
            }
            b.0 += best_d.0 * SIZE as i64;
            b.1 += best_d.1 * SIZE as i64;
        });
    }
    let (mut darkest, mut idx) = (f32::MAX, 0usize);
    for (i, b) in boxes.iter().enumerate() {
        let m = patch_median(b.0, b.1);
        if m < darkest {
            darkest = m;
            idx = i;
        }
    }
    let (py, px) = (boxes[idx].0.max(0) as usize, boxes[idx].1.max(0) as usize);
    let mut vals: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for dy in 0..SIZE {
        for dx in 0..SIZE {
            let at = ((py + dy) * w + px + dx) * 3;
            if at + 2 < rgb.len() {
                for (c, v) in vals.iter_mut().enumerate() {
                    v.push(rgb[at + c]);
                }
            }
        }
    }
    let bg_ref = [median(&vals[0]), median(&vals[1]), median(&vals[2])];
    let medians = crate::parx::task_range(3, |c| channel_median(rgb, c));
    for c in 0..3 {
        ped[c] = (medians[c] - bg_ref[c]).max(0.0);
    }
    for c in 1..3 {
        if bg_ref[c] < bg_ref[0] {
            ped[c] += bg_ref[0] - bg_ref[c];
        }
    }
    ped
}

fn apply_pedestal(rgb: &mut [f32], ped: [f32; 3]) {
    crate::parx::chunks_exact_mut(&mut (rgb)[..], 3, |p| {
        for c in 0..3 {
            p[c] = (p[c] + ped[c]).clamp(0.0, 1.0);
        }
    });
}

/// `normalizeRedToGreen`: the red statistics (MAD, median) are matched to the green ones.
fn normalize_red(rgb: &mut [f32]) -> (f32, f32) {
    let levels = crate::parx::task_range(4, |i| if i < 2 { channel_mad(rgb, i) } else { channel_median(rgb, i - 2) });
    let (mad_r, mad_g, med_r, med_g) = (levels[0], levels[1], levels[2], levels[3]);
    let gain = if mad_r > 1e-9 { mad_g / mad_r } else { 1.0 };
    let offset = -gain * med_r + med_g;
    crate::parx::chunks_exact_mut(&mut (rgb)[..], 3, |p| {
        p[0] = (p[0] * gain + offset).clamp(0.0, 1.0);
    });
    (gain, offset)
}

/// The least squares line `y = a x + b` through the samples.
fn affine(samples: impl Iterator<Item = (f64, f64)>) -> Option<(f32, f32)> {
    let (mut n, mut sx, mut sy, mut sxx, mut sxy) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for (x, y) in samples {
        n += 1.0;
        sx += x;
        sy += y;
        sxx += x * x;
        sxy += x * y;
    }
    let det = n * sxx - sx * sx;
    (det.abs() >= 1e-12).then_some((((n * sxy - sx * sy) / det) as f32, ((sxx * sy - sx * sxy) / det) as f32))
}

/// `starBasedWhiteBalance`: stars of the green plane (the engine finder at 5 sigma, at most
/// 2000) are measured in a 5 px aperture in every channel, red and blue are fitted to the green,
/// and the correction is refitted on the pixels. Returns the stars used.
fn star_white_balance(e: &Engine, rgb: &mut Vec<f32>, w: usize, h: usize) -> Result<(usize, [f32; 3], [f32; 3])> {
    let identity = ([1.0_f32; 3], [0.0_f32; 3]);
    let green = channel(rgb, 1);
    let img = Image::from_planar(w, h, 1, green.clone())?;
    let st = image_statistics(&img, 0, None, STATS_BASIC)?.0;
    let Some(st) = st else { return Ok((0, identity.0, identity.1)) };
    let mut sf = e.starfinder;
    sf.sigma = 5.0;
    let lay = astrot_register::Layer {
        data: &green,
        width: w,
        height: h,
        mono: true,
        ushort: false,
        byte: false,
        median: st.median,
        bgnoise: st.bgnoise,
        max: st.max,
        norm_value: st.norm_value,
    };
    let stars = astrot_register::find_stars(&lay, 0, &sf, Some(2000)).stars;
    if stars.len() < 3 {
        return Ok((0, identity.0, identity.1));
    }
    const AP: i64 = 5;
    let mut flux: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for s in &stars {
        let (cx, cy) = ((s.xpos + 0.5) as i64, (s.ypos + 0.5) as i64);
        if cx - AP < 0 || cx + AP >= w as i64 || cy - AP < 0 || cy + AP >= h as i64 || s.has_saturated {
            continue;
        }
        let (mut sum, mut count) = ([0.0_f64; 3], 0usize);
        for dy in -AP..=AP {
            for dx in -AP..=AP {
                if dx * dx + dy * dy > AP * AP {
                    continue;
                }
                let at = (((cy + dy) as usize) * w + (cx + dx) as usize) * 3;
                for c in 0..3 {
                    sum[c] += f64::from(rgb[at + c]);
                }
                count += 1;
            }
        }
        if count > 0 {
            for c in 0..3 {
                flux[c].push(sum[c] / count as f64);
            }
        }
    }
    let used = flux[0].len();
    if used < 3 {
        return Ok((used, identity.0, identity.1));
    }
    let (mut a, mut b) = identity;
    for c in [0usize, 2] {
        if let Some((ga, gb)) = affine(flux[c].iter().copied().zip(flux[1].iter().copied())) {
            a[c] = ga;
            b[c] = gb;
        }
    }
    let mut corrected = rgb.clone();
    crate::parx::chunks_exact_mut(&mut corrected, 3, |p| {
        for c in 0..3 {
            p[c] = (p[c] * a[c] + b[c]).clamp(0.0, 1.0);
        }
    });
    let n = w * h;
    let stride = (n / 100_000).max(1);
    for c in 0..3 {
        match affine((0..n).step_by(stride).map(|i| (f64::from(rgb[i * 3 + c]), f64::from(corrected[i * 3 + c])))) {
            Some((fa, fb)) => {
                a[c] = fa;
                b[c] = fb;
            }
            None => {
                a[c] = 1.0;
                b[c] = 0.0;
            }
        }
    }
    *rgb = corrected;
    Ok((used, a, b))
}

/// `linearContinuumSubtract`.
fn subtract(rgb: &[f32], q: f32, green_median: f32) -> Vec<f32> {
    crate::parx::map_collect(rgb.as_chunks::<3>().0, |p| (p[0] - q * (p[1] - green_median)).clamp(0.0, 1.0))
}

/// The frames matched as a whole, where the stars are too few to be measured.
fn balance(e: &Engine, nb: &[f32], cont: &[f32], (w, h): (usize, usize), q: f64) -> Result<(Vec<f32>, Balance)> {
    let mut rgb = assemble(nb, cont);
    let pedestal = background_pedestal(&rgb, w, h);
    apply_pedestal(&mut rgb, pedestal);
    let (rnorm_gain, rnorm_offset) = normalize_red(&mut rgb);
    let (_, wb_a, wb_b) = star_white_balance(e, &mut rgb, w, h)?;
    let green_median = channel_median(&rgb, 1);
    Ok((subtract(&rgb, q as f32, green_median), Balance { pedestal, rnorm_gain, rnorm_offset, wb_a, wb_b, green_median }))
}

/// [`balance`] with the numbers of another pair.
fn balanced(r: &Balance, nb: &[f32], cont: &[f32], q: f64) -> Vec<f32> {
    let mut rgb = assemble(nb, cont);
    apply_pedestal(&mut rgb, r.pedestal);
    crate::parx::chunks_exact_mut(&mut rgb[..], 3, |px| {
        px[0] = (px[0] * r.rnorm_gain + r.rnorm_offset).clamp(0.0, 1.0);
        for c in 0..3 {
            px[c] = (px[c] * r.wb_a[c] + r.wb_b[c]).clamp(0.0, 1.0);
        }
    });
    subtract(&rgb, q as f32, r.green_median)
}

/// The Auto Stretch of the subtracted frame, its background at `target`.
fn finalize(w: usize, h: usize, data: Vec<f32>, target: f64, contrast: f64) -> Result<Vec<f32>> {
    let mut img = Image::from_planar(w, h, 1, data)?;
    let params = AutoStretchParams { median: target as f32, midtones: 0.5, contrast: contrast as f32, ..Default::default() };
    astrot_stretch::auto::apply(&mut img, &params)?;
    Ok(img.data().to_vec())
}

/// Cosmic Clarity denoise at 0.9 on the linear mono frame; the image of the engine is left as it was.
fn denoise_linear(e: &mut Engine, w: usize, h: usize, data: &[f32]) -> Result<Vec<f32>> {
    let linear = Image::from_planar(w, h, 1, data.to_vec())?;
    let before = e.image.replace(linear);
    let run = super::ai_ops::exec_cosmic_clarity(e, &json!({ "mode": 1, "luma": 0.9, "color": 0.9, "denoisemode": "full" }));
    let out = std::mem::replace(&mut e.image, before);
    run?;
    out.filter(|i| i.width() == w && i.height() == h)
        .and_then(|i| i.plane(0).map(<[f32]>::to_vec))
        .ok_or_else(|| Error::param("denoise", "Cosmic Clarity returned an image of another size"))
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let path = e.image_path(&p.file);
    let cont = astrot_io::load(&path)?;
    let nb = e.image()?.clone();
    if nb.width() != cont.width() || nb.height() != cont.height() {
        return Err(Error::param("file", "the continuum frame must have the size of the narrowband one"));
    }
    let (w, h) = (nb.width(), nb.height());
    let (narrow, broad) = (mono_of(&nb), mono_of(&cont));
    let mut messages = Vec::new();
    let (mut data, recipe) = match &p.recipe {
        Some(r) => {
            messages.push("Continuum Subtraction: the recipe of the starry pass is applied".to_string());
            let data = match r {
                Recipe::Photometry(cal) => photometry::apply(cal, &narrow, &broad, w, h, p.q),
                Recipe::Balance(b) => balanced(b, &narrow, &broad, p.q),
            };
            (data, r.clone())
        }
        None => match photometry::subtract(&narrow, &broad, w, h, p.q) {
            Ok((data, cal)) => {
                messages.push(format!(
                    "Continuum Subtraction: scale {:.5} from {} stars, which agree to {:.1} %, Q = {:.2}",
                    cal.k,
                    cal.stars,
                    100.0 * cal.scatter,
                    p.q
                ));
                (data, Recipe::Photometry(cal))
            }
            Err(why) => {
                messages
                    .push(format!("Continuum Subtraction: too few stars for the photometry ({why}), the frames are matched as a whole"));
                let (data, b) = balance(e, &narrow, &broad, (w, h), p.q)?;
                (data, Recipe::Balance(b))
            }
        },
    };
    let mut denoise_error = None;
    if p.denoise {
        match denoise_linear(e, w, h, &data) {
            Ok(clean) => {
                data = clean;
                messages.push("Continuum Subtraction: denoised with Cosmic Clarity".to_string());
            }
            // the subtraction is kept, and the failure is said instead of passing for a denoised result
            Err(err) => {
                messages.push(format!("Continuum Subtraction: the result is not denoised: {err}"));
                denoise_error = Some(err.to_string());
            }
        }
    }
    if !p.linear {
        data = finalize(w, h, data, p.target, p.contrast)?;
    }
    let mut out = Image::from_planar(w, h, 1, data)?;
    out.meta = nb.meta.clone();
    e.image = Some(out);
    e.image_path = None;
    Ok(Outcome { messages, data: Some(json!({ "recipe": recipe, "denoise_error": denoise_error })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "continuum_pipeline",
        aliases: &[],
        usage: "continuum_pipeline continuum_file [-q=1] [-nonlinear] [-target=0.1] [-contrast=0.5] [-denoise]",
        summary: "Continuum Subtraction: the photometry of the stars scales the continuum frame, which is then subtracted",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize, level: f32, stars: &[(f32, f32, f32)]) -> Image {
        let mut d = vec![level; w * h];
        for &(cx, cy, amp) in stars {
            for y in 0..h {
                for x in 0..w {
                    let r2 = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
                    d[y * w + x] += amp * (-r2 / 4.0).exp();
                }
            }
        }
        d.iter_mut().for_each(|v| *v = v.clamp(0.0, 1.0));
        Image::from_planar(w, h, 1, d).unwrap()
    }

    /// The narrowband frame minus the continuum leaves the emission: a star present in both
    /// frames is taken out, and the recipe of the starry pass runs the starless pair again.
    #[test]
    fn the_pipeline_removes_the_continuum_stars_and_returns_a_recipe() {
        let dir = std::env::temp_dir().join(format!("astrot_continuum_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (96, 96);
        let stars = [(20.0, 20.0, 0.6), (70.0, 30.0, 0.5), (40.0, 75.0, 0.55), (80.0, 80.0, 0.45)];
        let cont = frame(w, h, 0.1, &stars);
        let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
        let path = dir.join("cont.fit");
        astrot_io::save(&path, &cont, &opts).unwrap();
        let mut e = Engine::new();
        e.image = Some(frame(w, h, 0.1, &stars));
        let out = e.exec_json("continuum_pipeline", &json!({ "file": path.to_string_lossy(), "q": 0.8 })).unwrap();
        let first = e.image.clone().unwrap();
        assert_eq!((first.width(), first.height(), first.channels()), (w, h, 1));
        let data = first.plane(0).unwrap();
        assert!(data.iter().all(|v| (0.0..=1.0).contains(v)));
        let recipe = out.data.as_ref().and_then(|d| d.get("recipe")).cloned().unwrap();
        let parsed: Recipe = serde_json::from_value(recipe.clone()).unwrap();
        assert!(matches!(parsed, Recipe::Balance(_)), "four stars are too few to be measured");
        // The same pair through the recipe gives the same frame.
        e.image = Some(frame(w, h, 0.1, &stars));
        e.exec_json("continuum_pipeline", &json!({ "file": path.to_string_lossy(), "q": 0.8, "recipe": recipe })).unwrap();
        let again = e.image.as_ref().unwrap().plane(0).unwrap();
        assert!(data.iter().zip(again).all(|(a, b)| (a - b).abs() < 1e-5));
        // A continuum of another size is refused.
        e.image = Some(frame(32, 32, 0.1, &[]));
        assert!(e.exec_json("continuum_pipeline", &json!({ "file": path.to_string_lossy() })).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Stars, a nebula that only reflects their light and one that emits: with the scale of the
    /// stars the first two go, whatever their brightness, and only the emission stays, over the sky.
    #[test]
    fn the_stars_give_the_scale_and_only_the_emission_stays() {
        const K: f32 = 0.13;
        let (w, h) = (640, 480);
        let mut seed = 7_u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 12) % n
        };
        let mut cont: Vec<f32> = (0..w * h).map(|_| 0.02 + next(1000) as f32 * 2e-7).collect();
        let grain: Vec<f32> = (0..w * h).map(|_| next(1000) as f32 * 3e-8).collect();
        let mut add = |cx: f32, cy: f32, amp: f32, width: f32| {
            for (i, v) in cont.iter_mut().enumerate() {
                let r2 = ((i % w) as f32 - cx).powi(2) + ((i / w) as f32 - cy).powi(2);
                if r2 < 30.0 * width * width {
                    *v += amp * (-r2 / (2.0 * width * width)).exp();
                }
            }
        };
        add(160.0, 240.0, 0.004, 40.0);
        let mut stars = Vec::new();
        for gy in 0..8 {
            for gx in 0..11 {
                let (x, y) = (45.0 + 55.0 * gx as f32 + next(100) as f32 * 0.01, 45.0 + 55.0 * gy as f32 + next(100) as f32 * 0.01);
                // a few are burnt in the continuum frame
                let amp = if (gx + gy) % 17 == 0 { 3.0 } else { 0.02 + next(1000) as f32 * 6e-4 };
                stars.push((x, y, amp));
                add(x, y, amp, 1.8);
            }
        }
        let emission = |i: usize| {
            let r2 = ((i % w) as f32 - 480.0).powi(2) + ((i / w) as f32 - 240.0).powi(2);
            0.001 * (-r2 / (2.0 * 40.0 * 40.0)).exp()
        };
        let nb: Vec<f32> = cont.iter().zip(&grain).enumerate().map(|(i, (v, g))| 0.001 + K * (v - 0.02) + g + emission(i)).collect();
        cont.iter_mut().for_each(|v| *v = v.min(1.0));
        let (out, cal) = photometry::subtract(&nb, &cont, w, h, 1.0).unwrap();
        assert!((cal.k / f64::from(K) - 1.0).abs() < 0.01, "{cal:?}");
        let around = |x: usize, y: usize| {
            median(&(y - 6..y + 7).flat_map(|j| (x - 6..x + 7).map(move |i| j * w + i)).map(|i| out[i]).collect::<Vec<_>>())
        };
        let sky = around(18, 18);
        assert!((around(160, 240 - 20) - sky).abs() < 5e-5, "the reflected light goes: {} against {sky}", around(160, 220));
        assert!(around(480, 220) - sky > 7e-4, "the emission stays over the sky: {} against {sky}", around(480, 220));
        for &(x, y, amp) in stars.iter().filter(|s| s.2 < 0.5) {
            let at = y.round() as usize * w + x.round() as usize;
            let left = out[at] - sky - emission(at);
            assert!(left.abs() < 0.03 * K * amp + 1e-4, "star {x} {y} of {amp} leaves {left}");
        }
        let half = photometry::apply(&cal, &nb, &cont, w, h, 0.5);
        assert!(half[around_star(&stars, w)] > out[around_star(&stars, w)], "a lower Q leaves more of the stars");
    }

    fn around_star(stars: &[(f32, f32, f32)], w: usize) -> usize {
        stars.iter().find(|s| s.2 < 0.5).map(|s| s.1.round() as usize * w + s.0.round() as usize).unwrap()
    }

    #[test]
    fn the_subtraction_is_clamped_and_follows_q() {
        let rgb = [0.5, 0.4, 0.4, 0.2, 0.9, 0.9];
        let out = subtract(&rgb, 0.5, 0.3);
        assert!((out[0] - (0.5 - 0.5 * 0.1)).abs() < 1e-6);
        assert_eq!(out[1], 0.0, "a negative result is clamped");
    }

    #[test]
    fn red_is_matched_to_green_by_mad_and_median() {
        let mut rgb: Vec<f32> = (0..300).flat_map(|i| [0.1 + (i % 10) as f32 * 0.01, 0.4 + (i % 10) as f32 * 0.04, 0.0]).collect();
        let (gain, _) = normalize_red(&mut rgb);
        assert!((gain - 4.0).abs() < 0.2, "{gain}");
        assert!((channel_median(&rgb, 0) - channel_median(&rgb, 1)).abs() < 0.05);
    }

    #[test]
    fn an_affine_fit_returns_the_line() {
        let (a, b) = affine((0..20).map(|i| (f64::from(i), 2.0 * f64::from(i) + 1.0))).unwrap();
        assert!((a - 2.0).abs() < 1e-4 && (b - 1.0).abs() < 1e-3, "{a} {b}");
        assert!(affine(std::iter::empty()).is_none());
    }

    #[test]
    fn the_pedestal_lifts_the_darker_channels_to_the_red_reference() {
        let (w, h) = (64, 64);
        let rgb: Vec<f32> = (0..w * h).flat_map(|_| [0.2, 0.1, 0.1]).collect();
        let ped = background_pedestal(&rgb, w, h);
        assert!(ped[1] > 0.0 && ped[2] > 0.0, "{ped:?}");
    }

    #[test]
    fn the_finalization_brings_the_background_to_the_target() {
        let (w, h) = (120, 100);
        let data: Vec<f32> = (0..w * h).map(|i| 0.1 + ((i * 7919) % 101) as f32 * 1e-5).collect();
        let out = finalize(w, h, data.clone(), 0.1, 0.5).unwrap();
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!((median(&out) - 0.1).abs() < 0.02, "{}", median(&out));
        assert!(finalize(w, h, data, 0.9, 0.5).is_err(), "a target out of range is refused");
    }
}
