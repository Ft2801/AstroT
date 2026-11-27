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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result, SampleFormat};
use astrot_ops::fftwf::{self, C32, Dir};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// The keyword that says whether the low frequencies are in the middle of the spectrum.
const DFT_ORD: &str = "DFTORD";
/// The keyword that says what the image is: the modulus or the phase of a transform.
const DFT_TYPE: &str = "DFTTYPE";
/// The keyword of the value the modulus was divided by, one per channel.
const DFT_NORM: [&str; 3] = ["DFTNORM1", "DFTNORM2", "DFTNORM3"];

/// The two names of the command line, in the order the engine takes them.
#[derive(Debug, Serialize, Deserialize)]
struct FftParams {
    modulus: String,
    phase: String,
}

fn parse_fft(args: &[String]) -> Result<Value> {
    let pos = crate::words::positionals(args);
    if pos.len() != 2 || args.len() != 2 {
        return Err(crate::words::usage_err("fftd modulus phase"));
    }
    ser(&FftParams { modulus: pos[0].to_string(), phase: pos[1].to_string() })
}

/// `change_symmetry_forward` and `change_symmetry_backward` of the engine: the spectra are rolled by
/// half of their width and half of their height, so that the sample of no frequency, which the
/// transform puts in a corner, sits in the middle of the image.
fn roll(v: &[f32], width: usize, height: usize, forward: bool) -> Vec<f32> {
    let (hx, hy) = (width / 2, height / 2);
    let mut out = vec![0.0f32; width * height];
    crate::parx::chunks_mut_enum(&mut (out)[..], width, |j, row_out| {
        if j >= height {
            return;
        }
        for i in 0..width {
            let (x, y) =
                if forward { ((i + hx) % width, (j + hy) % height) } else { ((i + width - hx) % width, (j + height - hy) % height) };
            row_out[i] = v[y * width + x];
        }
    });
    out
}

/// `hypotf` of the C runtime of the reference: the double `_hypot` of the two values, rounded.
fn hypotf(x: f32, y: f32) -> f32 {
    f64::from(x).hypot(f64::from(y)) as f32
}

/// `fft_to_spectra` and `normalisation_spectra_float`: the modulus of every sample, its angle
/// moved into the range of the image, and the greatest modulus of the plane, which the modulus
/// is divided by.
fn spectra(plane: &[C32]) -> (Vec<f32>, Vec<f32>, f32) {
    let mut maxi = 0.0f32;
    let (mut modulus, mut phase) = (Vec::with_capacity(plane.len()), Vec::with_capacity(plane.len()));
    for s in plane {
        let m = hypotf(s.re, s.im);
        // `max(as[i], *maxi)`
        maxi = if m > maxi { m } else { maxi };
        modulus.push(m);
        phase.push(s.im.atan2(s.re));
    }
    let pi = std::f32::consts::PI;
    let two_pi = 2.0f32 * pi;
    for i in 0..modulus.len() {
        phase[i] = (phase[i] + pi) / two_pi;
        modulus[i] /= maxi;
    }
    (modulus, phase, maxi)
}

fn save_spectrum(e: &Engine, name: &str, planes: Vec<Vec<f32>>, width: usize, height: usize, what: &str, norm: &[f32]) -> Result<()> {
    let mut img = Image::from_planar(width, height, planes.len(), planes.concat())?;
    img.meta.set(DFT_TYPE, astrot_core::CardValue::Str(what.to_string()), "Module/Phase of a Discrete Fourier Transform");
    img.meta.set(DFT_ORD, astrot_core::CardValue::Str("CENTERED".to_string()), "Low/High spatial freq. are located at image center");
    // the three keywords are always written, at zero for the channels the file has no norm of
    // (the phase file has none)
    for (k, key) in DFT_NORM.iter().enumerate() {
        let v = norm.get(k).map_or(0.0, |&n| f64::from(n));
        img.meta.set(key, astrot_core::CardValue::Real(v), &format!("Normalisation value for channel #{}", k + 1));
    }
    astrot_fits::write_image(super::io::with_ext(e, name, &e.fits_ext), &img, SampleFormat::F32)
}

