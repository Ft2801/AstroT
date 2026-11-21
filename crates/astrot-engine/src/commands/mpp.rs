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

use astrot_core::{Error, Result};
use astrot_register::mpp::config::{MppAlignMode, MppAviBayer, MppConfig, MppDebayer, MppStackMethod};
use astrot_register::mpp::derot::DiscDerot;
use astrot_register::mpp::driver::{
    MppRun, StackOutput, mpp_analyze, mpp_bitdepth_from_fits_bitpix, mpp_compute_shifts, mpp_recompute_qualities, mpp_stack_apply,
    seed_from_translations,
};
use astrot_register::mpp::sidecar;
use astrot_register::mpp::warp_stack::DerotMapProvider;
use astrot_seq::{SeqType, Sequence};
use serde_json::Value;

use super::sequence::load_sequence;
use crate::registry::{CommandSpec, Origin::*};
use crate::{Engine, Outcome};

/// the engine `mpp_flag_status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlagStatus {
    Ok,
    NotForMode,
    InvalidValue,
}

/// The parsed tail of one of the three mpp commands. Every field is the raw
/// the engine flag spelling; application onto `MppConfig` happens in `apply_flags`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct MppArgs {
    /// `word[1]`: sequence name.
    pub(crate) seqname: String,
    /// `-out=`.
    pub(crate) out: Option<String>,
    /// `-scale=` (1.0..3.0).
    pub(crate) scale: Option<f64>,
    /// `-stack-percent=`.
    pub(crate) stack_percent: Option<i32>,
    /// `-stack-frames=`.
    pub(crate) stack_frames: Option<i32>,
    /// `-engine=patch|warp`.
    pub(crate) engine: Option<String>,
    /// `-debayer=`.
    pub(crate) debayer: Option<String>,
    /// `-skip-failed-aps`.
    pub(crate) skip_failed_aps: bool,
    /// `-bg-fraction=`.
    pub(crate) bg_fraction: Option<f64>,
    /// `-bg-blend=`.
    pub(crate) bg_blend: Option<f64>,
    /// `-32b`.
    pub(crate) out_32b: bool,
    /// `-half-box=`.
    pub(crate) half_box: Option<i32>,
    /// `-search-width=`.
    pub(crate) search_width: Option<i32>,
    /// `-search-global=`.
    pub(crate) search_global: Option<i32>,
    /// `-fast-changing`.
    pub(crate) fast_changing: bool,
    /// `-ref-percent=`.
    pub(crate) ref_percent: Option<i32>,
    /// `-register-percent=`.
    pub(crate) register_percent: Option<i32>,
    /// `-min-brightness=`.
    pub(crate) min_brightness: Option<i32>,
    /// `-min-contrast=`.
    pub(crate) min_contrast: Option<i32>,
    /// `-min-structure=`.
    pub(crate) min_structure: Option<f64>,
    /// `-no-shifts`.
    pub(crate) no_shifts: bool,
    /// `-no-normalize`.
    pub(crate) no_normalize: bool,
    /// `-no-float-rank`.
    pub(crate) no_float_rank: bool,
    /// `-noseed`.
    pub(crate) no_seed: bool,
    /// `-zero-mean` (true) / `-no-zero-mean` (false), default unchanged.
    pub(crate) zero_mean: Option<bool>,
    /// `-no-refine`.
    pub(crate) no_refine: bool,
    /// `-refine-frames=` (0 = auto).
    pub(crate) refine_frames: Option<i32>,
    /// `-ap-step=` (0 = auto; != 0 must be >= 8).
    pub(crate) ap_step: Option<i32>,
    /// `-shift-smooth=` (0..20).
    pub(crate) shift_smooth: Option<f64>,
    /// `-align=planet|surface`.
    pub(crate) align: Option<String>,
    /// `-avi-bayer=`.
    pub(crate) avi_bayer: Option<String>,
    /// `-derot`: derotate the disc while stacking.
    pub(crate) derot: bool,
    /// `-derot-cx=` / `-derot-cy=`: centre of the disc (default: the centre of the frame).
    pub(crate) derot_cx: Option<f64>,
    pub(crate) derot_cy: Option<f64>,
    /// `-derot-r=`: radius of the disc (default: 0.45 of the short side).
    pub(crate) derot_r: Option<f64>,
    /// `-derot-pole=`, `-derot-sublat=`: orientation of the spin axis, degrees.
    pub(crate) derot_pole: Option<f64>,
    pub(crate) derot_sublat: Option<f64>,
    /// `-derot-step=`: longitude the frames show from one frame to the next, degrees.
    pub(crate) derot_step: Option<f64>,
    /// `-derot-period=` (hours) with `-derot-interval=` (seconds): the same step, from the
    /// rotation period of the body and the cadence of the capture.
    pub(crate) derot_period: Option<f64>,
    pub(crate) derot_interval: Option<f64>,
}

impl MppArgs {
    /// The geometry of the derotation, when `-derot` asked for one.
    ///
    /// The radius defaults to 0.45 of the short side of the frame, the centre to the centre of
    /// the frame; the per-frame step comes either from `-derot-step` or from the rotation
    /// period and the cadence of the capture. Stacking without a step would rotate nothing,
    /// so a missing one is an error, not a silent identity.
    fn derot_geometry(&self, width: usize, height: usize, scale: f64) -> Result<Option<DiscDerot>> {
        if !self.derot {
            return Ok(None);
        }
        let (w, h) = (width as f64 * scale, height as f64 * scale);
        let cx = self.derot_cx.unwrap_or(w / 2.0);
        let cy = self.derot_cy.unwrap_or(h / 2.0);
        let r = self.derot_r.unwrap_or(0.45 * w.min(h));
        if r <= 0.0 {
            return Err(Error::param("derot", "-derot-r must be positive"));
        }
        let step = match (self.derot_step, self.derot_period, self.derot_interval) {
            (Some(s), _, _) => s,
            (None, Some(period), Some(interval)) if period > 0.0 && interval > 0.0 => 360.0 * interval / (period * 3600.0),
            _ => {
                return Err(Error::param(
                    "derot",
                    "derotation needs -derot-step=<degrees per frame>, or -derot-period=<hours> together with -derot-interval=<seconds>",
                ));
            }
        };
        Ok(Some(DiscDerot::from_degrees(
            cx as f32,
            cy as f32,
            r as f32,
            self.derot_pole.unwrap_or(0.0),
            self.derot_sublat.unwrap_or(0.0),
            step,
        )))
    }
}

