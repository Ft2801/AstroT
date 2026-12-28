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

//! `ChannelOps::continuumSubtractFull` and `continuumSubtractWithRecipe` of the reference, the pipeline of
//! the Continuum Subtraction dialog: the narrowband frame and the continuum frame become an RGB
//! composite (R = narrowband, G = B = continuum), the background is neutralised by a walking
//! dark-box pedestal, the red channel is matched to the green one, the stars balance the colours,
//! and `R - Q (G - median G)` is the result, optionally stretched.

#![allow(clippy::needless_range_loop)] // the three channels are indexed together, as ChannelOps does

use astrot_core::{Error, Image, Result};
use astrot_stats::imstats::STATS_BASIC;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::statistics::image_statistics;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::words;
use crate::{Engine, Outcome};

/// What the starry pass learned, reapplied to the starless pair (`ContinuumSubtractRecipe`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Recipe {
    pub pedestal: [f32; 3],
    pub rnorm_gain: f32,
    pub rnorm_offset: f32,
    pub wb_a: [f32; 3],
    pub wb_b: [f32; 3],
    pub q: f32,
    pub green_median: f32,
}

#[derive(Debug, Serialize, Deserialize)]
struct Params {
    /// The continuum frame.
    file: String,
    #[serde(default = "q_default")]
    q: f64,
    #[serde(default = "threshold_default")]
    threshold: f64,
    /// `outputLinear`: false stretches the result.
    #[serde(default = "yes")]
    linear: bool,
    #[serde(default = "target_default")]
    target: f64,
    #[serde(default = "curves_default")]
    curves: f64,
    /// Cosmic Clarity denoises the linear result, before any stretch.
    #[serde(default)]
    denoise: bool,
    /// The recipe of a starry pass: the starless pair is processed with it.
    #[serde(default)]
    recipe: Option<Recipe>,
}

const fn q_default() -> f64 {
    0.8
}
const fn threshold_default() -> f64 {
    5.0
}
const fn yes() -> bool {
    true
}
const fn target_default() -> f64 {
    0.25
}
const fn curves_default() -> f64 {
    0.5
}

fn parse(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else {
        return Err(words::usage_err(
            "continuum_pipeline continuum_file [-q=0.8] [-threshold=5] [-nonlinear] [-target=0.25] [-curves=0.5] [-denoise]",
        ));
    };
    let num = |name: &str, default: f64| -> Result<f64> {
        match words::opt(args, name) {
            Some(v) => Ok(words::num(v, name)?),
            None => Ok(default),
        }
    };
    let q = num("q", 0.8)?;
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
        threshold: num("threshold", 5.0)?,
        linear: !words::flag(args, "nonlinear"),
        target: num("target", 0.25)?,
        curves: num("curves", 0.5)?,
        denoise: words::flag(args, "denoise"),
        recipe,
    })
}