fn exec_fftd(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FftParams = de(v)?;
    let img = e.image()?;
    let (width, height, channels) = (img.width(), img.height(), img.channels());
    let mut modulus_planes = Vec::with_capacity(channels);
    let mut phase_planes = Vec::with_capacity(channels);
    let mut norm = Vec::with_capacity(channels);
    // `fourier_transform`: the threads of the engine, the wisdom, plans estimated
    let _session = fftwf::Session::begin(e.max_threads());
    for c in 0..channels {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "fftd".into(), message: format!("channel {c} is missing") })?;
        let data: Vec<C32> = crate::parx::map_collect(plane, |&re| C32::new(re, 0.0));
        let data = fftwf::dft_2d(&data, height, width, Dir::Forward);
        let (modulus, phase, maxi) = spectra(&data);
        norm.push(maxi);
        modulus_planes.push(roll(&modulus, width, height, true));
        phase_planes.push(roll(&phase, width, height, true));
    }
    save_spectrum(e, &p.modulus, modulus_planes.clone(), width, height, "SPECTRUM", &norm)?;
    save_spectrum(e, &p.phase, phase_planes, width, height, "PHASE", &[])?;
    // the engine shows the modulus of the transform in the window of the image it was taken of.
    let shown = Image::from_planar(width, height, channels, modulus_planes.concat())?;
    *e.image_mut()? = shown;
    Ok(Outcome {
        messages: vec!["Fourier Transform (direct)".to_string(), format!("Saved {}, {}", p.modulus, p.phase)],
        data: Some(json!({ "modulus": p.modulus, "phase": p.phase, "order": "CENTERED", "norm": norm })),
    })
}

/// The order the two files were written in, read from the keyword the engine puts in them.
fn order_of(img: &Image) -> Result<bool> {
    match img.meta.get_str(DFT_ORD).map(|s| s.trim().chars().next().map(|c| c.to_ascii_uppercase())) {
        Some(Some('C')) => Ok(true),
        Some(Some('R')) => Ok(false),
        _ => Err(Error::param("ffti", "There is something wrong in your files")),
    }
}