/// the engine `atoi`: non-numeric prefixes parse to 0.
fn atoi(s: &str) -> i32 {
    let s = s.trim_start();
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut sign = 1i64;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        if bytes[i] == b'-' {
            sign = -1;
        }
        i += 1;
    }
    let mut v: i64 = 0;
    let mut any = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        v = v * 10 + i64::from(bytes[i] - b'0');
        v = v.clamp(-10_000_000_000, 10_000_000_000);
        any = true;
        i += 1;
    }
    if !any {
        return 0;
    }
    (sign * v) as i32
}

/// the engine `g_ascii_strtod` followed by the strict whole-string check used for
/// `-scale=` / `-shift-smooth=`.
fn strtod(s: &str) -> Option<f64> {
    let s = s.trim_start();
    if s.is_empty() {
        return None;
    }
    // strtod accepts a leading numeric prefix; both call sites demand the
    // whole tail, so a straight f64::from_str on the trimmed string matches.
    s.parse::<f64>().ok()
}

/// the engine `apply_mpp_flag` - dispatch into `MppArgs` with the two acceptance
/// bits and exact value checks.
#[allow(clippy::too_many_lines)]
fn apply_mpp_flag(arg: &str, a: &mut MppArgs, accept_register: bool, accept_stack: bool) -> FlagStatus {
    // ---- stack-time ----
    if accept_stack && arg.starts_with("-out=") {
        a.out = Some(arg[5..].to_string());
        return FlagStatus::Ok;
    }
    if accept_stack && arg.starts_with("-scale=") {
        let Some(sv) = strtod(&arg[7..]) else {
            return FlagStatus::InvalidValue;
        };
        if !(1.0..=3.0).contains(&sv) {
            return FlagStatus::InvalidValue;
        }
        a.scale = Some(sv);
        return FlagStatus::Ok;
    }
    if accept_stack && arg.starts_with("-stack-percent=") {
        a.stack_percent = Some(atoi(&arg[15..]));
        return FlagStatus::Ok;
    }
    if accept_stack && arg.starts_with("-stack-frames=") {
        a.stack_frames = Some(atoi(&arg[14..]));
        return FlagStatus::Ok;
    }
    if accept_stack && arg.starts_with("-engine=") {
        let v = arg[8..].to_ascii_lowercase();
        match v.as_str() {
            "patch" | "warp" => {
                a.engine = Some(v);
                return FlagStatus::Ok;
            }
            _ => return FlagStatus::InvalidValue,
        }
    }
    if accept_stack && arg.starts_with("-debayer=") {
        let v = arg[9..].to_ascii_lowercase();
        match v.as_str() {
            "bilinear" | "vng" | "ahd" | "amaze" | "dcb" | "hphd" | "igv" | "lmmse" | "rcd" => {
                a.debayer = Some(v);
                return FlagStatus::Ok;
            }
            _ => return FlagStatus::InvalidValue,
        }
    }
    if accept_stack && arg == "-skip-failed-aps" {
        a.skip_failed_aps = true;
        return FlagStatus::Ok;
    }
    if accept_stack && arg.starts_with("-bg-fraction=") {
        a.bg_fraction = Some(strtod(&arg[13..]).unwrap_or(0.0));
        return FlagStatus::Ok;
    }
    if accept_stack && arg.starts_with("-bg-blend=") {
        a.bg_blend = Some(strtod(&arg[10..]).unwrap_or(0.0));
        return FlagStatus::Ok;
    }
    if accept_stack && arg == "-32b" {
        a.out_32b = true;
        return FlagStatus::Ok;
    }
    // ---- register-time ----
    if accept_register && arg.starts_with("-half-box=") {
        a.half_box = Some(atoi(&arg[10..]));
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-search-width=") {
        a.search_width = Some(atoi(&arg[14..]));
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-search-global=") {
        a.search_global = Some(atoi(&arg[15..]));
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-fast-changing" {
        a.fast_changing = true;
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-ref-percent=") {
        a.ref_percent = Some(atoi(&arg[13..]));
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-register-percent=") {
        a.register_percent = Some(atoi(&arg[18..]));
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-min-brightness=") {
        a.min_brightness = Some(atoi(&arg[16..]));
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-min-contrast=") {
        a.min_contrast = Some(atoi(&arg[14..]));
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-min-structure=") {
        a.min_structure = Some(strtod(&arg[15..]).unwrap_or(0.0));
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-no-shifts" {
        a.no_shifts = true;
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-no-normalize" {
        a.no_normalize = true;
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-no-float-rank" {
        a.no_float_rank = true;
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-noseed" {
        a.no_seed = true;
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-zero-mean" {
        a.zero_mean = Some(true);
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-no-zero-mean" {
        a.zero_mean = Some(false);
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-no-refine" {
        a.no_refine = true;
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-refine-frames=") {
        let v = atoi(&arg[15..]);
        if v < 0 {
            return FlagStatus::InvalidValue;
        }
        a.refine_frames = Some(v);
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-shift-smooth=") {
        let Some(r) = strtod(&arg[14..]) else {
            return FlagStatus::InvalidValue;
        };
        if !(0.0..=20.0).contains(&r) {
            return FlagStatus::InvalidValue;
        }
        a.shift_smooth = Some(r);
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-ap-step=") {
        let v = atoi(&arg[9..]);
        if v != 0 && v < 8 {
            return FlagStatus::InvalidValue;
        }
        a.ap_step = Some(v);
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-align=") {
        let v = arg[7..].to_ascii_lowercase();
        match v.as_str() {
            "surface" | "planet" => {
                a.align = Some(v);
                return FlagStatus::Ok;
            }
            _ => return FlagStatus::InvalidValue,
        }
    }
    if accept_stack && arg == "-derot" {
        a.derot = true;
        return FlagStatus::Ok;
    }
    if accept_stack {
        for (key, slot) in [
            ("-derot-cx=", 0usize),
            ("-derot-cy=", 1),
            ("-derot-r=", 2),
            ("-derot-pole=", 3),
            ("-derot-sublat=", 4),
            ("-derot-step=", 5),
            ("-derot-period=", 6),
            ("-derot-interval=", 7),
        ] {
            if let Some(v) = arg.strip_prefix(key) {
                let Ok(x) = v.parse::<f64>() else { return FlagStatus::InvalidValue };
                match slot {
                    0 => a.derot_cx = Some(x),
                    1 => a.derot_cy = Some(x),
                    2 => a.derot_r = Some(x),
                    3 => a.derot_pole = Some(x),
                    4 => a.derot_sublat = Some(x),
                    5 => a.derot_step = Some(x),
                    6 => a.derot_period = Some(x),
                    _ => a.derot_interval = Some(x),
                }
                return FlagStatus::Ok;
            }
        }
    }
    if accept_register && arg.starts_with("-avi-bayer=") {
        let v = arg[11..].to_ascii_lowercase();
        match v.as_str() {
            "auto" | "none" | "rggb" | "bggr" | "gbrg" | "grbg" => {
                a.avi_bayer = Some(v);
                return FlagStatus::Ok;
            }
            _ => return FlagStatus::InvalidValue,
        }
    }
    FlagStatus::NotForMode
}

