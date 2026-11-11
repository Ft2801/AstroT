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

use astrot_background::auto::{AutoGrad, Correction};
use astrot_background::{Dither, Model, Planes, Sample};
use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::sequence::load_sequence;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

mod words_serde {
    use serde::{Deserialize, Deserializer};

    /// The canonical JSON of `subsky`/`seqsubsky` keeps the argument words verbatim; the
    /// generated dialog supplies them either as an array or as the whole command line of one text
    /// field, and both are accepted here. The serialising half is the plain one, so only the
    /// reading direction is written out.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
        use serde::de::Error;

        #[derive(Deserialize)]
        #[serde(untagged)]
        enum WordsForm {
            List(Vec<String>),
            Text(String),
        }
        match WordsForm::deserialize(d)? {
            WordsForm::List(v) => Ok(v),
            WordsForm::Text(t) => crate::words::split(&t).map_err(|e| Error::custom(e.to_string())),
        }
    }
}

/// One sample position of the `samples_at` array: `[x, y]` or `{"x": .., "y": ..}`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum PosForm {
    Pair([i64; 2]),
    Named { x: i64, y: i64 },
}

impl PosForm {
    fn pair(&self) -> Option<(i32, i32)> {
        let (x, y) = match self {
            Self::Pair([x, y]) => (*x, *y),
            Self::Named { x, y } => (*x, *y),
        };
        ((0..=100_000).contains(&x) && (0..=100_000).contains(&y)).then_some((x as i32, y as i32))
    }
}

/// The parameters of `subsky`/`seqsubsky`: the argument words of the command line, or the
/// structured fields of the window, which `words()` turns into the same words. `samples_at` is
/// not part of the words: it carries the sample positions picked on the canvas.
#[derive(Debug, Default, Deserialize)]
struct SubskyParams {
    #[serde(default, with = "words_serde")]
    words: Vec<String>,
    /// Name of the sequence of the window (`seqsubsky`); the command line carries it in `words`.
    #[serde(default)]
    seq: Option<String>,
    /// `poly` (the default), `rbf` or `auto`.
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    degree: Option<i64>,
    /// Degree of the stiff polynomial of the automatic model (1 to 6), `-degree=` there.
    #[serde(default)]
    auto_degree: Option<i64>,
    #[serde(default)]
    samples: Option<i64>,
    #[serde(default)]
    tolerance: Option<f64>,
    #[serde(default)]
    smooth: Option<f64>,
    #[serde(default)]
    existing: Option<bool>,
    #[serde(default)]
    dither: Option<bool>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    scale: Option<f64>,
    #[serde(default)]
    smoothness: Option<f64>,
    #[serde(default)]
    protect: Option<bool>,
    #[serde(default)]
    protect_threshold: Option<f64>,
    #[serde(default)]
    protect_amount: Option<f64>,
    #[serde(default)]
    simplified: Option<bool>,
    #[serde(default)]
    downsample: Option<i64>,
    #[serde(default)]
    samples_at: Option<Vec<PosForm>>,
}

impl SubskyParams {
    /// The argument words of the command, built from the words themselves when the caller gave
    /// them (the command line) and from the structured fields of the window otherwise.
    fn args(&self) -> Vec<String> {
        if !self.words.is_empty() {
            return self.words.clone();
        }
        let method = self.method.as_deref().unwrap_or("poly");
        let mut w: Vec<String> = Vec::new();
        if method.eq_ignore_ascii_case("auto") {
            w.push("-auto".into());
            if let Some(v) = self.scale {
                w.push(format!("-scale={v}"));
            }
            if let Some(v) = self.smoothness {
                w.push(format!("-smoothness={v}"));
            }
            if self.protect == Some(false) {
                w.push("-noprotect".into());
            }
            if let Some(v) = self.protect_threshold {
                w.push(format!("-protect_threshold={v}"));
            }
            if let Some(v) = self.protect_amount {
                w.push(format!("-protect_amount={v}"));
            }
            if self.simplified == Some(true) {
                w.push("-simplified".into());
            }
            if let Some(v) = self.auto_degree {
                w.push(format!("-degree={v}"));
            }
            if let Some(v) = self.downsample {
                w.push(format!("-downsample={v}"));
            }
            if let Some(v) = self.mode.as_deref() {
                w.push(format!("-mode={v}"));
            }
            if self.dither == Some(true) {
                w.push("-dither".into());
            }
        } else {
            if method.eq_ignore_ascii_case("rbf") {
                w.push("-rbf".into());
            } else {
                w.push(self.degree.unwrap_or(3).to_string());
            }
            if let Some(v) = self.samples {
                w.push(format!("-samples={v}"));
            }
            if let Some(v) = self.tolerance {
                w.push(format!("-tolerance={v}"));
            }
            if self.smooth.is_some() && method.eq_ignore_ascii_case("rbf") {
                w.push(format!("-smooth={}", self.smooth.unwrap_or(0.5)));
            }
            if self.existing == Some(true) {
                w.push("-existing".into());
            }
        }
        if self.dither == Some(true) {
            w.push("-dither".into());
        }
        w
    }

    /// The sample positions of the canvas, in image pixels.
    fn positions(&self) -> Vec<(i32, i32)> {
        self.samples_at.iter().flatten().filter_map(PosForm::pair).collect()
    }
}

/// The parse of `subsky`: the words stay the surface of the command line, and the structured
/// fields the window reads are added next to them (a line that does not parse keeps its words
/// alone, so the error of the reference comes from `exec`).
fn parse_subsky_words(args: &[String]) -> Result<Value> {
    let d = AutoGrad::default();
    let auto = |o: &AutoOpts| {
        json!({
            "method": "auto",
            "scale": o.auto.scale,
            "smoothness": o.auto.smoothness,
            "protect": o.auto.protect,
            "protect_threshold": o.auto.protect_threshold,
            "protect_amount": o.auto.protect_amount,
            "simplified": o.auto.simplified,
            "auto_degree": o.auto.degree,
            "downsample": o.auto.downsample,
            "mode": if o.mode == Correction::Divide { "divide" } else { "subtract" },
            "dither": o.dither,
        })
    };
    let samples = |o: &Opts| {
        json!({
            "method": match o.model { Model::Rbf(_) => "rbf", Model::Polynomial(_) => "poly" },
            "degree": match o.model { Model::Polynomial(d) => i64::from(d), Model::Rbf(_) => 3 },
            "samples": o.samples,
            "tolerance": o.tolerance,
            "smooth": match o.model { Model::Rbf(v) => v, Model::Polynomial(_) => 0.5 },
            "existing": o.existing,
            "dither": o.dither,
        })
    };
    let defaults = json!({
        "scale": d.scale,
        "smoothness": d.smoothness,
        "protect": d.protect,
        "protect_threshold": d.protect_threshold,
        "protect_amount": d.protect_amount,
        "simplified": d.simplified,
        "auto_degree": d.degree,
        "downsample": d.downsample,
        "mode": "subtract",
        "degree": 3,
        "samples": 20,
        "tolerance": 1.0,
        "smooth": 0.5,
        "existing": false,
        "dither": false,
    });
    let fields = match parse_opts(args, false, &mut Vec::new()) {
        Ok(BgOpts::Auto(o)) => auto(&o),
        Ok(BgOpts::Samples(o)) => samples(&o),
        Err(_) => json!({}),
    };
    let mut out = defaults;
    if let (Some(base), Some(over)) = (out.as_object_mut(), fields.as_object()) {
        for (k, v) in over {
            base.insert(k.clone(), v.clone());
        }
        base.insert("words".into(), json!(args));
        base.insert("samples_at".into(), json!([]));
        // `seqsubsky` names its sequence in the first word: the window shows it in its own row.
        base.insert("seq".into(), json!(args.first().filter(|a| !a.starts_with('-')).cloned().unwrap_or_default()));
    }
    Ok(out)
}

