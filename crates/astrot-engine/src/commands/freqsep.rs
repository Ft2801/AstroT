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

//! Frequency Separation (`frequency_separation.py` of the reference suite): the image is taken
//! apart into what a blur can hold (the low frequencies) and what is left over (the high ones),
//! the high ones are enhanced (a gain, a wavelet sharpening, a denoise) and the two are put
//! together again.
//!
//! - The split is `_run_cpu`: a Gaussian, a median or a bilateral blur by OpenCV on the BGR frame.
//! - The enhancements are `HFEnhancementThread.run`, in its order: the gain, the wavelet
//!   (`wavedec2` with Daubechies 2 and periodic borders, the details multiplied), Non Local Means
//!   on the 8 bit frame of `HF + 0.5`. The window of the reference applies them as many times as
//!   asked: `-passes`.
//! - The result is `clip(LF + HF, 0, 1)`.

use astrot_core::{Error, Image, Result};
use astrot_cv::pywt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const USAGE: &str = "freqsep [-method=gaussian|median|bilateral] [-radius=10] [-tolerance=50] [-sharpen=1] [-wavelet] [-level=2] \
[-boost=1.2] [-denoise] [-strength=3] [-passes=1] [-lf=file] [-hf=file] [-output=combined|lf|hf] [-offset=0]";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct FreqSepParams {
    method: String,
    radius: f64,
    tolerance: f64,
    /// "Enable Sharpen Scale".
    scale: bool,
    sharpen: f64,
    /// "Enable Wavelet Sharpening".
    wavelet: bool,
    level: f64,
    boost: f64,
    /// "Enable HF Denoise".
    denoise: bool,
    strength: f64,
    /// How many times the enhancements are applied.
    passes: f64,
    /// A low or high frequency layer taken from a file instead of the split.
    lf: Option<String>,
    hf: Option<String>,
    output: String,
    /// Added to the high frequency layer it returns (0.5 to look at it).
    offset: f64,
}

impl Default for FreqSepParams {
    fn default() -> Self {
        Self {
            method: "gaussian".into(),
            radius: 10.0,
            tolerance: 50.0,
            scale: true,
            sharpen: 1.0,
            wavelet: false,
            level: 2.0,
            boost: 1.2,
            denoise: false,
            strength: 3.0,
            passes: 1.0,
            lf: None,
            hf: None,
            output: "combined".into(),
            offset: 0.0,
        }
    }
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = FreqSepParams::default();
    for a in args {
        let Some((key, value)) = a.strip_prefix('-').map(|s| s.split_once('=').unwrap_or((s, ""))) else {
            return Err(words::usage_err(USAGE));
        };
        let file = || (!value.trim().is_empty()).then(|| value.to_string());
        match key {
            "method" => p.method = value.to_ascii_lowercase(),
            "radius" => p.radius = words::num(value, "radius")?,
            "tolerance" => p.tolerance = words::num(value, "tolerance")?,
            "sharpen" => p.sharpen = words::num(value, "sharpen")?,
            "noscale" if value.is_empty() => p.scale = false,
            "wavelet" if value.is_empty() => p.wavelet = true,
            "nowavelet" if value.is_empty() => p.wavelet = false,
            "level" => p.level = words::num(value, "level")?,
            "boost" => p.boost = words::num(value, "boost")?,
            "denoise" if value.is_empty() => p.denoise = true,
            "strength" => p.strength = words::num(value, "strength")?,
            "passes" => p.passes = words::num(value, "passes")?,
            "lf" => p.lf = file(),
            "hf" => p.hf = file(),
            "output" => p.output = value.to_ascii_lowercase(),
            "offset" => p.offset = words::num(value, "offset")?,
            _ => return Err(Error::param("freqsep", format!("Unknown parameter {a}, aborting."))),
        }
    }
    check(&p)?;
    ser(&p)
}

/// The kernel of `cv2.medianBlur` for a radius.
fn median_ksize(radius: f64) -> usize {
    (radius as usize / 2) * 2 + 1
}