impl MppArgs {
    /// Apply all set flags over `cfg` (register-time fields only when
    /// `accept_register`, stack-time only when `accept_stack`). This is the
    /// same single-pass effect the C++ applies while parsing.
    fn apply_to(&self, cfg: &mut MppConfig, accept_register: bool, accept_stack: bool) {
        if accept_stack {
            if let Some(s) = self.scale {
                cfg.output_scale = s;
            }
            if let Some(v) = self.stack_percent {
                cfg.stack_frame_percent = v;
            }
            if let Some(v) = self.stack_frames {
                cfg.stack_frame_number = v;
            }
            if let Some(v) = &self.engine {
                cfg.stack_method = match v.as_str() {
                    "warp" => MppStackMethod::Warp,
                    _ => MppStackMethod::Patch,
                };
            }
            if let Some(v) = &self.debayer {
                cfg.debayer_method = match v.as_str() {
                    "bilinear" => MppDebayer::Bilinear,
                    "vng" => MppDebayer::Vng,
                    "rcd" => MppDebayer::Rcd,
                    // amaze/dcb/hphd/igv/ahd have no MppDebayer variant: the engine's
                    // stack-time choice only sees the eight BAYER_* values, so
                    // map through their interpolation_method indices.
                    "ahd" => MppDebayer::from_plan_value(2),
                    "amaze" => MppDebayer::from_plan_value(3),
                    "dcb" => MppDebayer::from_plan_value(4),
                    "hphd" => MppDebayer::from_plan_value(5),
                    "igv" => MppDebayer::from_plan_value(6),
                    "lmmse" => MppDebayer::Lmmse,
                    _ => MppDebayer::Lmmse,
                };
            }
            if self.skip_failed_aps {
                cfg.stack_skip_failed_aps = true;
            }
            if let Some(v) = self.bg_fraction {
                cfg.stack_frames_background_fraction = v;
            }
            if let Some(v) = self.bg_blend {
                cfg.stack_frames_background_blend_threshold = v;
            }
            if self.out_32b {
                cfg.output_32bit = true;
            }
        }
        if accept_register {
            if let Some(v) = self.half_box {
                cfg.alignment_points_half_box_width = v;
            }
            if let Some(v) = self.search_width {
                cfg.alignment_points_search_width = v;
            }
            if let Some(v) = self.search_global {
                cfg.align_frames_search_width = v;
            }
            if self.fast_changing {
                cfg.align_frames_fast_changing_object = true;
            }
            if let Some(v) = self.ref_percent {
                cfg.align_frames_average_frame_percent = v;
            }
            if let Some(v) = self.register_percent {
                cfg.alignment_points_frame_percent = v;
            }
            if let Some(v) = self.min_brightness {
                cfg.alignment_points_brightness_threshold = v;
            }
            if let Some(v) = self.min_contrast {
                cfg.alignment_points_contrast_threshold = v;
            }
            if let Some(v) = self.min_structure {
                cfg.alignment_points_structure_threshold = v;
            }
            if self.no_shifts {
                cfg.alignment_points_de_warp = false;
            }
            if self.no_normalize {
                cfg.frames_normalization = false;
            }
            if self.no_float_rank {
                cfg.rank_float_precision = false;
            }
            if self.no_seed {
                cfg.align_frames_seed_from_regdata = false;
            }
            if let Some(v) = self.zero_mean {
                cfg.alignment_points_zero_mean = v;
            }
            if self.no_refine {
                cfg.alignment_points_refine_reference = false;
            }
            if let Some(v) = self.refine_frames {
                cfg.alignment_points_reference_frames = v;
            }
            if let Some(v) = self.shift_smooth {
                cfg.alignment_points_smooth_radius = v;
            }
            if let Some(v) = self.ap_step {
                cfg.alignment_points_step = v;
            }
            if let Some(v) = &self.align {
                cfg.align_frames_mode = match v.as_str() {
                    "planet" => MppAlignMode::Planet,
                    _ => MppAlignMode::Surface,
                };
            }
            if let Some(v) = &self.avi_bayer {
                cfg.avi_bayer_pattern = match v.as_str() {
                    "none" => MppAviBayer::Mono,
                    "rggb" => MppAviBayer::Rggb,
                    "bggr" => MppAviBayer::Bggr,
                    "gbrg" => MppAviBayer::Gbrg,
                    "grbg" => MppAviBayer::Grbg,
                    _ => MppAviBayer::Auto,
                };
            }
        }
    }
}

fn de<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| Error::param("arguments", e.to_string()))
}

// ---------------------------------------------------------------------------
// Sequence frame bridge (the engine mpp_frames / read_analysis_frame / read_full_frame).
// ---------------------------------------------------------------------------