/// The parse of `seqsubsky`: the first word names the sequence, the rest is the common line of
/// `subsky`, and the window reads every field on its own row.
fn parse_seqsubsky(args: &[String]) -> Result<Value> {
    let (seq, rest) = match args.split_first() {
        Some((first, rest)) if !first.starts_with('-') => (first.clone(), rest.to_vec()),
        _ => (String::new(), args.to_vec()),
    };
    let mut out = parse_subsky_words(&rest)?;
    if let Some(base) = out.as_object_mut() {
        base.insert("seq".into(), json!(seq));
        base.insert("words".into(), json!(args));
    }
    Ok(out)
}

/// Options of `process_subsky`.
#[derive(Debug, Clone)]
struct Opts {
    model: Model,
    samples: usize,
    tolerance: f64,
    dither: bool,
    prefix: Option<String>,
    /// Sample positions given by the caller (`-samples_at=` or the `samples_at` array of the
    /// dialog). Empty: the automatic grid of `generate_samples`.
    positions: Vec<(i32, i32)>,
    /// True when the caller said the samples are the existing ones (`-existing`).
    existing: bool,
}

/// Options of the sample-free `-auto` branch of `process_subsky`.
#[derive(Debug, Clone)]
struct AutoOpts {
    auto: AutoGrad,
    mode: Correction,
    dither: bool,
    prefix: Option<String>,
}

/// Both methods of the command, the sample-based one and the automatic one.
#[derive(Debug, Clone)]
enum BgOpts {
    Samples(Opts),
    Auto(AutoOpts),
}

fn invalid(arg: &str) -> Error {
    Error::param("subsky", format!("Invalid argument to {arg}, aborting."))
}

/// `-samples_at=x1,y1;x2,y2;...`: the sample positions picked by hand, in image pixels with the
/// origin at the top left (the orientation the luminance of `generate_samples` walks).
fn parse_positions(v: &str) -> Option<Vec<(i32, i32)>> {
    let mut out = Vec::new();
    for pair in v.split([';', '|']).map(str::trim).filter(|p| !p.is_empty()) {
        let (x, y) = pair.split_once(',')?;
        let x = super::registration::strtoull(x.trim())?;
        let y = super::registration::strtoull(y.trim())?;
        if !(0..=100_000).contains(&x) || !(0..=100_000).contains(&y) {
            return None;
        }
        out.push((x as i32, y as i32));
    }
    (!out.is_empty()).then_some(out)
}