fn check(p: &FreqSepParams) -> Result<()> {
    let range = |key: &'static str, v: f64, lo: f64, hi: f64| {
        if v.is_finite() && (lo..=hi).contains(&v) { Ok(()) } else { Err(Error::param(key, format!("{key} runs from {lo} to {hi}"))) }
    };
    if !matches!(p.method.as_str(), "gaussian" | "median" | "bilateral") {
        return Err(Error::param("freqsep", "the method must be gaussian, median or bilateral"));
    }
    range("radius", p.radius, 0.1, 100.0)?;
    range("tolerance", p.tolerance, 0.0, 100.0)?;
    range("sharpen", p.sharpen, 0.0, 10.0)?;
    range("level", p.level, 1.0, 5.0)?;
    range("boost", p.boost, 0.0, 10.0)?;
    range("strength", p.strength, 0.0, 50.0)?;
    range("passes", p.passes, 0.0, 20.0)?;
    if !matches!(p.output.as_str(), "combined" | "lf" | "hf") {
        return Err(Error::param("output", "the output is combined, lf or hf"));
    }
    // `cv2.medianBlur` of float samples takes kernels of 1, 3 and 5 only; the reference fails there.
    if p.method == "median" && median_ksize(p.radius) > 5 {
        return Err(Error::unsupported(
            "freqsep",
            format!("the median of float samples takes a radius under 6 (kernels of 1, 3 and 5), not {:.1}", p.radius),
        ));
    }
    Ok(())
}

/// `_run_cpu`: the low frequencies of the planes.
fn low_frequencies(src: &[Vec<f32>], w: usize, h: usize, p: &FreqSepParams) -> Vec<Vec<f32>> {
    let planes = src.len();
    // The reference filters the BGR image (`cvtColor(RGB2BGR)`).
    let slot = |c: usize| if planes == 3 { 2 - c } else { c };
    let mut low = vec![vec![0.0_f32; w * h]; planes];
    if p.method == "bilateral" {
        let mut interleaved = vec![0.0_f32; w * h * planes];
        crate::parx::chunks_exact_mut_enum(&mut interleaved[..], planes, |i, px| {
            for c in 0..planes {
                px[slot(c)] = src[c][i];
            }
        });
        let mut blurred = vec![0.0_f32; interleaved.len()];
        let d = (p.radius as usize).max(1);
        let sigma = 50.0 * (p.tolerance.trunc() / 100.0);
        astrot_cv::smooth::bilateral_32f_interleaved(&interleaved, &mut blurred, w, h, planes, d, sigma, sigma);
        for (c, plane) in low.iter_mut().enumerate() {
            crate::parx::each_mut_enum(&mut plane[..], |i, v| *v = blurred[i * planes + slot(c)]);
        }
        return low;
    }
    for (c, (plane, out)) in src.iter().zip(low.iter_mut()).enumerate() {
        if p.method == "median" {
            astrot_cv::smooth::median_blur_32f(plane, out, w, h, median_ksize(p.radius));
        } else {
            // OpenCV blurs the interleaved rows: a plane meets the unfused scalar tail of the
            // vector loops at its own place in the row.
            astrot_cv::smooth::gaussian_blur_plane_32f(plane, out, w, h, planes, slot(c), p.radius);
        }
    }
    low
}

/// `_wavelet_sharpen_mono`.
fn wavelet_sharpen(plane: &[f32], w: usize, h: usize, level: usize, boost: f32) -> Vec<f32> {
    let Some(wv) = pywt::wavelet::<f32>("db2") else { return plane.to_vec() };
    let max_level = pywt::dwt_max_level(w.min(h), wv.dec_lo.len());
    let level = if max_level > 0 { level.min(max_level) } else { level };
    let input = pywt::Plane { w, h, data: plane.to_vec() };
    let (approx, mut details) = pywt::wavedec2_mode(&input, &wv, level, pywt::Mode::Periodization);
    for d in &mut details {
        for band in [&mut d.ad, &mut d.da, &mut d.dd] {
            crate::parx::each_mut(&mut band.data[..], |v| *v *= boost);
        }
    }
    pywt::waverec2_mode(&approx, &details, &wv, pywt::Mode::Periodization).crop(w, h).data
}