/// Raw u16 planes (the engine WORD domain) of sequence frame `i`, planar layout.
/// SER sequences are read with exact integer semantics (no f32 round-trip);
/// FITS-class sequences go through the engine's image loader (0..1 domain,
/// scaled back to WORD).
fn read_frame_raw_u16(seq: &Sequence, i: usize) -> Option<Vec<Vec<u16>>> {
    match seq.seq_type {
        SeqType::Ser => {
            let path = seq.image_path(i)?;
            let mut r = astrot_io::ser::SerReader::open(&path).ok()?;
            let (h, c) = {
                let hd = r.header();
                (hd.height, hd.color.planes())
            };
            let mut planes = Vec::with_capacity(c);
            for p in 0..c {
                planes.push(r.read_rows_u16(i, p, 0, h).ok()?);
            }
            Some(planes)
        }
        _ => {
            let img = seq.load_image(i).ok()?;
            let mut planes = Vec::with_capacity(img.channels());
            for c in 0..img.channels() {
                let p = img.plane(c)?;
                planes.push(crate::parx::map_collect(p, |&v| (v * 65535.0).round().clamp(0.0, 65535.0) as u16));
            }
            Some(planes)
        }
    }
}

/// Bayer pattern of frame `i` when single-plane CFA; None otherwise.
fn frame_bayer_pattern(seq: &Sequence, i: usize) -> Option<String> {
    if seq.nb_layers > 1 {
        return None;
    }
    match seq.seq_type {
        SeqType::Ser => {
            let path = seq.image_path(i)?;
            let r = astrot_io::ser::SerReader::open(&path).ok()?;
            r.header().color.bayer_pattern().map(str::to_string)
        }
        _ => seq.load_image(i).ok()?.meta.get_str("BAYERPAT").map(str::to_string),
    }
}

/// the engine's pattern → OpenCV cvtColor code mapping (mpp's bayer_pattern_to_cv_code).
fn bayer_code(pattern: &str) -> Option<astrot_cv::ocv::BayerCode> {
    match pattern {
        "RGGB" => Some(astrot_cv::ocv::BayerCode::Rggb),
        "BGGR" => Some(astrot_cv::ocv::BayerCode::Bggr),
        "GBRG" => Some(astrot_cv::ocv::BayerCode::Gbrg),
        "GRBG" => Some(astrot_cv::ocv::BayerCode::Grbg),
        _ => None,
    }
}

fn gray_from_planes(planes: &[Vec<u16>], w: usize, h: usize) -> Vec<u16> {
    if planes.len() == 1 {
        return planes[0].clone();
    }
    let c = planes.len();
    let mut inter = vec![0u16; w * h * c];
    for p in 0..c {
        crate::parx::simd(|| {
            for x in 0..w * h {
                inter[x * c + p] = planes[p][x];
            }
        });
    }
    let mut gray = vec![0u16; w * h];
    astrot_cv::ocv::rgb_to_gray_u16(&inter, w, h, true, &mut gray);
    gray
}

/// `read_analysis_frame`: mono luminance in the analysis container (u16; with
/// bitdepth==8 narrowed to 0..255, exactly like the C++ CV_8U final convertTo).
fn read_analysis_frame(seq: &Sequence, i: usize, cfg: &MppConfig, pattern: Option<&str>) -> Option<Vec<u16>> {
    let planes = read_frame_raw_u16(seq, i)?;
    let (w, h) = (seq.rx, seq.ry);
    let mono: Vec<u16> = if planes.len() == 1 {
        match pattern {
            Some(pat) => {
                let code = bayer_code(pat)?;
                let rgb = astrot_cv::ocv::mpp_bayer_to_rgb_u16(&planes[0], w, h, code);
                let mut gray = vec![0u16; w * h];
                astrot_cv::ocv::rgb_to_gray_u16(&rgb, w, h, true, &mut gray);
                gray
            }
            None => planes[0].clone(),
        }
    } else {
        gray_from_planes(&planes, w, h)
    };
    if cfg.bitdepth == 8 {
        // cv::Mat::convertTo(CV_8U) - saturate_cast over integral input clamps.
        return Some(mono.into_iter().map(|v| v.min(255)).collect());
    }
    Some(mono)
}

/// `read_full_frame`: all channels as interleaved u16; CFA mosaics are
/// demosaiced (cv bilinear for FITS-class inputs - the engine's exact behaviour in
/// mpp - and the cfg-selected algorithm via astrot-demosaic for SER, which
/// the engine pushes through ser_read_frame's forced debayer).
fn read_full_frame(seq: &Sequence, i: usize, cfg: &MppConfig, pattern: Option<&str>) -> Option<Vec<u16>> {
    let planes = read_frame_raw_u16(seq, i)?;
    let (w, h) = (seq.rx, seq.ry);
    if planes.len() != 1 {
        let c = planes.len();
        let mut inter = vec![0u16; w * h * c];
        for p in 0..c {
            crate::parx::simd(|| {
                for x in 0..w * h {
                    inter[x * c + p] = planes[p][x];
                }
            });
        }
        return Some(inter);
    }
    // A single plane frame with no colour pattern comes from a mono camera: the engine stacks
    // it as it is, one channel, instead of dropping it.
    let Some(pat) = pattern else { return Some(planes[0].clone()) };
    match seq.seq_type {
        SeqType::Ser => {
            let raw: Vec<f32> = planes[0].iter().map(|&v| f32::from(v)).collect();
            let m = match cfg.debayer_method {
                MppDebayer::Lmmse => astrot_demosaic::Method::Lmmse,
                MppDebayer::Rcd => astrot_demosaic::Method::Rcd,
                MppDebayer::Vng => astrot_demosaic::Method::Vng,
                MppDebayer::Ahd => astrot_demosaic::Method::Ahd,
                MppDebayer::Amaze => astrot_demosaic::Method::Amaze,
                MppDebayer::Dcb => astrot_demosaic::Method::Dcb,
                MppDebayer::Hphd => astrot_demosaic::Method::Hphd,
                MppDebayer::Igv => astrot_demosaic::Method::Igv,
                MppDebayer::Bilinear | MppDebayer::SuperPixel => astrot_demosaic::Method::Bilinear,
            };
            let out = astrot_demosaic::demosaic_plan(m, w, h, &raw, pat, 65535.0).ok()?;
            let mut inter = vec![0u16; w * h * 3];
            crate::parx::simd(|| {
                for x in 0..w * h {
                    inter[x * 3] = astrot_stats::robust::roundf_to_word(out.red[x]);
                    inter[x * 3 + 1] = astrot_stats::robust::roundf_to_word(out.green[x]);
                    inter[x * 3 + 2] = astrot_stats::robust::roundf_to_word(out.blue[x]);
                }
            });
            Some(inter)
        }
        _ => {
            let code = bayer_code(pat)?;
            Some(astrot_cv::ocv::mpp_bayer_to_rgb_u16(&planes[0], w, h, code))
        }
    }
}

