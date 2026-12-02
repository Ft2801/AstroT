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
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use astrot_filters::wavelet_denoise::{
    self, ANSCOMBE_FLOAT_SCALE, ANSCOMBE_USHORT_SCALE, DenoiseParams, WD_BISHRINK, WD_MAX_PLAN, WD_SIGMA_PER_BAND, WD_THRESHOLD,
};
use astrot_filters::wavelets;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::misc::strtod_prefix;
use super::seqproc::{self, SeqJob, take_prefix};
use super::sequence::load_sequence;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// Canonical parameters of `atrous` and `seqatrous`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct AtrousParams {
    /// `nbr_plan`, the number of wavelet planes (2 or more).
    pub(crate) layers: Option<i64>,
    /// `type`: 1 linear, 2 B3-spline.
    pub(crate) kind: Option<i64>,
    /// Per-layer reconstruction coefficients, in layer order.
    #[serde(default)]
    pub(crate) coef: Vec<f64>,
    /// `-denoise`.
    #[serde(default)]
    pub(crate) denoise: bool,
    /// `-bishrink` (1, the default) or `-threshold` (0).
    #[serde(default = "default_method")]
    pub(crate) method: i64,
    /// `-soft` (default) or `-hard`.
    #[serde(default = "default_true")]
    pub(crate) soft: bool,
    /// `-perband`: every detail scale measures its own sigma.
    #[serde(default)]
    pub(crate) perband: bool,
    /// `-anscombe`: transform in the Anscombe variance-stabilising domain.
    #[serde(default)]
    pub(crate) anscombe: bool,
    /// `-k=`, the global k-sigma multiplier (3 is neutral).
    #[serde(default = "default_k")]
    pub(crate) k: f64,
    /// `-f1=` .. `-f6=`, the per-scale strength factors.
    #[serde(default)]
    pub(crate) f: Vec<f64>,
}

fn default_method() -> i64 {
    i64::from(WD_BISHRINK)
}

fn default_k() -> f64 {
    3.0
}

fn default_true() -> bool {
    true
}

impl Default for AtrousParams {
    fn default() -> Self {
        Self {
            layers: None,
            kind: None,
            coef: Vec::new(),
            denoise: false,
            method: default_method(),
            soft: true,
            perband: false,
            anscombe: false,
            k: default_k(),
            f: Vec::new(),
        }
    }
}

/// `parse_atrous_options`: the positional per-layer coefficients, then the option flags.
/// `allow_prefix` is true inside `seqatrous`, the only caller with `-prefix=`.
pub(super) fn parse_options(args: &[String], allow_prefix: bool) -> Result<AtrousParams> {
    let mut p = AtrousParams::default();
    let mut i = 0;
    // positional per-layer coefficients (numbers, possibly negative)
    while i < args.len() {
        let a = &args[i];
        let b = a.as_bytes();
        let is_flag = b.len() > 1 && b[0] == b'-' && !b[1].is_ascii_digit() && b[1] != b'.';
        if is_flag {
            break;
        }
        if p.coef.len() >= 7 {
            return Err(Error::param("atrous", "Too many coefficients (max 7)."));
        }
        let Some(v) = strtod_prefix(a) else { return Err(Error::param("atrous", "Wrong parameters.")) };
        p.coef.push(v);
        i += 1;
    }
    while i < args.len() {
        let a = &args[i];
        let b = a.as_bytes();
        match a.as_str() {
            "-denoise" => p.denoise = true,
            "-bishrink" => p.method = i64::from(WD_BISHRINK),
            "-threshold" => p.method = i64::from(WD_THRESHOLD),
            "-soft" => p.soft = true,
            "-hard" => p.soft = false,
            "-perband" => p.perband = true,
            "-anscombe" => p.anscombe = true,
            "-prefix=" => return Err(Error::param("prefix", "Missing argument to -prefix=, aborting.")),
            _ if a.starts_with("-prefix=") => {
                if !allow_prefix {
                    return Err(Error::param("atrous", format!("Unknown parameter {a}.")));
                }
            }
            _ if a.starts_with("-k=") => {
                p.k = strtod_prefix(&a[3..]).ok_or_else(|| Error::param("atrous", "Wrong parameters."))?;
            }
            _ if b.len() >= 4 && b[0] == b'-' && b[1] == b'f' && b[2].is_ascii_digit() && b[3] == b'=' => {
                let idx = usize::from(b[2] - b'1');
                if b[2] < b'1' || idx > 5 {
                    return Err(Error::param("atrous", "Wrong parameters."));
                }
                let v = strtod_prefix(&a[4..]).ok_or_else(|| Error::param("atrous", "Wrong parameters."))?;
                if p.f.len() < idx + 1 {
                    p.f.resize(idx + 1, 1.0);
                }
                p.f[idx] = v;
            }
            _ => return Err(Error::param("atrous", format!("Unknown parameter {a}."))),
        }
        i += 1;
    }
    Ok(p)
}