/// The option loop of the `-auto` branch of `process_subsky`; `words` starts after `-auto`.
fn parse_auto_opts(words: &[String], is_seq: bool) -> Result<AutoOpts> {
    let mut o = AutoOpts { auto: AutoGrad::default(), mode: Correction::Subtract, dither: is_seq, prefix: None };
    for arg in words {
        let a = arg.as_str();
        if let (true, Some(v)) = (is_seq, a.strip_prefix("-prefix=")) {
            // the reference replaces the prefix here instead of refusing the second one
            if v.is_empty() {
                return Err(Error::param("subsky", format!("Missing argument to {a}, aborting.")));
            }
            o.prefix = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-scale=") {
            match super::misc::strtod_prefix(v) {
                Some(x) if (1.0..=10.0).contains(&x) => o.auto.scale = x,
                _ => return Err(invalid(a)),
            }
        } else if let Some(v) = a.strip_prefix("-smoothness=") {
            match super::misc::strtod_prefix(v) {
                Some(x) if x >= 0.0 => o.auto.smoothness = x,
                _ => return Err(invalid(a)),
            }
        } else if a == "-noprotect" {
            o.auto.protect = false;
        } else if let Some(v) = a.strip_prefix("-protect_threshold=") {
            match super::misc::strtod_prefix(v) {
                Some(x) if (0.0..=1.0).contains(&x) => o.auto.protect_threshold = x,
                _ => return Err(invalid(a)),
            }
        } else if let Some(v) = a.strip_prefix("-protect_amount=") {
            match super::misc::strtod_prefix(v) {
                Some(x) if (0.0..=1.0).contains(&x) => o.auto.protect_amount = x,
                _ => return Err(invalid(a)),
            }
        } else if a == "-simplified" {
            o.auto.simplified = true;
        } else if let Some(v) = a.strip_prefix("-degree=") {
            match super::registration::strtoull(v) {
                Some(d) if (1..=6).contains(&d) => o.auto.degree = d as usize,
                _ => return Err(Error::param("subsky", "Polynomial degree must be within the [1, 6] range.")),
            }
        } else if let Some(v) = a.strip_prefix("-downsample=") {
            match super::registration::strtoull(v) {
                Some(d) if matches!(d, 1 | 2 | 4 | 8) => o.auto.downsample = d as usize,
                _ => return Err(Error::param("subsky", "Downsample must be one of 1, 2, 4, 8.")),
            }
        } else if let Some(v) = a.strip_prefix("-mode=") {
            o.mode = match v {
                "subtract" => Correction::Subtract,
                "divide" => Correction::Divide,
                _ => return Err(Error::param("subsky", "Mode must be 'subtract' or 'divide'.")),
            };
        } else if is_seq && a == "-nodither" {
            o.dither = false;
        } else if !is_seq && a == "-dither" {
            o.dither = true;
        } else {
            return Err(Error::param("subsky", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(o)
}

/// Both methods: `-auto` selects the sample-free model, anything else the sample-based one.
fn parse_opts(words: &[String], is_seq: bool, messages: &mut Vec<String>) -> Result<BgOpts> {
    if words.first().map(String::as_str) == Some("-auto") {
        return parse_auto_opts(&words[1..], is_seq).map(BgOpts::Auto);
    }
    parse_samples_opts(words, is_seq, messages).map(BgOpts::Samples)
}

/// The option loop of `process_subsky`; `words` starts at the model argument.
fn parse_samples_opts(words: &[String], is_seq: bool, messages: &mut Vec<String>) -> Result<Opts> {
    let Some(first) = words.first() else {
        return Err(Error::param("subsky", "Polynomial degree order must be within the [1, 4] range."));
    };
    let rbf = first == "-rbf";
    let mut degree = 0u8;
    if !rbf {
        match super::registration::strtoull(first) {
            Some(d) if (1..=4).contains(&d) => degree = d as u8,
            _ => return Err(Error::param("subsky", "Polynomial degree order must be within the [1, 4] range.")),
        }
    }
    let mut o = Opts {
        model: Model::Polynomial(degree.max(1)),
        samples: 20,
        tolerance: 1.0,
        dither: is_seq,
        prefix: None,
        positions: Vec::new(),
        existing: false,
    };
    let mut smooth = 0.5f64;
    for arg in &words[1..] {
        let a = arg.as_str();
        if let (true, Some(v)) = (is_seq, a.strip_prefix("-prefix=")) {
            if o.prefix.is_some() {
                return Err(Error::param("subsky", "There can be only one prefix argument"));
            }
            if v.is_empty() {
                return Err(Error::param("subsky", format!("Missing argument to {a}, aborting.")));
            }
            o.prefix = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-samples=") {
            match super::registration::strtoull(v) {
                Some(s) if s > 1 => o.samples = s.min(100_000) as usize,
                _ => return Err(invalid(a)),
            }
        } else if let Some(v) = a.strip_prefix("-tolerance=") {
            match super::misc::strtod_prefix(v) {
                Some(t) if t >= 0.0 => o.tolerance = t,
                _ => return Err(invalid(a)),
            }
        } else if let Some(v) = a.strip_prefix("-smooth=") {
            match super::misc::strtod_prefix(v) {
                Some(s) if (0.0..=1.0).contains(&s) => smooth = s,
                _ => return Err(invalid(a)),
            }
            if !rbf {
                messages.push("smooth parameter is unused with the polynomial model, ignoring.".into());
            }
        } else if is_seq && a == "-nodither" {
            o.dither = false;
        } else if !is_seq && a == "-dither" {
            o.dither = true;
        } else if let Some(v) = a.strip_prefix("-samples_at=") {
            let mut parsed = parse_positions(v).ok_or_else(|| invalid(a))?;
            o.positions.append(&mut parsed);
        } else if !is_seq && a == "-existing" {
            o.existing = true;
        } else {
            return Err(Error::param("subsky", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if rbf {
        o.model = Model::Rbf(smooth);
    }
    Ok(o)
}

/// Seed for the dithering generator (the engine seeds from `/dev/urandom`).
fn dither_seed(salt: u64) -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    t ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// The image's channels as the engine holds them.
fn planes_of(img: &Image) -> Planes {
    let samples: Vec<Samples> = crate::parx::collect_range(img.channels(), |c| cfa::plan_plane(img, c));
    if samples.iter().all(|s| matches!(s, Samples::Words(_))) {
        Planes::Words(samples.into_iter().map(|s| if let Samples::Words(v) = s { v } else { Vec::new() }).collect())
    } else {
        Planes::Floats(
            samples
                .into_iter()
                .map(|s| match s {
                    Samples::Floats(v) => v,
                    Samples::Words(v) => crate::parx::map_collect(&v[..], |&x| f32::from(x) / 65535.0),
                })
                .collect(),
        )
    }
}

/// Writes planes back into the image (same sample kind as read).
fn store_planes(img: &mut Image, p: &Planes) {
    match p {
        Planes::Words(v) => {
            for (c, d) in v.iter().enumerate() {
                cfa::set_plan_plane(img, c, &Samples::Words(d.clone()));
            }
        }
        Planes::Floats(v) => {
            for (c, d) in v.iter().enumerate() {
                cfa::set_plan_plane(img, c, &Samples::Floats(d.clone()));
            }
        }
    }
}

/// `split_cfa_ushort` / `split_cfa_float` on a mono plane: c0 = (x, y), c1 = (x + 1, y),
/// c2 = (x, y + 1), c3 = (x + 1, y + 1); odd last row and column dropped.
fn split4(p: &Planes, w: usize, h: usize) -> [Planes; 4] {
    let (w2, h2) = (w / 2, h / 2);
    fn quad<T: Copy>(d: &[T], w: usize, w2: usize, h2: usize) -> [Vec<T>; 4] {
        let mut q: [Vec<T>; 4] = std::array::from_fn(|_| Vec::with_capacity(w2 * h2));
        for y in 0..h2 {
            for x in 0..w2 {
                let (r0, r1) = (2 * y * w, (2 * y + 1) * w);
                q[0].push(d[r0 + 2 * x]);
                q[1].push(d[r0 + 2 * x + 1]);
                q[2].push(d[r1 + 2 * x]);
                q[3].push(d[r1 + 2 * x + 1]);
            }
        }
        q
    }
    match p {
        Planes::Words(v) => quad(&v[0], w, w2, h2).map(|d| Planes::Words(vec![d])),
        Planes::Floats(v) => quad(&v[0], w, w2, h2).map(|d| Planes::Floats(vec![d])),
    }
}

/// `merge_cfa`: positional interleave of the four sub-images (`2 w2 x 2 h2`).
fn merge4(q: &[Planes; 4], w2: usize, h2: usize) -> Planes {
    fn inter<T: Copy + Default>(q: [&[T]; 4], w2: usize, h2: usize) -> Vec<T> {
        let w = 2 * w2;
        let mut out = vec![T::default(); w * 2 * h2];
        for y in 0..h2 {
            for x in 0..w2 {
                let i = x + y * w2;
                out[2 * x + 2 * y * w] = q[0][i];
                out[2 * x + 1 + 2 * y * w] = q[1][i];
                out[2 * x + (2 * y + 1) * w] = q[2][i];
                out[2 * x + 1 + (2 * y + 1) * w] = q[3][i];
            }
        }
        out
    }
    match (&q[0], &q[1], &q[2], &q[3]) {
        (Planes::Words(a), Planes::Words(b), Planes::Words(c), Planes::Words(d)) => {
            Planes::Words(vec![inter([&a[0], &b[0], &c[0], &d[0]], w2, h2)])
        }
        _ => {
            let f = |p: &Planes| -> Vec<f32> {
                match p {
                    Planes::Floats(v) => v[0].clone(),
                    Planes::Words(v) => v[0].iter().map(|&x| f32::from(x) / 65535.0).collect(),
                }
            };
            let (a, b, c, d) = (f(&q[0]), f(&q[1]), f(&q[2]), f(&q[3]));
            Planes::Floats(vec![inter([&a, &b, &c, &d], w2, h2)])
        }
    }
}

/// Replaces the image data by a (possibly smaller) mono plane set, keeping the metadata.
fn replace_mono(img: &mut Image, p: &Planes, w: usize, h: usize) -> Result<()> {
    if img.width() == w && img.height() == h {
        store_planes(img, p);
        return Ok(());
    }
    let mut out = Image::from_planar(w, h, 1, vec![0f32; w * h])?;
    out.meta = img.meta.clone();
    store_planes(&mut out, p);
    *img = out;
    Ok(())
}

/// Median of a mono plane set for the CFA sub-channel check (`statistics(..., STATS_BASIC)`).
fn plane_median(p: &Planes) -> f64 {
    match p {
        Planes::Words(v) => astrot_stats::robust::histogram_median_u16(&mut v[0].clone()),
        Planes::Floats(v) => astrot_stats::robust::histogram_median_f32(&v[0]),
    }
}

/// `auto_gradient_image_hook`: the automatic model on every channel of the loaded image.
fn exec_subsky_auto(e: &mut Engine, o: &AutoOpts) -> Result<Outcome> {
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let mut planes = planes_of(img);
    let mut messages = Vec::new();
    let mut rng = Dither::new(dither_seed(2));
    astrot_background::auto::apply(&mut planes, w, h, &o.auto, o.mode, o.dither.then_some(&mut rng), &mut messages)
        .map_err(|_| Error::param("subsky", "Automatic gradient removal failed."))?;
    store_planes(img, &planes);
    let correction = if o.mode == Correction::Divide { "divide" } else { "subtract" };
    Ok(Outcome { messages, data: Some(json!({"method": "auto", "model": o.auto.log_name(), "correction": correction})) })
}

/// `remove_gradient_from_image` / `remove_gradient_from_cfa_image` on the loaded image, with the
/// sample-based models.
fn exec_subsky_samples(e: &mut Engine, o: &Opts, mut messages: Vec<String>) -> Result<Outcome> {
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let is_cfa = img.channels() == 1 && cfa::validated_bayer(img).is_some();
    let mut planes = planes_of(img);
    // generate_background_samples
    let mut samples = if o.positions.is_empty() {
        astrot_background::generate_samples(&planes, w, h, o.samples, o.tolerance).map_err(|err| {
            Error::param("subsky", format!("Failed to generate background samples for image: {err}\nError generating background samples"))
        })?
    } else {
        astrot_background::samples_at_positions(&planes, w, h, &o.positions).map_err(|err| {
            Error::param(
                "subsky",
                format!("Failed to measure the background samples of the image: {err}\nError measuring background samples"),
            )
        })?
    };
    if planes.channels() > 1 {
        astrot_background::update_median_samples(&mut samples, &planes, w, h);
    }
    let mut rng = Dither::new(dither_seed(0));
    if is_cfa {
        let quads = split4(&planes, w, h);
        let (w2, h2) = (w / 2, h / 2);
        for q in &quads {
            if plane_median(q) as f32 <= 0.0 {
                return Err(Error::param(
                    "subsky",
                    "Subchannel with negative median detected: removing the gradient on negative images is not supported",
                ));
            }
        }
        let mut out: [Planes; 4] = quads.clone();
        for (k, q) in quads.iter().enumerate() {
            let sub: Vec<Sample> = astrot_background::rescale_samples_for_cfa(&samples, q, w2, h2);
            let mut qq = q.clone();
            astrot_background::apply(&mut qq, w2, h2, &sub, o.model, o.dither.then_some(&mut rng), false, &mut messages)
                .map_err(|m| Error::param("subsky", format!("Not enough samples.\n{m}")))?;
            out[k] = qq;
        }
        planes = merge4(&out, w2, h2);
        replace_mono(img, &planes, 2 * w2, 2 * h2)?;
        messages.push(format!("Background with {} interpolation computed for CFA image.", o.model.log_name()));
    } else {
        // remove_gradient_from_image re-measures the medians of every channel
        astrot_background::update_median_samples(&mut samples, &planes, w, h);
        astrot_background::apply(&mut planes, w, h, &samples, o.model, o.dither.then_some(&mut rng), true, &mut messages)
            .map_err(|m| Error::param("subsky", format!("Not enough samples.\n{m}")))?;
        store_planes(img, &planes);
        messages.push(format!("Background with {} interpolation computed.", o.model.log_name()));
    }
    let n = samples.len();
    Ok(Outcome { messages, data: Some(json!({"samples": n, "model": o.model.log_name()})) })
}

/// `process_subsky`: both branches start from the same words.
fn exec_subsky(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SubskyParams = de(v)?;
    let mut messages = Vec::new();
    match parse_opts(&p.args(), false, &mut messages)? {
        BgOpts::Auto(o) => exec_subsky_auto(e, &o),
        BgOpts::Samples(mut o) => {
            if o.positions.is_empty() {
                o.positions = p.positions();
            }
            if o.positions.is_empty() && o.existing {
                messages.push("subsky: no existing samples, using auto (BKG-002)".into());
            }
            exec_subsky_samples(e, &o, messages)
        }
    }
}

/// One frame of the automatic model in `seqsubsky` (`background_image_hook`, `-auto` branch).
fn subsky_frame_auto(img: &mut Image, o: &AutoOpts, rng: &mut Dither, notes: &mut Vec<String>) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let mut planes = planes_of(img);
    astrot_background::auto::apply(&mut planes, w, h, &o.auto, o.mode, o.dither.then_some(rng), notes)
        .map_err(|_| Error::param("seqsubsky", "Automatic gradient removal failed."))?;
    store_planes(img, &planes);
    Ok(())
}

/// One frame of `seqsubsky` (`background_image_hook` or `bgcfa_image_hook`).
fn subsky_frame(img: &mut Image, o: &Opts, cfa_seq: bool, index: usize, rng: &mut Dither, notes: &mut Vec<String>) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let planes = planes_of(img);
    let fail = |err: &str| Error::param("seqsubsky", format!("Failed to generate background samples for image {index}: {err}"));
    if cfa_seq {
        match o.model {
            Model::Rbf(_) => notes.push(
                "Warning: RBF background removal is not recommended for CFA images. Only linear background removal is recommended."
                    .into(),
            ),
            Model::Polynomial(d) if d > 2 => notes.push(
                "Warning: polynomial background removal order > 1 is not recommended for CFA images. Only linear background removal is recommended."
                    .into(),
            ),
            Model::Polynomial(_) => {}
        }
        if cfa::validated_bayer(img).is_none() {
            return Err(Error::param("seqsubsky", "Error: unsupported CFA pattern for this operation."));
        }
        let quads = split4(&planes, w, h);
        let (w2, h2) = (w / 2, h / 2);
        let mut out: [Planes; 4] = quads.clone();
        // The four sub-channels are half the size: the hand-picked positions follow them.
        let sub_positions: Vec<(i32, i32)> = crate::parx::map_collect(&o.positions[..], |&(x, y)| (x / 2, y / 2));
        for (k, q) in quads.iter().enumerate() {
            let samples = if sub_positions.is_empty() {
                astrot_background::generate_samples(q, w2, h2, o.samples, o.tolerance)
                    .map_err(|err| Error::param("seqsubsky", format!("Failed to generate background samples for image {k}: {err}")))?
            } else {
                astrot_background::samples_at_positions(q, w2, h2, &sub_positions)
                    .map_err(|err| Error::param("seqsubsky", format!("Failed to measure background samples for image {k}: {err}")))?
            };
            let mut qq = q.clone();
            astrot_background::apply(&mut qq, w2, h2, &samples, o.model, o.dither.then_some(&mut *rng), false, notes)
                .map_err(|m| Error::param("seqsubsky", m))?;
            out[k] = qq;
        }
        let merged = merge4(&out, w2, h2);
        return replace_mono(img, &merged, 2 * w2, 2 * h2);
    }
    let mut planes = planes;
    let mut samples = if o.positions.is_empty() {
        astrot_background::generate_samples(&planes, w, h, o.samples, o.tolerance).map_err(fail)?
    } else {
        astrot_background::samples_at_positions(&planes, w, h, &o.positions)
            .map_err(|err| Error::param("seqsubsky", format!("Failed to measure background samples for image {index}: {err}")))?
    };
    if planes.channels() > 1 {
        astrot_background::update_median_samples(&mut samples, &planes, w, h);
    }
    astrot_background::apply(&mut planes, w, h, &samples, o.model, o.dither.then_some(rng), false, notes)
        .map_err(|m| Error::param("seqsubsky", m))?;
    store_planes(img, &planes);
    Ok(())
}

/// `seqsubsky`: `apply_background_extraction_to_sequence`.
fn exec_seqsubsky(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SubskyParams = de(v)?;
    // The window of the sequence command names the sequence in its own row: the words are the
    // options only, so the name is put back in front of them.
    let words = if p.words.is_empty() {
        let name = p.seq.as_deref().map(str::trim).unwrap_or_default();
        if name.is_empty() {
            return Err(Error::param("seqsubsky", "a sequence name is required"));
        }
        let mut w = vec![name.to_string()];
        w.extend(p.args());
        w
    } else {
        p.args()
    };
    let Some(name) = words.first() else {
        return Err(Error::param("seqsubsky", "a sequence name is required"));
    };
    let seq = load_sequence(e, name)?;
    let mut messages = Vec::new();
    let mut o = parse_opts(&words[1..], true, &mut messages)?;
    if let BgOpts::Samples(s) = &mut o {
        if s.positions.is_empty() {
            s.positions = p.positions();
        }
    }
    let reference = seq.find_refimage();
    let ref_path = seq.image_path(reference).ok_or_else(|| Error::param("seqsubsky", "Error reading reference metadata."))?;
    let ref_img = astrot_io::load(&ref_path)?;
    let cfa_seq = seq.nb_layers == 1 && cfa::validated_bayer(&ref_img).is_some();
    let prefix = match &o {
        BgOpts::Samples(o) => o.prefix.clone(),
        BgOpts::Auto(o) => o.prefix.clone(),
    }
    .unwrap_or_else(|| "bkg_".to_string());
    let job = super::seqproc::SeqJob {
        description: "Background Extraction",
        prefixes: vec![prefix],
        seq_for: Some(0),
        stop_on_error: false,
        format: super::seqproc::data_type_format,
    };
    let mut rng = Dither::new(dither_seed(1));
    let mut notes = Vec::new();
    let mut out = super::seqproc::run(e, &seq, &job, &mut |i, mut img| {
        match &o {
            BgOpts::Samples(o) => subsky_frame(&mut img, o, cfa_seq, i, &mut rng, &mut notes)?,
            // the automatic model treats a CFA frame as a plain mono image (no split)
            BgOpts::Auto(o) => subsky_frame_auto(&mut img, o, &mut rng, &mut notes)?,
        }
        Ok(vec![img])
    })?;
    messages.append(&mut notes);
    messages.append(&mut out.messages);
    out.messages = messages;
    Ok(out)
}

// ---------------------------------------------------------------- rgradient

/// the engine `bilinear(float *x, int w, int h, float i, float j)` (`core/arithm.c`).
fn bilinear(x: &[f32], w: usize, h: usize, i: f32, j: f32) -> f32 {
    let (ii, jj) = (i as i32, j as i32);
    let (wi, hi) = (w as i32, h as i32);
    let at = |r: i32, c: i32| x[(r.max(0).min(hi - 1) as usize) * w + c.max(0).min(wi - 1) as usize];
    let a = at(jj, ii);
    let b = at(jj + 1, ii);
    let c = at(jj, ii + 1);
    let d = at(jj + 1, ii + 1);
    let xoff = i - ii as f32;
    let yoff = j - jj as f32;
    (a * (1.0 - xoff) * (1.0 - yoff)) + (b * (1.0 - xoff) * yoff) + (c * xoff * (1.0 - yoff)) + (d * xoff * yoff)
}

/// `process_rgradient` / `rgradient_filter`: Larson-Sekanina rotational gradient,
/// `2 I(r, t) - I(r - dR, t + da) - I(r - dR, t - da)` clipped at 1, minus the global minimum.
/// Options of `rgradient`: the centre, the radial shift and the rotation, in the order of the
/// command line.
#[derive(Debug, Serialize, Deserialize)]
struct RgradientParams {
    #[serde(default)]
    words: Vec<String>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    xc: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    yc: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    dr: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    dalpha: Option<f64>,
}

impl RgradientParams {
    /// The four numbers of the line as the fields of the window give them.
    fn args(&self) -> Vec<String> {
        [self.xc, self.yc, self.dr, self.dalpha].iter().map(|v| v.map(|x| x.to_string()).unwrap_or_default()).collect()
    }
}

/// The parse of `rgradient`: the four positional numbers are read once, so the window shows them
/// on their own rows and the line keeps its words.
fn parse_rgradient(args: &[String]) -> Result<Value> {
    let n: Vec<Option<f64>> = crate::parx::map_collect(args, |a| super::misc::strtod_prefix(a));
    let at = |k: usize| n.get(k).copied().flatten();
    ser(&RgradientParams { words: args.to_vec(), xc: at(0), yc: at(1), dr: at(2), dalpha: at(3) })
}

fn exec_rgradient(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RgradientParams = de(v)?;
    let words = if p.words.is_empty() { p.args() } else { p.words.clone() };
    let img = e.image_mut()?;
    if matches!(img.meta.source_format, Some(astrot_core::SampleFormat::U8)) && !img.meta.plan_float {
        return Err(Error::unsupported("rgradient", "This process cannot be applied to 8b images"));
    }
    let (w, h) = (img.width(), img.height());
    let num = |k: usize| words.get(k).and_then(|s| super::misc::strtod_prefix(s));
    let bad =
        || Error::param("rgradient", "The coordinates cannot be greater than the size of the image. Please change their values and retry.");
    let (Some(xc), Some(yc), Some(dr), Some(da)) = (num(0), num(1), num(2), num(3)) else { return Err(bad()) };
    if xc >= w as f64 || yc >= h as f64 {
        return Err(bad());
    }
    let dalpha = std::f64::consts::PI / 180.0 * da;
    let nc = img.channels();
    let samples: Vec<Samples> = crate::parx::collect_range(nc, |c| cfa::plan_plane(img, c));
    let was_ushort = samples.iter().all(|s| matches!(s, Samples::Words(_)));
    let inv = 1.0f32 / 65535.0;
    // fits_flip_top_to_bottom: row y of the work buffers is the engine's row h - 1 - y
    let mut planes: Vec<Vec<f32>> = samples
        .iter()
        .map(|s| {
            let f: Vec<f32> = match s {
                Samples::Words(d) => crate::parx::map_collect(&d[..], |&x| f32::from(x) * inv),
                Samples::Floats(d) => d.clone(),
            };
            f.chunks_exact(w).rev().flatten().copied().collect()
        })
        .collect();
    let mut global_min = f32::MAX;
    for g in planes.iter_mut() {
        let a = g.clone();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let mut buf = g[i] + g[i];
                let (dx, dy) = (x as f64 - xc, y as f64 - yc);
                let r = (dx * dx + dy * dy).sqrt();
                let theta = dy.atan2(dx);
                let (r1, t1) = (r - dr, theta + dalpha);
                buf -= bilinear(&a, w, h, (xc + r1 * t1.cos()) as f32, (yc + r1 * t1.sin()) as f32);
                let t2 = theta - dalpha;
                buf -= bilinear(&a, w, h, (xc + r1 * t2.cos()) as f32, (yc + r1 * t2.sin()) as f32);
                g[i] = if buf > 1.0 { 1.0 } else { buf };
                if g[i] < global_min {
                    global_min = g[i];
                }
            }
        }
    }
    for (c, g) in planes.iter().enumerate() {
        let flipped: Vec<f32> = g.chunks_exact(w).rev().flatten().map(|&v| v - global_min).collect();
        let out = if was_ushort {
            Samples::Words(crate::parx::map_collect(&flipped[..], |&v| astrot_stats::robust::roundf_to_word(v * 65535.0)))
        } else {
            Samples::Floats(flipped)
        };
        cfa::set_plan_plane(img, c, &out);
    }
    Ok(Outcome { messages: vec!["Rotational gradient: processing...".into()], data: Some(json!({"min": global_min})) })
}

/// The one background tool. The method selects the model and with it the kernel of the suite it
/// comes from: the adaptive patches of TStar dialog, the polynomial and RBF of the reference
/// `subsky`, the local median of the word list, or a constant level. The mode says whether the
/// model is subtracted, divided out, or left in the frame as the extracted sky.
fn parse_background_unified(args: &[String]) -> Result<Value> {
    let mut method = "auto";
    let mut rest: Vec<String> = Vec::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-method=") {
            method = match v.to_ascii_lowercase().as_str() {
                "auto" => "auto",
                "poly" | "polynomial" => "poly",
                "rbf" => "rbf",
                "median" => "median",
                "adaptive" | "abe" => "adaptive",
                "const" | "constant" | "model" => "const",
                other => {
                    return Err(Error::param("method", format!("unknown method {other} (auto, poly, rbf, median, adaptive, const)")));
                }
            };
        } else {
            rest.push(a.clone());
        }
    }
    let sub = match method {
        "median" => super::gui_tools::parse_background(&rest)?,
        "const" => super::gui_tools::parse_backgroundextr(&rest)?,
        "adaptive" => super::process_dialogs::parse_abe(&rest)?,
        // The reference selects the model by its own flags (`-auto`, `-rbf`, or a polynomial
        // degree), so the selector is turned back into them.
        "poly" => {
            // The degree is the row of the polynomial model; the radius of the median estimator
            // is not a parameter of this one and is dropped.
            let degree = rest
                .iter()
                .find_map(|a| a.strip_prefix("-degree="))
                .map(|v| v.to_string())
                .or_else(|| rest.iter().find(|a| !a.starts_with('-') && a.parse::<f64>().is_ok()).cloned())
                .unwrap_or_else(|| "3".to_string());
            parse_subsky_words(&[degree])?
        }
        "rbf" => {
            let mut w: Vec<String> = vec!["-rbf".to_string()];
            w.extend(rest.iter().filter(|a| !a.starts_with("-degree=") && !a.starts_with("-radius=")).cloned());
            parse_subsky_words(&w)?
        }
        _ => {
            let mut w: Vec<String> = rest.clone();
            if w.is_empty() {
                w.push("-auto".to_string());
            }
            parse_subsky_words(&w)?
        }
    };
    Ok(flatten_method(method, sub))
}

/// The fields of a method kernel laid beside the selector, so the rows of the window read them.
/// The selector is written last: the kernel carries a `method` field of its own with its own
/// default, and letting it through replaced the choice of the caller with that default, so
/// `-method=const` ran the median kernel and said so.
fn flatten_method(method: &str, sub: Value) -> Value {
    let mut out = match sub {
        Value::Object(map) => Value::Object(map),
        _ => json!({}),
    };
    if let Some(map) = out.as_object_mut() {
        map.insert("method".to_string(), json!(method));
    }
    out
}

fn exec_background_unified(e: &mut Engine, p: &Value) -> Result<Outcome> {
    match p.get("method").and_then(Value::as_str).unwrap_or("auto") {
        "median" => super::gui_tools::exec_background(e, p),
        "const" => super::gui_tools::exec_backgroundextr(e, p),
        "adaptive" => super::process_dialogs::exec_abe(e, p),
        _ => exec_subsky(e, p),
    }
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    vec![
        CommandSpec {
            name: "background",
            aliases: &["backgroundextr", "background_extraction"],
            usage: "background [-method=auto|poly|rbf|median|adaptive|const] [-mode=subtract|divide] [...]",
            summary: "Background extraction: sample-free automatic model, polynomial or RBF through a grid, adaptive patches or the local median",
            origins: &[Engine, Application, Toolkit],
            needs_image: true,
            records_history: false,
            parse: parse_background_unified,
            exec: exec_background_unified,
            params: &[],
        },
        CommandSpec {
            name: "subsky",
            aliases: &[],
            usage: "subsky { -auto | -rbf | degree } [-samples=20] [-tolerance=1.0] [-smooth=0.5] [-dither] [-existing] [-samples_at=x,y;...]",
            summary: "Background gradient extraction (sample-free automatic model with `-auto`, or polynomial of degree 1 to 4 / thin-plate RBF through a grid of samples, or through the samples picked on the image)",
            origins: &[Engine, Application, Toolkit],
            needs_image: true,
            records_history: false,
            parse: parse_subsky_words,
            exec: exec_subsky,
            params: &[],
        },
        CommandSpec {
            name: "rgradient",
            aliases: &[],
            usage: "rgradient xc yc dR dalpha",
            summary: "Rotational gradient (Larson-Sekanina) around (xc, yc) with radial shift dR and rotation dalpha in degrees",
            origins: &[Engine],
            needs_image: true,
            records_history: false,
            parse: parse_rgradient,
            exec: exec_rgradient,
            params: &[],
        },
        CommandSpec {
            name: "seqsubsky",
            aliases: &[],
            usage: "seqsubsky sequencename { -auto | -rbf | degree } [-nodither] [-samples=20] [-tolerance=1.0] [-smooth=0.5] [-prefix=bkg_] [-samples_at=x,y;...]",
            summary: "Background gradient extraction on every frame of a sequence (`-auto` included)",
            origins: &[Engine, Application],
            needs_image: false,
            records_history: false,
            parse: parse_seqsubsky,
            exec: exec_seqsubsky,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame with a smooth background and no stars: every channel is a little brighter than
    /// the previous one so a mix-up between planes shows in the values.
    fn ramp(w: usize, h: usize, channels: usize) -> Image {
        let mut img = Image::filled(w, h, channels, 0.3).expect("the frame");
        for c in 0..channels {
            for y in 0..h {
                for x in 0..w {
                    img.set(x, y, c, 0.3 + 0.04 * c as f32 + 0.0004 * (x + y) as f32);
                }
            }
        }
        img
    }

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| (*s).to_string()).collect()
    }

    /// `rgradient` reads the rows of its window: the centre, the radial shift and the rotation
    /// are the four numbers of the line.
    #[test]
    fn rgradient_reads_the_rows_of_its_window() {
        let mut e = crate::Engine::new();
        e.image = Some(ramp(32, 32, 1));
        let v = json!({ "xc": 16.0, "yc": 16.0, "dr": 1.0, "dalpha": 10.0 });
        let out = e.exec_json("rgradient", &v).expect("the rows of the window run the command");
        assert_eq!(out.messages[0], "Rotational gradient: processing...");
        // The four numbers of the line still drive it, exactly as the rows do.
        e.image = Some(ramp(32, 32, 1));
        let line = e.exec_line("rgradient 16 16 1 10").expect("the line runs the command");
        assert_eq!(line.data.expect("the data")["min"], out.data.expect("the data")["min"]);
    }

    /// `-auto` selects the sample-free model; the sample-based options stay with the other branch.
    #[test]
    fn the_auto_flag_selects_the_automatic_model() {
        let o = parse_opts(&words(&["-auto"]), false, &mut Vec::new()).expect("the defaults");
        let BgOpts::Auto(a) = o else { panic!("-auto selects the automatic model") };
        assert_eq!(a.auto, AutoGrad::default());
        assert_eq!(a.mode, Correction::Subtract);
        assert!(!a.dither, "a single image is not dithered by default");
        assert!(a.prefix.is_none());
        assert_eq!(a.auto.log_name(), "multiscale");
        let o = parse_opts(&words(&["3", "-samples=20"]), false, &mut Vec::new()).expect("the samples model");
        assert!(matches!(o, BgOpts::Samples(_)), "without -auto the sample model is used");
    }

    /// Every option of the automatic model is parsed, the sequence prefix and the dither included.
    #[test]
    fn the_auto_options_are_parsed() {
        let seq = words(&[
            "-auto",
            "-scale=8",
            "-smoothness=0.5",
            "-noprotect",
            "-protect_threshold=0.1",
            "-protect_amount=0.2",
            "-simplified",
            "-degree=3",
            "-downsample=2",
            "-mode=divide",
            "-prefix=custom_",
            "-nodither",
        ]);
        let o = parse_opts(&seq, true, &mut Vec::new()).expect("the options");
        let BgOpts::Auto(a) = o else { panic!("-auto selects the automatic model") };
        assert_eq!(a.auto.scale, 8.0);
        assert_eq!(a.auto.smoothness, 0.5);
        assert!(!a.auto.protect);
        assert_eq!(a.auto.protect_threshold, 0.1);
        assert_eq!(a.auto.protect_amount, 0.2);
        assert!(a.auto.simplified);
        assert_eq!(a.auto.degree, 3);
        assert_eq!(a.auto.downsample, 2);
        assert_eq!(a.mode, Correction::Divide);
        assert_eq!(a.prefix.as_deref(), Some("custom_"));
        assert!(!a.dither, "-nodither");
        assert_eq!(a.auto.log_name(), "simplified + multiscale");
        // a sequence dithers by default, a single image only on `-dither`
        let o = parse_opts(&words(&["-auto"]), true, &mut Vec::new()).expect("the defaults");
        assert!(matches!(o, BgOpts::Auto(a) if a.dither));
        let o = parse_opts(&words(&["-auto", "-dither"]), false, &mut Vec::new()).expect("the dither");
        assert!(matches!(o, BgOpts::Auto(a) if a.dither));
        // the reference replaces the prefix instead of refusing the second one
        let o = parse_opts(&words(&["-auto", "-prefix=a_", "-prefix=b_"]), true, &mut Vec::new()).expect("two prefixes");
        assert!(matches!(o, BgOpts::Auto(a) if a.prefix.as_deref() == Some("b_")));
    }

    /// The out of range values give the messages of the reference, with its own words.
    #[test]
    fn the_auto_option_errors_match_the_reference() {
        let err = |w: &[&str], is_seq: bool| parse_opts(&words(w), is_seq, &mut Vec::new()).unwrap_err().to_string();
        assert!(err(&["-auto", "-scale=0.5"], false).contains("Invalid argument to -scale=0.5, aborting."));
        assert!(err(&["-auto", "-scale=11"], false).contains("Invalid argument to -scale=11, aborting."));
        assert!(err(&["-auto", "-smoothness=-1"], false).contains("Invalid argument to -smoothness=-1, aborting."));
        assert!(err(&["-auto", "-protect_threshold=2"], false).contains("Invalid argument to -protect_threshold=2, aborting."));
        assert!(err(&["-auto", "-protect_amount=-1"], false).contains("Invalid argument to -protect_amount=-1, aborting."));
        assert!(err(&["-auto", "-degree=7"], false).contains("Polynomial degree must be within the [1, 6] range."));
        assert!(err(&["-auto", "-degree=0"], false).contains("Polynomial degree must be within the [1, 6] range."));
        assert!(err(&["-auto", "-downsample=3"], false).contains("Downsample must be one of 1, 2, 4, 8."));
        assert!(err(&["-auto", "-mode=add"], false).contains("Mode must be 'subtract' or 'divide'."));
        assert!(err(&["-auto", "-samples=20"], false).contains("Unknown parameter -samples=20, aborting."));
        assert!(err(&["-auto", "-prefix=x"], false).contains("Unknown parameter -prefix=x, aborting."));
        assert!(err(&["-auto", "-prefix="], true).contains("Missing argument to -prefix=, aborting."));
    }

    /// `-samples_at` carries the positions picked on the canvas, and the structured fields of the
    /// window build the same words as the command line.
    #[test]
    fn hand_picked_samples_reach_the_model() {
        let o = parse_opts(&words(&["1", "-samples_at=10,20;30,40", "-samples_at=50,60"]), false, &mut Vec::new()).expect("the samples");
        let BgOpts::Samples(o) = o else { panic!("without -auto the sample model is used") };
        assert_eq!(o.positions, vec![(10, 20), (30, 40), (50, 60)]);
        assert!(!o.existing);
        let err = parse_opts(&words(&["1", "-samples_at=10"]), false, &mut Vec::new()).unwrap_err().to_string();
        assert!(err.contains("Invalid argument to -samples_at=10, aborting."), "{err}");
        // the window form: the method and the options are composed into the words of the command
        let v = json!({
            "method": "poly", "degree": 2, "samples": 8, "tolerance": 1.5, "existing": true,
            "samples_at": [[12, 34], {"x": 56, "y": 78}]
        });
        let p: SubskyParams = de(&v).expect("the structured form");
        assert_eq!(p.args(), words(&["2", "-samples=8", "-tolerance=1.5", "-existing"]));
        assert_eq!(p.positions(), vec![(12, 34), (56, 78)]);
        let v = json!({"method": "rbf", "smooth": 0.25, "samples": 12});
        let p: SubskyParams = de(&v).expect("the rbf form");
        assert_eq!(p.args(), words(&["-rbf", "-samples=12", "-smooth=0.25"]));
        let v = json!({"method": "auto", "mode": "divide", "scale": 4.0, "protect": false, "downsample": 2});
        let p: SubskyParams = de(&v).expect("the auto form");
        assert_eq!(p.args(), words(&["-auto", "-scale=4", "-noprotect", "-downsample=2", "-mode=divide"]));
        // words win over the structured fields, so the command line stays the reference surface
        let v = json!({"words": ["2", "-samples=7"], "method": "rbf"});
        let p: SubskyParams = de(&v).expect("the words form");
        assert_eq!(p.args(), words(&["2", "-samples=7"]));
    }

    /// A gradient is removed through samples measured only where the caller asked.
    #[test]
    fn subsky_removes_a_gradient_measured_on_hand_picked_samples() {
        let mut e = Engine::new();
        e.image = Some(ramp(120, 90, 1));
        let out = e.exec_line("subsky 1 -samples_at=20,20;100,20;20,70;100,70;60,45").expect("the model");
        let data = out.data.expect("the data");
        assert_eq!(data["samples"], 5);
        let img = e.image().expect("the frame");
        let (lo, hi) = img.plane(0).expect("the plane").iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        assert!(hi - lo < 0.01, "residual range {}", hi - lo);
    }

    /// `-existing` without positions keeps the automatic grid and says so.
    #[test]
    fn existing_without_samples_falls_back_to_the_grid() {
        let mut e = Engine::new();
        e.image = Some(ramp(100, 80, 1));
        let out = e.exec_line("subsky 1 -existing").expect("the model");
        assert!(out.messages.iter().any(|m| m == "subsky: no existing samples, using auto (BKG-002)"), "{:?}", out.messages);
    }

    /// The automatic model runs on every channel of the loaded image and logs the reference lines.
    #[test]
    fn subsky_auto_runs_on_the_loaded_image() {
        let mut e = Engine::new();
        e.image = Some(ramp(64, 48, 3));
        let out = e.exec_line("subsky -auto -downsample=1").expect("the model");
        let removed: Vec<&String> = out.messages.iter().filter(|m| m.starts_with("Automatic gradient removed")).collect();
        assert_eq!(removed.len(), 3, "{:?}", out.messages);
        assert_eq!(removed[0], "Automatic gradient removed from red channel.");
        assert_eq!(removed[1], "Automatic gradient removed from green channel.");
        assert_eq!(removed[2], "Automatic gradient removed from blue channel.");
        let data = out.data.expect("the data");
        assert_eq!(data["method"], "auto");
        assert_eq!(data["model"], "multiscale");
        assert_eq!(data["correction"], "subtract");
        let img = e.image().expect("the frame");
        assert_eq!((img.width(), img.height(), img.channels()), (64, 48, 3));
    }

    /// The model name follows `-simplified`, and the divide mode is reported as such.
    #[test]
    fn subsky_auto_reports_the_model_it_used() {
        let mut e = Engine::new();
        e.image = Some(ramp(48, 40, 1));
        let out = e.exec_line("subsky -auto -simplified -degree=2 -mode=divide -downsample=2").expect("the model");
        let data = out.data.expect("the data");
        assert_eq!(data["model"], "simplified + multiscale");
        assert_eq!(data["correction"], "divide");
        assert!(out.messages.contains(&"Automatic gradient removed from monochrome channel.".to_string()));
    }

    /// A frame too small for the downsampled model is refused, not silently left alone.
    #[test]
    fn a_frame_too_small_for_the_model_is_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(1, 1, 1, 0.5).expect("the frame"));
        let err = e.exec_line("subsky -auto").expect_err("too small").to_string();
        assert!(err.contains("Automatic gradient removal failed."), "{err}");
    }

    /// One frame of a sequence is corrected in place, with the log line of the reference.
    #[test]
    fn a_sequence_frame_is_corrected_in_place() {
        let mut img = ramp(40, 32, 1);
        let before = img.plane(0).expect("the plane").to_vec();
        let auto = AutoGrad { downsample: 2, ..AutoGrad::default() };
        let o = AutoOpts { auto, mode: Correction::Subtract, dither: false, prefix: None };
        let mut rng = Dither::new(1);
        let mut notes = Vec::new();
        subsky_frame_auto(&mut img, &o, &mut rng, &mut notes).expect("the frame");
        assert_eq!(notes, vec!["Automatic gradient removed from monochrome channel.".to_string()]);
        assert_eq!((img.width(), img.height(), img.channels()), (40, 32, 1));
        let after = img.plane(0).expect("the plane");
        assert!(after.iter().all(|v| v.is_finite()));
        assert_ne!(after, &before[..], "the frame was processed");
    }
}