/// `mpp_analysis_in_flight_slots`'s peak_bpp: 8 mono / 14 CFA / 18 RGB.
fn peak_bpp(seq: &Sequence, is_cfa: bool) -> i32 {
    let rgb = match seq.seq_type {
        SeqType::Ser => {
            // Bayer SER is CFA, RGB/BGR SER is colour; open the file once.
            seq.image_path(0)
                .and_then(|p| astrot_io::ser::SerReader::open(&p).ok())
                .map(|r| r.header().color.planes() == 3)
                .unwrap_or(false)
        }
        _ => seq.nb_layers > 1,
    };
    if is_cfa {
        14
    } else if rgb {
        18
    } else {
        8
    }
}

/// mpp C++: `fits_seq_is_cfa` + the SER/AVI equivalents.
fn seq_is_cfa(seq: &Sequence) -> bool {
    if seq.nb_layers > 1 {
        return false;
    }
    frame_bayer_pattern(seq, 0).is_some()
}

// ---------------------------------------------------------------------------
// Stage wiring
// ---------------------------------------------------------------------------

/// the engine `mpp_write_quality_to_regdata` + needs_saving - the `.seq` file is
/// rewritten so the frame selector and quality plots see the Laplace-σ ranks.
fn publish_quality(seq: &mut Sequence, run: &MppRun) -> Result<()> {
    let layer = if seq.nb_layers == 3 { 1 } else { 0 };
    let nlayers = seq.nb_layers.max(1) as usize;
    if seq.regparam.len() < nlayers {
        seq.regparam.resize(nlayers, None);
    }
    if layer >= seq.regparam.len() {
        return Ok(());
    }
    let n = seq.number.max(0) as usize;
    if seq.regparam[layer].is_none() {
        seq.regparam[layer] = Some(vec![astrot_seq::RegParam::default(); n]);
    }
    if let Some(regs) = seq.regparam[layer].as_mut() {
        for (i, q) in run.quality.iter().enumerate().take(regs.len()) {
            regs[i].quality = *q;
        }
    }
    seq.write()?;
    Ok(())
}

/// The memory the multipoint stages may hold: four fifths of the physical memory of the machine
/// (the `mem_ratio` rule of the reference), or 6 GiB when the system does not say how much it has.
fn mem_budget() -> u64 {
    astrot_core::host::total_memory_bytes().map_or(6 * 1024 * 1024 * 1024, |total| total.saturating_mul(4) / 5)
}

/// What the analysis stage needs to know about the sequence it reads: a CFA frame carries one
/// plane and the pattern of its sites, and both are read once per run.
struct AnalyzeCtx<'a> {
    is_cfa: bool,
    pat: Option<String>,
    _marker: std::marker::PhantomData<&'a Sequence>,
}

fn analyze_ctx<'a>(seq: &'a Sequence) -> AnalyzeCtx<'a> {
    let is_cfa = seq_is_cfa(seq);
    let pat = frame_bayer_pattern(seq, 0);
    AnalyzeCtx { is_cfa, pat, _marker: std::marker::PhantomData }
}

/// Stage A (`mpp_analyze`) of `mpp` / `register_mpp`.
fn mpp_analyze_pipeline(
    seq: &Sequence,
    cfg: &MppConfig,
    included: &[u8],
    seed: &[f64],
    max_threads: usize,
    messages: &mut Vec<String>,
) -> Result<MppRun> {
    let n = seq.number.max(0) as usize;
    let (w, h) = (seq.rx, seq.ry);
    let nlayers = seq.nb_layers.max(1) as usize;
    let c = analyze_ctx(seq);
    let pb = peak_bpp(seq, c.is_cfa);
    let read_analysis = |i: usize| -> Option<Vec<u16>> { read_analysis_frame(seq, i, cfg, c.pat.as_deref()) };
    let mut log = |m: &str| messages.push(m.to_string());
    let mut progress = |_p: f64, _s: Option<&str>| {};
    mpp_analyze(n, cfg, included, w, h, nlayers, pb, mem_budget(), max_threads, read_analysis, &mut progress, &mut log, seed)
        .map_err(|e| Error::param("mpp", format!("Stage A failed (code {e})")))
}

/// Stage B entry (`mpp_recompute_qualities`) + per-AP shift compute - runs
/// after Stage A's quality has been published, exactly like the C++ command.
fn mpp_stages_b(seq: &Sequence, run: &mut MppRun, max_threads: usize, messages: &mut Vec<String>) -> Result<()> {
    let cfg = run.cfg.clone();
    let c = analyze_ctx(seq);
    let pb = peak_bpp(seq, c.is_cfa);
    let read_analysis = |i: usize| -> Option<Vec<u16>> { read_analysis_frame(seq, i, &cfg, c.pat.as_deref()) };
    let mut log = |m: &str| messages.push(m.to_string());
    let mut progress = |_p: f64, _s: Option<&str>| {};
    mpp_recompute_qualities(run, read_analysis, mem_budget(), max_threads, pb, &mut progress, &mut log)
        .map_err(|e| Error::param("mpp", format!("per-AP frame ranking failed (code {e})")))?;
    mpp_compute_shifts(run, read_analysis, &mut progress, &mut log)
        .map_err(|e| Error::param("mpp", format!("Stage B failed (code {e})")))?;
    Ok(())
}