pub(crate) fn parse_atrous(args: &[String]) -> Result<Value> {
    let layers = args.first().and_then(|a| super::filters::c_int_of_strtoull(a));
    let kind = args.get(1).and_then(|a| super::filters::c_int_of_strtoull(a));
    let mut p = parse_options(args.get(2..).unwrap_or_default(), false)?;
    p.layers = layers;
    p.kind = kind;
    ser(&p)
}

/// The `-prefix=` of `seqatrous`, taken out of the option list before [`parse_options`].
fn take_seq_prefix(args: &[String]) -> Result<(Option<String>, Vec<String>)> {
    take_prefix(args)
}

fn parse_seqatrous(args: &[String]) -> Result<Value> {
    if args.len() < 3 {
        return Err(words::usage_err(
            "seqatrous sequencename nbr_layers type [c1 c2 c3 ...] [-anscombe] [-denoise] [-bishrink|-threshold] \
             [-soft|-hard] [-perband] [-k=value] [-f1=value ... -f6=value] [-prefix=]",
        ));
    }
    let (prefix, mut rest) = take_seq_prefix(&args[2..])?;
    let layers = super::filters::c_int_of_strtoull(&args[1]);
    let kind = super::filters::c_int_of_strtoull(&rest[0]);
    rest.remove(0);
    let mut p = parse_options(&rest, false)?;
    p.layers = layers;
    p.kind = kind;
    ser(&SeqAtrousParams { seq: args[0].clone(), prefix: prefix.unwrap_or_else(|| "wv_".to_string()), params: p })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct SeqAtrousParams {
    seq: String,
    prefix: String,
    #[serde(flatten)]
    params: AtrousParams,
}

/// The validated `nbr_plan` and `type`, in the engine's check order: type first, then the layer
/// count against the image size.
fn check_transform(p: &AtrousParams, width: usize, height: usize) -> Result<(usize, i32)> {
    let kind = match p.kind {
        Some(t) if t == i64::from(wavelets::TO_PAVE_LINEAR) || t == i64::from(wavelets::TO_PAVE_BSPLINE) => t as i32,
        _ => {
            return Err(Error::param(
                "type",
                format!("Wavelet: type must be {} or {}", wavelets::TO_PAVE_LINEAR, wavelets::TO_PAVE_BSPLINE),
            ));
        }
    };
    let maxplan = wavelets::max_plans(width, height);
    let layers = match p.layers {
        Some(n) if n >= 2 && n <= maxplan => n as usize,
        _ => {
            return Err(Error::param("layers", format!("Wavelet: number of plans must be between 2 and {maxplan} for this image size")));
        }
    };
    Ok((layers, kind))
}

/// The denoise parameters of the engine's `struct atrous_data`, from the canonical ones.
pub(super) fn denoise_params_of(p: &AtrousParams) -> DenoiseParams {
    let mut dp = DenoiseParams {
        enabled: p.denoise,
        method: p.method as i32,
        k: p.k as f32,
        sigma_source: if p.perband { WD_SIGMA_PER_BAND } else { wavelet_denoise::WD_SIGMA_PROPAGATED },
        soft: p.soft,
        anscombe: p.anscombe,
        ..DenoiseParams::default()
    };
    for (i, &f) in p.f.iter().enumerate().take(WD_MAX_PLAN) {
        dp.f[i] = f as f32;
    }
    dp
}

/// `atrous_transform_image` on one image: decompose, denoise, reconstruct, requantise.
fn atrous_image(img: &mut Image, layers: usize, kind: i32, p: &AtrousParams) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let dp = denoise_params_of(p);
    let coef: Vec<f32> = crate::parx::map_collect(&p.coef[..], |&c| c as f32);
    for c in 0..img.channels().min(3) {
        let (mut data, ushort) = match cfa::plan_plane(img, c) {
            Samples::Words(v) => (v.into_iter().map(f32::from).collect::<Vec<f32>>(), true),
            Samples::Floats(v) => (v, false),
        };
        if p.anscombe {
            wavelet_denoise::anscombe_forward(&mut data, if ushort { ANSCOMBE_USHORT_SCALE } else { ANSCOMBE_FLOAT_SCALE });
        }
        let mut t = wavelets::transform(&data, h, w, layers, kind)
            .ok_or_else(|| Error::param("layers", "wavelet_transform_data: bad plane number"))?;
        if !wavelet_denoise::denoise_planes(&mut t.pave, kind, layers, h, w, &dp) {
            return Err(Error::param("denoise", "wavelet_denoise_planes: the noise model could not be computed"));
        }
        let mut rec = wavelets::build(&t, &coef);
        if p.anscombe {
            wavelet_denoise::anscombe_inverse(&mut rec, if ushort { ANSCOMBE_USHORT_SCALE } else { ANSCOMBE_FLOAT_SCALE });
        }
        let out = if ushort { Samples::Words(wavelets::reget_rawdata(&rec)) } else { Samples::Floats(rec) };
        cfa::set_plan_plane(img, c, &out);
    }
    Ok(())
}