fn exec_ffti(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FftParams = de(v)?;
    // the name given, or the one the transform added the extension to
    let named = |name: &str| {
        let plain = e.resolve(name);
        if plain.is_file() { plain } else { super::io::with_ext(e, name, &e.fits_ext) }
    };
    let (modulus_path, phase_path) = (named(&p.modulus), named(&p.phase));
    let modulus = astrot_io::load(&modulus_path)?;
    let phase = astrot_io::load(&phase_path)?;
    let (width, height, channels) = (modulus.width(), modulus.height(), modulus.channels());
    if (width, height, channels) != (phase.width(), phase.height(), phase.channels()) {
        return Err(Error::param("ffti", "Images must have same dimensions."));
    }
    let centered = order_of(&modulus)?;
    let mut planes = Vec::with_capacity(channels);
    let mut norm = Vec::with_capacity(channels);
    let _session = fftwf::Session::begin(e.max_threads());
    for c in 0..channels {
        let missing = || Error::Internal { op: "ffti".into(), message: format!("channel {c} is missing") };
        let (a, b) = (modulus.plane(c).ok_or_else(missing)?, phase.plane(c).ok_or_else(missing)?);
        let (a, b) = if centered { (roll(a, width, height, false), roll(b, width, height, false)) } else { (a.to_vec(), b.to_vec()) };
        let scale = DFT_NORM.get(c).and_then(|key| modulus.meta.get_f64(key)).unwrap_or(1.0);
        norm.push(scale);
        // `FFTI_float`: the modulus times the double norm, the phase back to radians in single
        // precision, `as (cos p + i sin p)`, the backward transform divided by the sample count
        let pi = std::f32::consts::PI;
        let two_pi = 2.0f32 * pi;
        let data: Vec<C32> = crate::parx::collect_range(a.len(), |i| {
            let m = (f64::from(a[i]) * scale) as f32;
            let ph = b[i] * two_pi - pi;
            C32::new(m * ph.cos(), m * ph.sin())
        });
        let data = fftwf::dft_2d(&data, height, width, Dir::Backward);
        let n = (width * height) as f32;
        planes.push(crate::parx::map_collect(&data[..], |s| s.re / n));
    }
    // `new_fit_image`: the result starts with every keyword at zero.
    let mut out = Image::from_planar(width, height, channels, planes.concat())?;
    out.meta.zeroed_keywords = true;
    *e.image_mut()? = out;
    Ok(Outcome {
        messages: vec!["Fourier Transform (inverse)".to_string(), format!("Read {}, {}", p.modulus, p.phase)],
        data: Some(json!({ "modulus": p.modulus, "phase": p.phase, "order": if centered { "CENTERED" } else { "REGULAR" }, "norm": norm })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "fftd",
            aliases: &[],
            usage: "fftd modulus phase",
            summary: "Pipeline fftd: the Fourier transform of the image, as its modulus and its phase",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: true,
            parse: parse_fft,
            exec: exec_fftd,
            params: &[],
        },
        CommandSpec {
            name: "ffti",
            aliases: &[],
            usage: "ffti modulus phase",
            summary: "Pipeline ffti: the image the modulus and the phase of a transform come back to",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: true,
            parse: parse_fft,
            exec: exec_ffti,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A directory of its own for the two files of a transform.
    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("astrot_fft_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("the directory");
        d
    }

    /// An image whose samples are a smooth ramp with a Gaussian on it, one channel per `channels`.
    fn image(channels: usize) -> Image {
        let n = 32usize;
        let mut img = Image::new(n, n, channels).expect("the image");
        for (c, plane) in img.planes_mut().enumerate() {
            for (i, v) in plane.iter_mut().enumerate() {
                let (x, y) = ((i % n) as f64, (i / n) as f64);
                let d = (x - 10.0).powi(2) + (y - 20.0 - c as f64).powi(2);
                *v = (0.05 + 0.001 * (x + y) + 0.5 * (-d / 8.0).exp()) as f32;
            }
        }
        img
    }

    #[test]
    fn a_transform_comes_back() {
        let d = dir("round");
        let mut e = crate::Engine::new();
        e.cwd = d.clone();
        let was = image(1);
        e.image = Some(was.clone());
        let out = e.exec_line("fftd mod.fit pha.fit").expect("the transform runs");
        assert_eq!(out.messages[0], "Fourier Transform (direct)");
        assert_eq!(out.messages[1], "Saved mod.fit, pha.fit");
        assert!(d.join("mod.fit").exists() && d.join("pha.fit").exists());
        // The greatest modulus of the plane is kept for the way back.
        let norm = out.data.expect("the data")["norm"][0].as_f64().expect("the norm");
        assert!(norm > 0.0, "{norm}");
        let out = e.exec_line("ffti mod.fit pha.fit").expect("the transform runs");
        assert_eq!(out.messages[0], "Fourier Transform (inverse)");
        let back = e.image.as_ref().expect("the image");
        let (a, b) = (was.plane(0).expect("the plane"), back.plane(0).expect("the plane"));
        for (x, y) in a.iter().zip(b.iter()) {
            assert!((x - y).abs() < 1e-5, "{x} {y}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_three_channels_come_back() {
        let d = dir("colour");
        let mut e = crate::Engine::new();
        e.cwd = d.clone();
        let was = image(3);
        e.image = Some(was.clone());
        e.exec_line("fftd m.fit p.fit").expect("the transform runs");
        e.exec_line("ffti m.fit p.fit").expect("the transform runs");
        let back = e.image.as_ref().expect("the image");
        assert_eq!(back.channels(), 3);
        for c in 0..3 {
            for (x, y) in was.plane(c).expect("the plane").iter().zip(back.plane(c).expect("the plane").iter()) {
                assert!((x - y).abs() < 1e-5, "{c}: {x} {y}");
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_low_frequencies_sit_in_the_middle() {
        let d = dir("centred");
        let mut e = crate::Engine::new();
        e.cwd = d.clone();
        // A flat image has nothing but the sample of no frequency, and the roll of the command
        // puts it in the middle of the modulus, half a width and half a height away.
        e.image = Some(Image::new(16, 8, 1).expect("the image"));
        {
            let img = e.image_mut().expect("the image");
            for v in img.planes_mut().next().expect("the plane") {
                *v = 0.25;
            }
        }
        e.exec_line("fftd m.fit p.fit").expect("the transform runs");
        let modulus = astrot_io::load(d.join("m.fit")).expect("the modulus");
        let plane = modulus.plane(0).expect("the plane");
        let at = |x: usize, y: usize| plane[y * 16 + x];
        assert!((at(8, 4) - 1.0).abs() < 1e-6, "{}", at(8, 4));
        assert!(at(0, 0) < 1e-6, "{}", at(0, 0));
        // The keyword of the order is what `ffti` reads to know where the low frequencies are.
        assert_eq!(modulus.meta.get_str(DFT_ORD), Some("CENTERED"));
        assert_eq!(modulus.meta.get_str(DFT_TYPE), Some("SPECTRUM"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_the_transform_refuses() {
        let d = dir("refuse");
        let mut e = crate::Engine::new();
        e.cwd = d.clone();
        e.image = Some(image(1));
        // The two names of the command line are both needed.
        assert!(e.exec_line("fftd m.fit").is_err());
        e.exec_line("fftd m.fit p.fit").expect("the transform runs");
        // A phase of another size is not the other half of the same transform.
        let small = Image::new(4, 4, 1).expect("the image");
        astrot_fits::write_image(d.join("small.fit"), &small, SampleFormat::F32).expect("the file");
        assert!(e.exec_line("ffti m.fit small.fit").is_err());
        // A file that carries no order is not the image of a transform.
        assert!(e.exec_line("ffti small.fit small.fit").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