/// Stage C (stack) on an existing run, derotating the disc when the caller asked for it.
fn run_stage_c(
    seq: &Sequence,
    run: &mut MppRun,
    cfg_stack: Option<&MppConfig>,
    derot: Option<DiscDerot>,
    max_threads: usize,
    messages: &mut Vec<String>,
) -> Result<StackOutput> {
    let pat = frame_bayer_pattern(seq, 0);
    let is_cfa = seq_is_cfa(seq);
    let n = seq.number.max(0) as usize;
    let live: Vec<u8> = crate::parx::collect_range(n, |i| u8::from(seq.imgparam[i].incl));
    let live_ref: Option<&[u8]> = Some(&live);
    let run_cfg_clone = run.cfg.clone();
    let read_full = |i: usize| -> Option<Vec<u16>> { read_full_frame(seq, i, cfg_stack.unwrap_or(&run_cfg_clone), pat.as_deref()) };
    if let Some(d) = derot {
        messages.push(format!(
            "Derotating the disc: centre ({:.1}, {:.1}), radius {:.1} px, {:.4} degrees per frame",
            d.cx,
            d.cy,
            d.r,
            f64::from(d.step_rad).to_degrees()
        ));
    }
    let mut log = |m: &str| messages.push(m.to_string());
    let mut progress = |_p: f64, _s: Option<&str>| {};
    let provider = derot.map(DiscDerot::provider);
    let derot_arg: Option<DerotMapProvider> =
        provider.as_ref().map(|f| f as &(dyn Fn(usize, usize, usize, &mut [f32], &mut [f32], &mut [f32]) -> bool + Sync));
    mpp_stack_apply(
        run,
        is_cfa,
        cfg_stack,
        live_ref,
        read_full,
        seq.rx,
        seq.ry,
        usize::try_from(seq.nb_layers.max(1)).unwrap_or(1),
        derot_arg,
        max_threads,
        &mut progress,
        &mut log,
    )
    .map_err(|e| Error::param("mpp", format!("Stage C failed (code {e})")))
}

/// Build the runtime cfg from defaults + flags + the sequence bitdepth.
fn build_cfg(seq: &Sequence, a: &MppArgs, accept_register: bool, accept_stack: bool) -> MppConfig {
    let mut cfg = MppConfig { bitdepth: mpp_bitdepth_from_fits_bitpix(seq.bitpix as i32), ..MppConfig::default() };
    a.apply_to(&mut cfg, accept_register, accept_stack);
    cfg
}

/// seed_from_regdata: (dx, dy) per layer from the homographies, in the engine's
/// translation_from_H convention (dx = h02, dy = -h12).
fn seed_from_regdata(seq: &Sequence) -> Vec<f64> {
    let layers: Vec<Vec<(f64, f64)>> =
        crate::parx::map_collect(&seq.regparam[..], |l| l.as_deref().unwrap_or(&[]).iter().map(|rp| (rp.h[2], -rp.h[5])).collect());
    let pairs = seed_from_translations(&layers);
    let mut out = Vec::with_capacity(pairs.len() * 2);
    for (dy, dx) in pairs {
        out.push(dy);
        out.push(dx);
    }
    out
}

fn max_threads(e: &Engine) -> usize {
    e.threads.or_else(|| std::thread::available_parallelism().ok().map(std::num::NonZero::get)).unwrap_or(1)
}

fn save_stacked(e: &Engine, path: &str, out: &StackOutput) -> Result<usize> {
    let data: Vec<f32> = crate::parx::map_collect(&out.data_u16[..], |&v| f32::from(v) * (1.0 / 65535.0));
    let img = astrot_core::Image::from_interleaved(out.width, out.height, out.channels, &data)
        .map_err(|err| Error::param("mpp", format!("invalid stacked image: {err}")))?;
    let fmt = if out.output_32bit { astrot_core::SampleFormat::F32 } else { astrot_core::SampleFormat::U16 };
    let p = e.cwd.join(path);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
    }
    astrot_fits::write_image(&p, &img, fmt)?;
    Ok(img.width())
}

fn channels_of(out: &StackOutput) -> usize {
    out.channels
}

// ---------------------------------------------------------------------------
// Executors - flow mirrors process_mpp / process_register_mpp / process_stack_mpp.
// ---------------------------------------------------------------------------

fn exec_mpp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MppArgs = de(v)?;
    run_mpp_with(e, &p, "mpp")
}

/// The whole multipoint pipeline on `p`: Stage A, the quality of every frame published to the
/// sequence, Stage B, Stage C with the derotation when it was asked for, and the stack saved.
/// `label` is the name the messages carry, so `mpp` and `planetarystacker` share one flow.
pub(crate) fn run_mpp_with(e: &mut Engine, p: &MppArgs, label: &str) -> Result<Outcome> {
    let mut seq = load_sequence(e, &p.seqname)?;
    seq.check_basic_data()?;
    let cfg = build_cfg(&seq, p, true, true);
    let mut messages: Vec<String> = Vec::new();
    messages.push(format!(
        "{label}: {} frames, {}x{}, bitdepth={}{}",
        seq.number,
        seq.rx,
        seq.ry,
        cfg.bitdepth,
        if cfg.output_scale > 1.001 { " (upscaled)" } else { "" }
    ));
    let n = seq.number.max(0) as usize;
    let included: Vec<u8> = crate::parx::collect_range(n, |i| u8::from(seq.imgparam[i].incl));
    let seed = if cfg.align_frames_seed_from_regdata { seed_from_regdata(&seq) } else { Vec::new() };
    let mut run = mpp_analyze_pipeline(&seq, &cfg, &included, &seed, max_threads(e), &mut messages)?;
    messages.push(format!(
        "{label}: Stage A done - best={}, {} APs, stack_size={}",
        run.best_frame_idx,
        run.aps.records.len(),
        run.stack_size
    ));
    publish_quality(&mut seq, &run)?;
    mpp_stages_b(&seq, &mut run, max_threads(e), &mut messages)?;
    messages.push(format!("{label}: Stage B done - {} shift failures", run.shifts.as_ref().map_or(0, |s| s.failure_counter)));
    let derot = p.derot_geometry(seq.rx, seq.ry, cfg.output_scale)?;
    let out = run_stage_c(&seq, &mut run, None, derot, max_threads(e), &mut messages)?;
    messages.push(format!("{label}: Stage C done - {}x{} stack", out.width, out.height));
    let out_path = p.out.clone().unwrap_or_else(|| format!("{}_stacked.fit", seq.name));
    save_stacked(e, &out_path, &out)?;
    messages.push(format!("{label}: stacked image saved to {out_path} ({}x{})", out.width, out.height));
    if out.output_32bit {
        messages.push("Stacking result will be stored as a 32-bit image".into());
    }
    Ok(Outcome { messages, data: None })
}