/// `_denoise_hf_cpu`: Non Local Means on the 8 bit frame of `HF + 0.5`.
fn denoise_hf(hf: &mut [Vec<f32>], w: usize, h: usize, strength: f64) {
    let to_u8 = |v: f32| ((v + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
    let back = |v: u8| f32::from(v) / 255.0 - 0.5;
    let strength = strength as f32;
    if let [r, g, b] = hf {
        let mut bgr = vec![0u8; w * h * 3];
        crate::parx::chunks_exact_mut_enum(&mut bgr[..], 3, |i, px| {
            px.copy_from_slice(&[to_u8(b[i]), to_u8(g[i]), to_u8(r[i])]);
        });
        let den = astrot_cv::nlmeans::fast_nl_means_colored(&bgr, w, h, strength, strength, 7, 21);
        for (c, plane) in [(2, r), (1, g), (0, b)] {
            crate::parx::each_mut_enum(&mut plane[..], |i, v| *v = back(den[i * 3 + c]));
        }
        return;
    }
    for plane in hf {
        let u8s: Vec<u8> = crate::parx::map_collect(&plane[..], |v| to_u8(*v));
        let den = astrot_cv::nlmeans::fast_nl_means::<1>(&u8s, w, h, strength, 7, 21);
        crate::parx::each_mut_enum(&mut plane[..], |i, v| *v = back(den[i]));
    }
}

/// A layer from a file, as the frame is held, with its number of channels (`_coerce_to_ref`).
fn layer(e: &Engine, file: &str, img: &Image) -> Result<Vec<Vec<f32>>> {
    let mut path = e.resolve(file);
    if !path.is_file() {
        path = e.resolve(&format!("{file}.{}", e.fits_ext));
    }
    let mut l = astrot_io::load(&path).map_err(|err| Error::param("freqsep", format!("{file}: {err}")))?;
    if (l.width(), l.height()) != (img.width(), img.height()) {
        return Err(Error::param("freqsep", "Loaded image dimensions do not match the other component."));
    }
    if l.meta.display_top_down != img.meta.display_top_down {
        astrot_ops::mirror_x(&mut l);
    }
    let planes: Vec<&[f32]> = l.planes().collect();
    Ok(match (planes.len(), img.channels()) {
        (a, b) if a == b => planes.iter().map(|p| p.to_vec()).collect(),
        (1, b) => vec![planes[0].to_vec(); b],
        // `a.mean(axis=2)`
        (3, 1) => vec![crate::parx::collect_range(planes[0].len(), |i| (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0)],
        _ => return Err(Error::param("freqsep", "the layer and the image do not have the same number of channels")),
    })
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FreqSepParams = de(v)?;
    check(&p)?;
    let img = e.image()?;
    let (w, h, planes) = (img.width(), img.height(), img.channels());
    if !matches!(planes, 1 | 3) {
        return Err(Error::unsupported("freqsep", "the separation needs a mono or an RGB image"));
    }
    let given = |f: &Option<String>| f.as_deref().filter(|s| !s.trim().is_empty()).map(str::to_string);
    let src: Vec<Vec<f32>> = img.planes().map(<[f32]>::to_vec).collect();
    let lf_file = given(&p.lf).map(|f| layer(e, &f, img)).transpose()?;
    let hf_file = given(&p.hf).map(|f| layer(e, &f, img)).transpose()?;
    let (lf, mut hf) = match (lf_file, hf_file) {
        (Some(lf), Some(hf)) => (lf, hf),
        (lf_file, hf_file) => {
            let low = low_frequencies(&src, w, h, &p);
            let high = hf_file.unwrap_or_else(|| {
                src.iter().zip(&low).map(|(s, l)| crate::parx::collect_range(s.len(), |i| s[i] - l[i])).collect()
            });
            (lf_file.unwrap_or(low), high)
        }
    };
    if p.output != "lf" {
        for _ in 0..p.passes.round() as usize {
            if p.scale {
                let gain = p.sharpen as f32;
                for plane in &mut hf {
                    crate::parx::each_mut(&mut plane[..], |v| *v *= gain);
                }
            }
            if p.wavelet {
                for plane in &mut hf {
                    *plane = wavelet_sharpen(plane, w, h, p.level.round() as usize, p.boost as f32);
                }
            }
            if p.denoise {
                denoise_hf(&mut hf, w, h, p.strength);
            }
        }
    }
    let out: Vec<Vec<f32>> = match p.output.as_str() {
        "lf" => lf,
        "hf" if p.offset == 0.0 => hf,
        "hf" => {
            let offset = p.offset as f32;
            hf.iter().map(|pl| crate::parx::map_collect(&pl[..], |v| v + offset)).collect()
        }
        _ => lf.iter().zip(&hf).map(|(l, d)| crate::parx::collect_range(l.len(), |i| (l[i] + d[i]).clamp(0.0, 1.0))).collect(),
    };
    for (plane, o) in e.image_mut()?.planes_mut().zip(&out) {
        plane.copy_from_slice(o);
    }
    let layer = match p.output.as_str() {
        "lf" => "low frequency layer",
        "hf" => "high frequency layer",
        _ => "combined",
    };
    let mut messages = vec![format!("Frequency separation: {} of {:.2} px, {layer}", p.method, p.radius)];
    if p.method == "bilateral" {
        messages.push(format!("Bilateral tolerance: {:.0}", p.tolerance));
    }
    if p.output != "lf" && p.passes >= 1.0 {
        if p.scale {
            messages.push(format!("Sharpen scale: {:.2}", p.sharpen));
        }
        if p.wavelet {
            messages.push(format!("Wavelet sharpening: level {:.0}, boost {:.2}", p.level, p.boost));
        }
        if p.denoise {
            messages.push(format!("HF denoise: strength {:.2}", p.strength));
        }
        if p.passes > 1.0 {
            messages.push(format!("HF enhancements applied {:.0} times", p.passes));
        }
    }
    Ok(Outcome { messages, data: None })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "freqsep",
        aliases: &["frequency_separation"],
        usage: USAGE,
        summary: "Frequency Separation: low and high frequencies split, the high ones enhanced, and put together again",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn engine(channels: usize) -> Engine {
        let (w, h) = (48usize, 40usize);
        let data = (0..w * h * channels).map(|i| 0.2 + 0.3 * ((i * 7919) % 101) as f32 / 101.0).collect();
        let mut e = Engine::new();
        e.image = Some(Image::from_planar(w, h, channels, data).unwrap());
        e
    }

    #[test]
    fn the_layers_add_up_to_the_image() {
        let mut e = engine(3);
        let src = e.image.clone().unwrap();
        e.exec_line("freqsep -radius=3 -output=lf").unwrap();
        let lf = e.image.replace(src.clone()).unwrap();
        e.exec_line("freqsep -radius=3 -output=hf").unwrap();
        let hf = e.image.replace(src.clone()).unwrap();
        for ((l, h), s) in lf.data().iter().zip(hf.data()).zip(src.data()) {
            assert!((l + h - s).abs() < 1e-6);
        }
        e.exec_line("freqsep -radius=3").unwrap();
        for (a, b) in e.image.as_ref().unwrap().data().iter().zip(src.data()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn the_wavelet_at_one_is_the_identity_and_the_denoise_smooths() {
        for channels in [1, 3] {
            let mut e = engine(channels);
            let src = e.image.clone().unwrap();
            e.exec_line("freqsep -radius=3 -wavelet -boost=1").unwrap();
            for (a, b) in e.image.as_ref().unwrap().data().iter().zip(src.data()) {
                assert!((a - b).abs() < 1e-5);
            }
            e.image = Some(src.clone());
            e.exec_line("freqsep -radius=3 -denoise -strength=20 -output=hf").unwrap();
            let spread = |i: &Image| i.data().iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let denoised = spread(e.image.as_ref().unwrap());
            e.image = Some(src);
            e.exec_line("freqsep -radius=3 -output=hf").unwrap();
            assert!(denoised < spread(e.image.as_ref().unwrap()));
        }
    }

    #[test]
    fn the_values_out_of_range_are_refused() {
        let mut e = engine(1);
        for line in
            ["freqsep -method=box", "freqsep -radius=0", "freqsep -method=median -radius=7", "freqsep -tolerance=101", "freqsep -output=x"]
        {
            assert!(e.exec_line(line).is_err(), "{line}");
        }
        e.exec_line("freqsep -method=bilateral -radius=5 -tolerance=0").unwrap();
    }
}