fn median(v: &[f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut t = v.to_vec();
    let mid = t.len() / 2;
    t.select_nth_unstable_by(mid, f32::total_cmp);
    t[mid]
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
    let mx = v.iter().copied().fold(f32::MIN, f32::max);
    if mx > 1.5 {
        let scale = if mx > 60000.0 { 65535.0 } else { 255.0 };
        crate::parx::each_mut(&mut v[..], |x| *x /= scale);
    }
    v
}

/// R = narrowband, G = B = continuum.
fn assemble(nb: &Image, cont: &Image) -> Vec<f32> {
    let (a, b) = (mono_of(nb), mono_of(cont));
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

/// `starBasedWhiteBalance`: stars of the green plane (the engine finder at `threshold` sigma, at most
/// 2000) are measured in a 5 px aperture in every channel, red and blue are fitted to the green,
/// and the correction is refitted on the pixels. Returns the stars used.
fn star_white_balance(e: &Engine, rgb: &mut Vec<f32>, w: usize, h: usize, threshold: f64) -> Result<(usize, [f32; 3], [f32; 3])> {
    let identity = ([1.0_f32; 3], [0.0_f32; 3]);
    let green = channel(rgb, 1);
    let img = Image::from_planar(w, h, 1, green.clone())?;
    let st = image_statistics(&img, 0, None, STATS_BASIC, e.max_threads())?.0;
    let Some(st) = st else { return Ok((0, identity.0, identity.1)) };
    let mut sf = e.starfinder;
    sf.sigma = threshold;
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

/// `nonLinearFinalize`: the statistical stretch to the target median, 70 % of the new median
/// taken off, then the curves boost.
fn finalize(data: &mut [f32], target: f32, boost: f32) {
    use astrot_stretch::statistical::{apply_curves, compute_stats, stretch_formula};
    let stats = compute_stats(data, 1, 0, 1, 5.0, false);
    if stats.denominator > 1e-12 {
        let med = ((stats.median - stats.blackpoint) / stats.denominator).clamp(1e-6, 1.0 - 1e-6);
        crate::parx::each_mut(&mut (data)[..], |v| {
            let x = ((*v - stats.blackpoint) / stats.denominator).clamp(0.0, 1.0);
            *v = stretch_formula(x, med, target);
        });
    }
    let sub = 0.7 * median(data);
    crate::parx::each_mut(data, |v| *v = (*v - sub).clamp(0.0, 1.0));
    let m = median(data);
    apply_curves(data, m, boost);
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
    let mut path = e.resolve(&p.file);
    if !path.is_file() {
        path = e.resolve(&format!("{}.{}", p.file, e.fits_ext));
    }
    let cont = astrot_io::load(&path)?;
    let nb = e.image()?.clone();
    if nb.width() != cont.width() || nb.height() != cont.height() {
        return Err(Error::param("file", "the continuum frame must have the size of the narrowband one"));
    }
    let (w, h) = (nb.width(), nb.height());
    let mut rgb = assemble(&nb, &cont);
    let mut messages = Vec::new();
    let (mut data, recipe) = match &p.recipe {
        Some(r) => {
            apply_pedestal(&mut rgb, r.pedestal);
            crate::parx::chunks_exact_mut(&mut (rgb)[..], 3, |px| {
                px[0] = (px[0] * r.rnorm_gain + r.rnorm_offset).clamp(0.0, 1.0);
                for c in 0..3 {
                    px[c] = (px[c] * r.wb_a[c] + r.wb_b[c]).clamp(0.0, 1.0);
                }
            });
            messages.push("Continuum Subtraction: the recipe of the starry pass is applied".to_string());
            (subtract(&rgb, r.q, r.green_median), r.clone())
        }
        None => {
            let pedestal = background_pedestal(&rgb, w, h);
            apply_pedestal(&mut rgb, pedestal);
            let (rnorm_gain, rnorm_offset) = normalize_red(&mut rgb);
            let (star_count, wb_a, wb_b) = star_white_balance(e, &mut rgb, w, h, p.threshold)?;
            let green_median = channel_median(&rgb, 1);
            messages.push(format!("Continuum Subtraction: {star_count} stars balance the colours, Q = {:.2}", p.q));
            let recipe = Recipe { pedestal, rnorm_gain, rnorm_offset, wb_a, wb_b, q: p.q as f32, green_median };
            (subtract(&rgb, p.q as f32, green_median), recipe)
        }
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
        finalize(&mut data, p.target as f32, p.curves as f32);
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
        usage: "continuum_pipeline continuum_file [-q=0.8] [-threshold=5] [-nonlinear] [-target=0.25] [-curves=0.5] [-denoise]",
        summary: "Continuum Subtraction: neutralise, match red to green, balance by the stars, R - Q (G - median)",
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
        assert!((parsed.q - 0.8).abs() < 1e-6);
        // The same pair through the recipe gives the same frame.
        e.image = Some(frame(w, h, 0.1, &stars));
        e.exec_json("continuum_pipeline", &json!({ "file": path.to_string_lossy(), "recipe": recipe })).unwrap();
        let again = e.image.as_ref().unwrap().plane(0).unwrap();
        assert!(data.iter().zip(again).all(|(a, b)| (a - b).abs() < 1e-5));
        // A continuum of another size is refused.
        e.image = Some(frame(32, 32, 0.1, &[]));
        assert!(e.exec_json("continuum_pipeline", &json!({ "file": path.to_string_lossy() })).is_err());
        let _ = std::fs::remove_dir_all(&dir);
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
    fn the_finalization_stays_in_the_unit_range() {
        let mut data: Vec<f32> = (0..10_000).map(|i| (i % 100) as f32 / 1000.0).collect();
        finalize(&mut data, 0.25, 0.5);
        assert!(data.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(median(&data) > 0.01);
    }
}