fn exec_register_mpp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MppArgs = de(v)?;
    let mut seq = load_sequence(e, &p.seqname)?;
    seq.check_basic_data()?;
    let cfg = build_cfg(&seq, &p, true, false);
    let mut messages: Vec<String> = Vec::new();
    messages.push(format!("register_mpp: {} frames, {}x{}, bitdepth={}", seq.number, seq.rx, seq.ry, cfg.bitdepth));
    let n = seq.number.max(0) as usize;
    let included: Vec<u8> = crate::parx::collect_range(n, |i| u8::from(seq.imgparam[i].incl));
    let seed = if cfg.align_frames_seed_from_regdata { seed_from_regdata(&seq) } else { Vec::new() };
    let mut run = mpp_analyze_pipeline(&seq, &cfg, &included, &seed, max_threads(e), &mut messages)?;
    messages.push(format!(
        "register_mpp: Stage A done - best={}, {} APs, stack_size={}",
        run.best_frame_idx,
        run.aps.records.len(),
        run.stack_size
    ));
    publish_quality(&mut seq, &run)?;
    mpp_stages_b(&seq, &mut run, max_threads(e), &mut messages)?;
    messages.push(format!("register_mpp: Stage B done - {} shift failures", run.shifts.as_ref().map_or(0, |s| s.failure_counter)));
    let sidecar_path = e.cwd.join(format!("{}.mpp", seq.name));
    let bytes = sidecar::serialize(&run)
        .map_err(|err| Error::param("register_mpp", format!("sidecar write to {} failed: {err}", sidecar_path.display())))?;
    std::fs::write(&sidecar_path, bytes).map_err(|err| Error::io(&sidecar_path, err))?;
    messages.push(format!("register_mpp: sidecar written to {}", sidecar_path.display()));
    Ok(Outcome { messages, data: None })
}

fn exec_stack_mpp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MppArgs = de(v)?;
    let mut seq = load_sequence(e, &p.seqname)?;
    seq.check_basic_data()?;
    let sidecar_path = e.cwd.join(format!("{}.mpp", seq.name));
    let bytes = std::fs::read(&sidecar_path).map_err(|_| {
        Error::param("stack_mpp", format!("cannot read sidecar {} - did you run `register_mpp` first?", sidecar_path.display()))
    })?;
    let mut run = sidecar::deserialize(&bytes)
        .map_err(|err| Error::param("stack_mpp", format!("cannot read sidecar {}: {err}", sidecar_path.display())))?;
    let mut cfg = run.cfg.clone();
    p.apply_to(&mut cfg, false, true);
    let mut messages: Vec<String> = Vec::new();
    messages.push(format!(
        "stack_mpp: {} frames, {}x{}, {} APs, bitdepth={}{}",
        run.num_frames,
        run.frame_cols,
        run.frame_rows,
        run.aps.records.len(),
        run.bitdepth,
        if cfg.output_scale > 1.001 { " (upscaled)" } else { "" }
    ));
    let derot = p.derot_geometry(seq.rx, seq.ry, cfg.output_scale)?;
    let out = run_stage_c(&seq, &mut run, Some(&cfg), derot, max_threads(e), &mut messages)?;
    let out_path = p.out.clone().unwrap_or_else(|| format!("{}_mpp_stacked.fit", seq.name));
    save_stacked(e, &out_path, &out)?;
    messages.push(format!("stack_mpp: stacked image saved to {out_path} ({}x{})", out.width, out.height));
    if out.output_32bit {
        messages.push("Stacking result will be stored as a 32-bit image".into());
    }
    let _ = channels_of(&out);
    Ok(Outcome { messages, data: None })
}

fn parse_tail(cmd: &str, args: &[String], accept_register: bool, accept_stack: bool) -> Result<MppArgs> {
    if args.is_empty() {
        return Err(Error::param(cmd, "missing sequence name"));
    }
    let mut a = MppArgs { seqname: args[0].clone(), ..MppArgs::default() };
    for w in &args[1..] {
        match apply_mpp_flag(w, &mut a, accept_register, accept_stack) {
            FlagStatus::Ok => {}
            FlagStatus::NotForMode => {
                return Err(Error::param(cmd, format!("unknown argument '{w}'")));
            }
            FlagStatus::InvalidValue => {
                return Err(Error::param(cmd, format!("invalid value for '{w}'")));
            }
        }
    }
    Ok(a)
}

fn parse_mpp(args: &[String]) -> Result<Value> {
    serde_json::to_value(parse_tail("mpp", args, true, true)?).map_err(|e| Error::param("mpp", e.to_string()))
}

fn parse_register_mpp(args: &[String]) -> Result<Value> {
    serde_json::to_value(parse_tail("register_mpp", args, true, false)?).map_err(|e| Error::param("register_mpp", e.to_string()))
}