/// `atrous_log_hook`: the line the worker logs once the frame is done.
fn log_line(layers: usize, p: &AtrousParams) -> String {
    if p.denoise {
        format!("À trous wavelet transform ({layers} layers, denoise k={:.2})", p.k)
    } else {
        format!("À trous wavelet transform ({layers} layers)")
    }
}

pub(crate) fn exec_atrous(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: AtrousParams = de(v)?;
    let (w, h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    let (layers, kind) = check_transform(&p, w, h)?;
    let mut messages = Vec::new();
    super::statistics::cfa_warning(e.image()?, &mut messages);
    atrous_image(e.image_mut()?, layers, kind, &p)?;
    messages.push(log_line(layers, &p));
    Ok(Outcome { messages, data: Some(json!({ "layers": layers, "type": kind })) })
}

fn exec_seqatrous(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqAtrousParams = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let (layers, kind) = check_transform(&p.params, seq.rx, seq.ry)?;
    let job = SeqJob {
        description: "Wavelet transform",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    let message = log_line(layers, &p.params);
    let mut out = seqproc::run(e, &seq, &job, &mut |_, mut img| {
        atrous_image(&mut img, layers, kind, &p.params)?;
        Ok(vec![img])
    })?;
    out.messages.push(message);
    Ok(out)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    let s = |name, usage, summary, records_history, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Origin::Engine],
        needs_image: true,
        records_history,
        parse,
        exec,
        params: &[],
    };
    vec![s(
        "seqatrous",
        "seqatrous sequencename nbr_layers type [c1 c2 c3 ...] [-anscombe] [-denoise] [-bishrink|-threshold] \
             [-soft|-hard] [-perband] [-k=value] [-f1=value ... -f6=value] [-prefix=]",
        "Pipeline seqatrous: the same transform and denoising on every selected frame of the sequence, written \
             with the wv_ prefix",
        false,
        parse_seqatrous,
        exec_seqatrous,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// A 64x64 ramp has six usable layers (`log2(64) - 2`).
    fn ramp() -> Image {
        let (w, h) = (64usize, 64usize);
        let mut img = Image::filled(w, h, 1, 0.0).expect("the frame");
        for y in 0..h {
            for x in 0..w {
                img.set(x, y, 0, (x + y) as f32 / (w + h) as f32);
            }
        }
        img
    }

    #[test]
    fn the_options_follow_plan() {
        let p = parse_options(&w(&["1", "-1.5", "-denoise", "-threshold", "-hard", "-k=4.5", "-f2=0.5", "-anscombe"]), false)
            .expect("the options");
        assert_eq!(p.coef, vec![1.0, -1.5]);
        assert!(p.denoise);
        assert_eq!(p.method, i64::from(WD_THRESHOLD));
        assert!(!p.soft);
        assert!(p.anscombe);
        assert_eq!(p.k, 4.5);
        assert_eq!(p.f, vec![1.0, 0.5]);
        assert!(parse_options(&w(&["1", "-bogus"]), false).is_err());
        assert!(parse_options(&w(&["1", "-f7=2"]), false).is_err());
        assert!(parse_options(&w(&["1", "-prefix=x"]), false).is_err());
        assert_eq!(parse_options(&w(&["1", "-prefix=x"]), true).expect("prefix").coef, vec![1.0]);
        assert!(parse_options(&w(&["1", "2", "3", "4", "5", "6", "7", "8"]), false).is_err());
    }

    #[test]
    fn the_transform_limits_are_checked_type_first() {
        let mut p = AtrousParams { layers: Some(3), kind: Some(9), ..AtrousParams::default() };
        let err = check_transform(&p, 64, 64).expect_err("the type").to_string();
        assert!(err.contains("type must be 1 or 2"), "{err}");
        p.kind = Some(1);
        p.layers = Some(1);
        let err = check_transform(&p, 64, 64).expect_err("the layer count").to_string();
        assert!(err.contains("between 2 and 4"), "{err}");
        p.layers = Some(4);
        assert_eq!(check_transform(&p, 64, 64).expect("valid"), (4, 1));
    }

    #[test]
    fn the_dialog_values_become_the_denoise_parameters() {
        let p = AtrousParams {
            denoise: true,
            method: i64::from(WD_THRESHOLD),
            k: 4.0,
            perband: true,
            soft: false,
            f: vec![2.0, 0.5],
            ..AtrousParams::default()
        };
        let dp = denoise_params_of(&p);
        assert!(dp.enabled);
        assert_eq!(dp.method, WD_THRESHOLD);
        assert_eq!(dp.k, 4.0);
        assert_eq!(dp.sigma_source, WD_SIGMA_PER_BAND);
        assert!(!dp.soft);
        assert_eq!(dp.f[0], 2.0);
        assert_eq!(dp.f[1], 0.5);
        assert_eq!(dp.f[2], 1.0);
    }

    /// Unit coefficients rebuild the frame: the transform is exactly invertible.
    #[test]
    fn unit_coefficients_rebuild_the_frame() {
        let mut img = ramp();
        let before = img.data().to_vec();
        let p = AtrousParams { layers: Some(3), kind: Some(1), ..AtrousParams::default() };
        atrous_image(&mut img, 3, 1, &p).expect("the transform");
        for (a, b) in img.data().iter().zip(&before) {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
    }

    /// A zero weight on the first layer removes its detail: the result is a smoother frame.
    #[test]
    fn a_zero_weight_removes_that_layer() {
        let mut img = ramp();
        let before = img.data().to_vec();
        let p = AtrousParams { layers: Some(3), kind: Some(1), coef: vec![0.0], ..AtrousParams::default() };
        atrous_image(&mut img, 3, 1, &p).expect("the transform");
        let changed = img.data().iter().zip(&before).filter(|(a, b)| (**a - *b).abs() > 1e-4).count();
        assert!(changed > 0, "the first layer carries the finest detail");
    }

    /// The whole command runs through the engine and reports the engine's log line.
    #[test]
    fn the_command_runs_and_logs_its_layers() {
        let mut e = Engine::new();
        e.image = Some(ramp());
        let out = e.exec_line("atrous 3 1").expect("the command");
        assert!(out.messages.iter().any(|m| m.contains("À trous wavelet transform (3 layers)")), "{:?}", out.messages);
        let out = e.exec_line("atrous 3 2 -denoise -k=4").expect("the command");
        assert!(out.messages.iter().any(|m| m.contains("denoise k=4.00")), "{:?}", out.messages);
        assert!(e.exec_line("atrous 1 1").is_err());
        assert!(e.exec_line("atrous 3 7").is_err());
    }

    /// `seqatrous` defaults its output prefix to `wv_` and keeps `-prefix=` when given.
    #[test]
    fn the_sequence_form_takes_its_prefix() {
        let p: SeqAtrousParams =
            de(&parse_seqatrous(&w(&["s", "3", "1", "1", "0.5", "-denoise", "-prefix=zz_"])).expect("parse")).expect("deserialize");
        assert_eq!((p.seq.as_str(), p.prefix.as_str()), ("s", "zz_"));
        assert_eq!(p.params.coef, vec![1.0, 0.5]);
        assert!(p.params.denoise);
        let p: SeqAtrousParams = de(&parse_seqatrous(&w(&["s", "3", "1"])).expect("parse")).expect("deserialize");
        assert_eq!(p.prefix, "wv_");
        assert!(parse_seqatrous(&w(&["s", "3"])).is_err());
    }
}