fn parse_stack_mpp(args: &[String]) -> Result<Value> {
    serde_json::to_value(parse_tail("stack_mpp", args, false, true)?).map_err(|e| Error::param("stack_mpp", e.to_string()))
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "mpp",
            aliases: &[],
            usage: "mpp seqname [-out=file] [-scale=N (1.0..3.0)] [-stack-percent=N] [-stack-frames=N] [-bg-fraction=F] [-bg-blend=F] [-skip-failed-aps] [-engine={patch|warp}] [-debayer={rcd|bilinear|vng|ahd|amaze|dcb|hphd|igv|lmmse}] [-align={planet|surface}] [-half-box=N] [-search-width=N] [-search-global=N] [-register-percent=N] [-ref-percent=N] [-fast-changing] [-min-brightness=N] [-min-contrast=N] [-min-structure=F] [-no-shifts] [-no-normalize] [-no-float-rank] [-noseed] [-zero-mean] [-no-refine] [-refine-frames=N] [-ap-step=N] [-shift-smooth=F] [-32b] [-avi-bayer={auto|none|rggb|bggr|gbrg|grbg}] [-derot] [-derot-cx=N] [-derot-cy=N] [-derot-r=N] [-derot-pole=D] [-derot-sublat=D] [-derot-step=D] [-derot-period=H [-derot-interval=S]]",
            summary: "Multipoint (PSS-style) registration and stacking of a sequence (stages A+B+C)",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_mpp,
            exec: exec_mpp,
            params: &[],
        },
        CommandSpec {
            name: "register_mpp",
            aliases: &[],
            usage: "register_mpp seqname [-align={planet|surface}] [-half-box=N] [-search-width=N] [-search-global=N] [-register-percent=N] [-ref-percent=N] [-fast-changing] [-min-brightness=N] [-min-contrast=N] [-min-structure=F] [-no-shifts] [-no-normalize] [-no-float-rank] [-noseed] [-zero-mean] [-no-refine] [-refine-frames=N] [-ap-step=N] [-shift-smooth=F] [-avi-bayer={auto|none|rggb|bggr|gbrg|grbg}]",
            summary: "Multipoint registration Stages A+B, persisting the <seqname>.mpp sidecar",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_register_mpp,
            exec: exec_register_mpp,
            params: &[],
        },
        CommandSpec {
            name: "stack_mpp",
            aliases: &[],
            usage: "stack_mpp seqname [-out=file] [-scale=N (1.0..3.0)] [-stack-percent=N] [-stack-frames=N] [-bg-fraction=F] [-bg-blend=F] [-skip-failed-aps] [-engine={patch|warp}] [-debayer={rcd|bilinear|vng|ahd|amaze|dcb|hphd|igv|lmmse}] [-32b] [-derot] [-derot-cx=N] [-derot-cy=N] [-derot-r=N] [-derot-pole=D] [-derot-sublat=D] [-derot-step=D] [-derot-period=H [-derot-interval=S]]",
            summary: "Consume the <seqname>.mpp sidecar and run multipoint stage C stacking",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_stack_mpp,
            exec: exec_stack_mpp,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tail(cmd: &str, words: &[&str], reg: bool, stack: bool) -> Result<MppArgs> {
        let args: Vec<String> = words.iter().map(|s| (*s).to_string()).collect();
        parse_tail(cmd, &args, reg, stack)
    }

    #[test]
    fn all_register_flags_accepted() {
        let flags = [
            "s",
            "-align=surface",
            "-half-box=30",
            "-search-width=16",
            "-search-global=40",
            "-fast-changing",
            "-ref-percent=10",
            "-register-percent=50",
            "-min-brightness=5",
            "-min-contrast=20",
            "-min-structure=0.1",
            "-no-shifts",
            "-no-normalize",
            "-no-float-rank",
            "-noseed",
            "-zero-mean",
            "-no-zero-mean",
            "-no-refine",
            "-refine-frames=12",
            "-ap-step=16",
            "-shift-smooth=3.5",
            "-avi-bayer=rggb",
        ];
        let a = tail("mpp", &flags, true, true).expect("register flags parse");
        assert_eq!(a.align.as_deref(), Some("surface"));
        assert_eq!(a.half_box, Some(30));
        assert_eq!(a.ap_step, Some(16));
        assert_eq!(a.zero_mean, Some(false));
    }

    #[test]
    fn all_stack_flags_accepted() {
        let flags = [
            "s",
            "-out=o.fit",
            "-scale=2.5",
            "-stack-percent=60",
            "-stack-frames=12",
            "-engine=warp",
            "-debayer=lmmse",
            "-skip-failed-aps",
            "-bg-fraction=0.4",
            "-bg-blend=0.1",
            "-32b",
        ];
        let a = tail("stack_mpp", &flags, false, true).expect("stack flags parse");
        assert_eq!(a.out.as_deref(), Some("o.fit"));
        assert_eq!(a.scale, Some(2.5));
        assert_eq!(a.debayer.as_deref(), Some("lmmse"));
    }

    #[test]
    fn mode_rejection_matches_apply_mpp_flag() {
        // Register-only flag on stack_mpp: "unknown argument".
        let e = tail("stack_mpp", &["s", "-half-box=30"], false, true).expect_err("rejected");
        assert!(e.to_string().contains("unknown argument"), "{e}");
        // Stack-only flag on register_mpp.
        let e = tail("register_mpp", &["s", "-engine=warp"], true, false).expect_err("rejected");
        assert!(e.to_string().contains("unknown argument"), "{e}");
        // Invalid values.
        let e = tail("mpp", &["s", "-scale=4.0"], true, true).expect_err("scale range");
        assert!(e.to_string().contains("invalid value for"), "{e}");
        let e = tail("mpp", &["s", "-ap-step=4"], true, true).expect_err("ap-step range");
        assert!(e.to_string().contains("invalid value for"), "{e}");
        let e = tail("mpp", &["s", "-align=bogus"], true, true).expect_err("align choice");
        assert!(e.to_string().contains("invalid value for"), "{e}");
        let e = tail("mpp", &["s", "-shift-smooth=25"], true, true).expect_err("shift range");
        assert!(e.to_string().contains("invalid value for"), "{e}");
    }

    #[test]
    fn atoi_semantics_for_numeric_flags() {
        let a = tail("mpp", &["s", "-half-box=abc", "-register-percent=30xyz"], true, true).expect("atoi");
        assert_eq!(a.half_box, Some(0));
        assert_eq!(a.register_percent, Some(30));
    }

    #[test]
    fn apply_to_maps_all_fields() {
        let flags = [
            "s",
            "-align=planet",
            "-no-float-rank",
            "-engine=warp",
            "-debayer=ahd",
            "-32b",
            "-scale=2.0",
            "-stack-percent=42",
            "-shift-smooth=1.25",
            "-ap-step=13",
        ];
        let a = tail("mpp", &flags, true, true).unwrap();
        let mut cfg = MppConfig::default();
        a.apply_to(&mut cfg, true, true);
        assert_eq!(cfg.align_frames_mode, MppAlignMode::Planet);
        assert!(!cfg.rank_float_precision);
        assert_eq!(cfg.stack_method, MppStackMethod::Warp);
        assert_eq!(cfg.stack_frame_percent, 42);
        assert_eq!(cfg.output_scale, 2.0);
        assert_eq!(cfg.alignment_points_smooth_radius, 1.25);
        assert_eq!(cfg.alignment_points_step, 13);
        assert!(cfg.output_32bit);
    }
}
