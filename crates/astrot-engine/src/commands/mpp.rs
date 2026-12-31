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
    mpp_stack_apply_multi, seed_from_translations,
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
    /// `-no-retry`: no second, wider search for the failed alignment points.
    #[serde(default)]
    pub(crate) no_retry: bool,
    /// `-fill-failed`: a failed alignment point takes the median shift of its neighbours.
    #[serde(default)]
    pub(crate) fill_failed: bool,
    /// `-gradient`: the points are registered by their gradients (fast) instead of the exhaustive
    /// correlation of the reference.
    #[serde(default)]
    pub(crate) gradient: bool,
    /// `-warp-interp=lanczos|cubic|linear|catmull`: the kernel the warp engine reads the frames with.
    #[serde(default)]
    pub(crate) warp_interp: Option<u8>,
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
    /// `-derot-cx=` / `-derot-cy=`: centre of the disc (default: the planet found on the mean frame).
    pub(crate) derot_cx: Option<f64>,
    pub(crate) derot_cy: Option<f64>,
    /// `-derot-r=`: radius of the disc (default: the planet found on the mean frame).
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
    /// `-ap-select=auto|disc|prominences|roi`: AP placement filter after Stage A.
    pub(crate) ap_select: Option<String>,
    /// `-roi=x,y,w,h`: pixel ROI when `ap_select == Some("roi")`.
    pub(crate) roi: Option<(usize, usize, usize, usize)>,
    /// `-prom-margin=F`: limb annulus width fraction for prominence APs.
    pub(crate) prom_margin: Option<f64>,
    /// `-prom-ratio=F`: minimum prominence signal relative to disc threshold.
    pub(crate) prom_ratio: Option<f64>,
    /// `-keeps=5,10,20,40`: stack several percentage shares from one Stage A+B run.
    #[serde(default)]
    pub(crate) keeps: Vec<f64>,
    /// `-ap-map=file`: save an RGB reference image with AP boxes drawn over it.
    pub(crate) ap_map: Option<String>,
    /// `-ap-only`: run Stage A + AP map only and skip registration/stacking.
    #[serde(default)]
    pub(crate) ap_only: bool,
}

impl MppArgs {
    /// The geometry of the derotation, when `-derot` asked for one.
    ///
    /// The centre and the radius are in the pixels of the stacked image. Those not given are the
    /// ones of the planet on the mean frame of the run, or without a whole planet there the centre
    /// and 0.45 of the short side; the per-frame step comes either from `-derot-step` or from the rotation
    /// period and the cadence of the capture. Stacking without a step would rotate nothing,
    /// so a missing one is an error, not a silent identity.
    fn derot_geometry(&self, run: &MppRun, scale: f64) -> Result<Option<DiscDerot>> {
        if !self.derot {
            return Ok(None);
        }
        let (width, height) = run.mean_frame_dims();
        let given = self.derot_cx.is_some() && self.derot_cy.is_some() && self.derot_r.is_some();
        let found = if given { None } else { astrot_register::mpp::derot::find_disc(&run.mean_frame_f32(), width, height) };
        let (w, h) = (width as f64, height as f64);
        let (x, y, radius) = found.unwrap_or(((w - 1.0) / 2.0, (h - 1.0) / 2.0, 0.45 * w.min(h)));
        let scale = scale.max(1.0);
        let cx = self.derot_cx.unwrap_or((x + 0.5) * scale - 0.5);
        let cy = self.derot_cy.unwrap_or((y + 0.5) * scale - 0.5);
        let r = self.derot_r.unwrap_or(radius * scale);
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
    if accept_register && arg == "-gradient" {
        a.gradient = true;
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-no-retry" {
        a.no_retry = true;
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-fill-failed" {
        a.fill_failed = true;
        return FlagStatus::Ok;
    }
    if accept_stack && let Some(v) = arg.strip_prefix("-warp-interp=") {
        a.warp_interp = match v {
            "lanczos" => Some(0),
            "cubic" => Some(1),
            "linear" => Some(2),
            "catmull" => Some(3),
            _ => return FlagStatus::InvalidValue,
        };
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
    if accept_register && arg.starts_with("-ap-select=") {
        let v = arg[11..].to_ascii_lowercase();
        match v.as_str() {
            "auto" | "disc" | "prominences" | "roi" => {
                a.ap_select = Some(v);
                return FlagStatus::Ok;
            }
            _ => return FlagStatus::InvalidValue,
        }
    }
    if accept_register && arg.starts_with("-roi=") {
        let nums: Vec<usize> = match arg[5..].split(',').map(|s| s.trim().parse::<usize>()).collect() {
            Ok(v) => v,
            Err(_) => return FlagStatus::InvalidValue,
        };
        if let [x, y, w, h] = nums[..]
            && w >= 16
            && h >= 16
        {
            a.roi = Some((x, y, w, h));
            return FlagStatus::Ok;
        }
        return FlagStatus::InvalidValue;
    }
    if accept_register && arg.starts_with("-prom-margin=") {
        let Some(v) = strtod(&arg[13..]) else {
            return FlagStatus::InvalidValue;
        };
        if !(0.0..=2.0).contains(&v) {
            return FlagStatus::InvalidValue;
        }
        a.prom_margin = Some(v);
        return FlagStatus::Ok;
    }
    if accept_register && arg.starts_with("-prom-ratio=") {
        let Some(v) = strtod(&arg[12..]) else {
            return FlagStatus::InvalidValue;
        };
        if !(0.0..=1.0).contains(&v) {
            return FlagStatus::InvalidValue;
        }
        a.prom_ratio = Some(v);
        return FlagStatus::Ok;
    }
    if accept_stack && arg.starts_with("-keeps=") {
        let ks: Vec<f64> = match arg[7..].split(',').map(|s| s.trim().parse::<f64>()).collect() {
            Ok(v) => v,
            Err(_) => return FlagStatus::InvalidValue,
        };
        if ks.is_empty() || ks.iter().any(|k| !(0.1..=100.0).contains(k)) {
            return FlagStatus::InvalidValue;
        }
        a.keeps = ks;
        return FlagStatus::Ok;
    }
    if (accept_register || accept_stack) && arg.starts_with("-ap-map=") {
        a.ap_map = Some(arg[8..].to_string());
        return FlagStatus::Ok;
    }
    if accept_register && arg == "-ap-only" {
        a.ap_only = true;
        return FlagStatus::Ok;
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
            if let Some(v) = self.warp_interp {
                cfg.stack_warp_interp = v;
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
            if self.no_retry {
                cfg.alignment_points_retry = false;
            }
            if self.fill_failed {
                cfg.alignment_points_fill_failed = true;
            }
            if self.gradient {
                cfg.alignment_points_method = 1;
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

/// Pooled reader for a single SER file: opens the header once and keeps a pool
/// of lightweight `File` handles so parallel frame reads never contend on locks
/// or re-parse the 178-byte header per frame.
struct SerSource {
    path: std::path::PathBuf,
    pool: std::sync::Mutex<Vec<std::fs::File>>,
    header: astrot_io::ser::SerHeader,
    data_offset: u64,
    frame_bytes: usize,
}

impl SerSource {
    fn open(seq: &Sequence) -> Option<Self> {
        if seq.seq_type != SeqType::Ser {
            return None;
        }
        let path = seq.image_path(0)?;
        let reader = astrot_io::ser::SerReader::open(&path).ok()?;
        let header = reader.header().clone();
        let (data_offset, frame_bytes) = reader.frame_span(0);
        let file = std::fs::File::open(&path).ok()?;
        Some(Self { path, pool: std::sync::Mutex::new(vec![file]), header, data_offset, frame_bytes })
    }

    fn acquire_file(&self) -> Option<std::fs::File> {
        if let Ok(mut guard) = self.pool.lock()
            && let Some(f) = guard.pop()
        {
            return Some(f);
        }
        std::fs::File::open(&self.path).ok()
    }

    fn release_file(&self, f: std::fs::File) {
        if let Ok(mut guard) = self.pool.lock()
            && guard.len() < 32
        {
            guard.push(f);
        }
    }

    fn read_planes(&self, i: usize) -> Option<Vec<Vec<u16>>> {
        use astrot_io::ser::{SerColor, SerDepth};
        use std::io::{Read, Seek, SeekFrom};
        if i >= self.header.frame_count as usize || self.frame_bytes == 0 {
            return None;
        }
        let mut f = self.acquire_file()?;
        let off = self.data_offset + (self.frame_bytes as u64) * (i as u64);
        let mut raw = vec![0u8; self.frame_bytes];
        let res = f.seek(SeekFrom::Start(off)).and_then(|_| f.read_exact(&mut raw));
        self.release_file(f);
        res.ok()?;

        let (w, h) = (self.header.width, self.header.height);
        let c = self.header.color.planes();
        let bgr = self.header.color == SerColor::Bgr;
        let big = self.header.big_endian;
        let mut planes = vec![vec![0u16; w * h]; c];
        match self.header.depth {
            SerDepth::U8 => {
                if c == 1 {
                    crate::parx::chunks_exact_mut_enum(&mut planes[0], w, |y, dst| {
                        let fy = h - 1 - y;
                        let src = &raw[fy * w..(fy + 1) * w];
                        for (d, &s) in dst.iter_mut().zip(src.iter()) {
                            *d = u16::from(s);
                        }
                    });
                } else {
                    for p in 0..c {
                        let tp = if bgr && c == 3 { 2 - p } else { p };
                        crate::parx::chunks_exact_mut_enum(&mut planes[tp], w, |y, dst| {
                            let fy = h - 1 - y;
                            let row = &raw[fy * w * c..(fy + 1) * w * c];
                            for (x, d) in dst.iter_mut().enumerate() {
                                *d = u16::from(row[x * c + p]);
                            }
                        });
                    }
                }
            }
            SerDepth::U16 => {
                if c == 1 {
                    crate::parx::chunks_exact_mut_enum(&mut planes[0], w, |y, dst| {
                        let fy = h - 1 - y;
                        let row = &raw[fy * w * 2..(fy + 1) * w * 2];
                        if big {
                            for (x, d) in dst.iter_mut().enumerate() {
                                *d = u16::from_be_bytes([row[x * 2], row[x * 2 + 1]]);
                            }
                        } else {
                            for (x, d) in dst.iter_mut().enumerate() {
                                *d = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                            }
                        }
                    });
                } else {
                    for p in 0..c {
                        let tp = if bgr && c == 3 { 2 - p } else { p };
                        crate::parx::chunks_exact_mut_enum(&mut planes[tp], w, |y, dst| {
                            let fy = h - 1 - y;
                            let row = &raw[fy * w * c * 2..(fy + 1) * w * c * 2];
                            if big {
                                for (x, d) in dst.iter_mut().enumerate() {
                                    let o = (x * c + p) * 2;
                                    *d = u16::from_be_bytes([row[o], row[o + 1]]);
                                }
                            } else {
                                for (x, d) in dst.iter_mut().enumerate() {
                                    let o = (x * c + p) * 2;
                                    *d = u16::from_le_bytes([row[o], row[o + 1]]);
                                }
                            }
                        });
                    }
                }
            }
        }
        Some(planes)
    }
}

/// Raw u16 planes (in MPP integer domain: `0..255` for 8-bit captures, `0..65535`
/// for 16-bit captures), planar layout, bottom-up FITS row order.
fn read_frame_raw_u16(seq: &Sequence, ser: Option<&SerSource>, i: usize) -> Option<Vec<Vec<u16>>> {
    if let Some(ser) = ser {
        return ser.read_planes(i);
    }
    let img = seq.load_image(i).ok()?;
    let scale = if seq.bitpix == 8 { 255.0 } else { 65535.0 };
    let mut planes = Vec::with_capacity(img.channels());
    for c in 0..img.channels() {
        let p = img.plane(c)?;
        planes.push(crate::parx::map_collect(p, |&v| (v * scale).round().clamp(0.0, scale) as u16));
    }
    Some(planes)
}

/// Bayer pattern of frame `i` when single-plane CFA; None otherwise.
fn frame_bayer_pattern(seq: &Sequence, ser: Option<&SerSource>, i: usize) -> Option<String> {
    if seq.nb_layers > 1 {
        return None;
    }
    // The header of a SER names the mosaic of its rows as stored (top down); the frames are read
    // bottom up (the FITS row order), and on an even number of rows that order swaps the parity
    // of every row: the pattern of the frames is the one of the header flipped upside down.
    let flipped = |pat: &str, h: usize| -> String {
        if h % 2 == 1 {
            return pat.to_string();
        }
        match pat {
            "RGGB" => "GBRG",
            "GBRG" => "RGGB",
            "BGGR" => "GRBG",
            "GRBG" => "BGGR",
            other => other,
        }
        .to_string()
    };
    if let Some(ser) = ser {
        return ser.header.color.bayer_pattern().map(|p| flipped(p, ser.header.height));
    }
    match seq.seq_type {
        SeqType::Ser => {
            let path = seq.image_path(i)?;
            let r = astrot_io::ser::SerReader::open(&path).ok()?;
            r.header().color.bayer_pattern().map(|p| flipped(p, r.header().height))
        }
        _ => {
            let (meta, size) = seq.frame_header(i).ok()?;
            super::cfa::bayer_of_header(&meta, size[1]).map(|b| b.name().to_string())
        }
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

/// `read_analysis_frame`: mono luminance in the analysis container (`0..255` for
/// 8-bit captures, `0..65535` for 16-bit).
fn read_analysis_frame(seq: &Sequence, ser: Option<&SerSource>, i: usize, cfg: &MppConfig, pattern: Option<&str>) -> Option<Vec<u16>> {
    let mut planes = read_frame_raw_u16(seq, ser, i)?;
    let (w, h) = (seq.rx, seq.ry);
    let mut mono: Vec<u16> = if planes.len() == 1 {
        match pattern {
            // the fast profile: the luminance straight from the mosaic, in one pass
            Some(pat) if cfg.alignment_points_method == 1 => astrot_cv::ocv::bayer_luma_bilinear_u16(&planes[0], w, h, pat)?,
            Some(pat) => {
                let code = bayer_code(pat)?;
                let rgb = astrot_cv::ocv::mpp_bayer_to_rgb_u16(&planes[0], w, h, code);
                let mut gray = vec![0u16; w * h];
                astrot_cv::ocv::rgb_to_gray_u16(&rgb, w, h, true, &mut gray);
                gray
            }
            None => std::mem::take(&mut planes[0]),
        }
    } else {
        gray_from_planes(&planes, w, h)
    };
    if cfg.bitdepth == 8 && crate::parx::any(&mono, |&v| v > 255) {
        crate::parx::each_mut(&mut mono[..], |v| {
            *v = (*v).min(255);
        });
    }
    Some(mono)
}

/// How far the samples of a capture are from filling their 16-bit words: cameras of 10, 12 and
/// 14 bits are often recorded with their own values. The brightness and contrast limits of the
/// analysis are on the full scale, so its frames are brought there (the stack keeps the samples
/// as they are). The depth is the one a film declares, when the samples agree, or the one a peak
/// within 10 or 12 bits tells.
fn analysis_shift(seq: &Sequence, ser: Option<&SerSource>, cfg: &MppConfig) -> u32 {
    let n = seq.number.max(0) as usize;
    if cfg.bitdepth == 8 || n == 0 {
        return 0;
    }
    let mut peak = 0u16;
    for i in [0, n / 4, n / 2, 3 * n / 4, n - 1] {
        let Some(planes) = read_frame_raw_u16(seq, ser, i) else { continue };
        peak = planes.iter().flat_map(|p| crate::parx::blocks(p, |_, part| part.iter().copied().max().unwrap_or(0))).fold(peak, u16::max);
    }
    let declared = ser.map_or(16, |s| s.header.bits);
    sample_shift(peak, declared)
}

fn sample_shift(peak: u16, declared: i32) -> u32 {
    let used = 16 - peak.leading_zeros();
    match declared {
        0 | 16.. => match used {
            0 | 13.. => 0,
            11 | 12 => 4,
            _ => 6,
        },
        bits => {
            let bits = bits.clamp(9, 15) as u32;
            if peak > 0 && used <= bits { 16 - bits } else { 0 }
        }
    }
}

/// An analysis frame brought to the full scale (`analysis_shift`).
fn shifted(frame: Option<Vec<u16>>, shift: u32) -> Option<Vec<u16>> {
    let mut frame = frame?;
    if shift > 0 {
        // a hot sample of a frame that was not looked at stays at the top of the scale
        crate::parx::each_mut(&mut frame[..], |v| *v = (u32::from(*v) << shift).min(65535) as u16);
    }
    Some(frame)
}

/// `read_full_frame`: all channels as interleaved u16; CFA mosaics are
/// demosaiced via the selected algorithm for SER or bilinear for FITS.
fn read_full_frame(seq: &Sequence, ser: Option<&SerSource>, i: usize, cfg: &MppConfig, pattern: Option<&str>) -> Option<Vec<u16>> {
    let mut planes = read_frame_raw_u16(seq, ser, i)?;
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
    let Some(pat) = pattern else { return Some(std::mem::take(&mut planes[0])) };
    let max_val = if cfg.bitdepth == 8 { 255.0 } else { 65535.0 };
    match seq.seq_type {
        SeqType::Ser => {
            let raw: Vec<f32> = crate::parx::map_collect(&planes[0], |&v| f32::from(v));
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
            let out = astrot_demosaic::demosaic_plan(m, w, h, &raw, pat, max_val).ok()?;
            let mut inter = vec![0u16; w * h * 3];
            let hi = max_val as u16;
            crate::parx::simd(|| {
                for x in 0..w * h {
                    inter[x * 3] = astrot_stats::robust::roundf_to_word(out.red[x]).min(hi);
                    inter[x * 3 + 1] = astrot_stats::robust::roundf_to_word(out.green[x]).min(hi);
                    inter[x * 3 + 2] = astrot_stats::robust::roundf_to_word(out.blue[x]).min(hi);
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

/// The reader of Stage C in the fast profile: the rectangle `rect` of frame `i` (the whole frame
/// when `full`) as channel rows into `out`, on the 16-bit scale. A Bayer mosaic is demosaiced
/// with the chosen method on the rectangle (with the border the method needs, on whole 2 x 2
/// cells) and bilinearly elsewhere; other frames are their stored samples.
#[allow(clippy::too_many_arguments)]
fn read_rect_frame(
    seq: &Sequence,
    ser: Option<&SerSource>,
    i: usize,
    cfg: &MppConfig,
    pattern: Option<&str>,
    rect: [usize; 4],
    full: bool,
    out: &mut astrot_register::mpp::warp_multi::RectFrame,
) -> bool {
    thread_local! {
        static CROP: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let Some(planes) = read_frame_raw_u16(seq, ser, i) else { return false };
    let (w, h) = (seq.rx, seq.ry);
    let (rx0, ry0, rx1, ry1) = if full { (0, 0, w, h) } else { (rect[0].min(w), rect[1].min(h), rect[2].min(w), rect[3].min(h)) };
    if rx1 <= rx0 || ry1 <= ry0 {
        return false;
    }
    let (rw, rh) = (rx1 - rx0, ry1 - ry0);
    let mosaic = match pattern {
        Some(pat) if planes.len() == 1 => Some(pat),
        _ => None,
    };
    let cn = if mosaic.is_some() { 3 } else { planes.len() };
    out.data.resize(rw * rh * cn, 0.0);
    (out.x0, out.y0, out.w, out.h, out.cn) = (rx0, ry0, rw, rh, cn);
    let Some(pat) = mosaic else {
        // the stored samples
        crate::parx::chunks_mut_enum(&mut out.data[..], rw * cn, |y, rows| {
            for (c, plane) in planes.iter().enumerate() {
                let s = (ry0 + y) * w + rx0;
                for (d, &v) in rows[c * rw..(c + 1) * rw].iter_mut().zip(&plane[s..s + rw]) {
                    *d = f32::from(v);
                }
            }
        });
        return true;
    };
    let mosaic = &planes[0];
    let max_val = if cfg.bitdepth == 8 { 255.0 } else { 65535.0 };
    let method = match cfg.debayer_method {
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
    // the method's rectangle, widened by its border on whole 2 x 2 cells (the crop keeps the
    // pattern of the frame)
    const MARGIN: usize = 16;
    let x0 = rect[0].min(w).saturating_sub(MARGIN) & !1;
    let y0 = rect[1].min(h).saturating_sub(MARGIN) & !1;
    let x1 = (rect[2] + MARGIN).min(w);
    let y1 = (rect[3] + MARGIN).min(h);
    let method_fits = method != astrot_demosaic::Method::Bilinear && x1 > x0 + 8 && y1 > y0 + 8;
    if (full || !method_fits) && !astrot_cv::ocv::bayer_bilinear_rows_f32(mosaic, w, h, pat, rx0, ry0, rw, rh, &mut out.data) {
        return false;
    }
    if !method_fits {
        return true;
    }
    let (cw, ch) = (x1 - x0, y1 - y0);
    let rgb = CROP.with(|crop| {
        let mut crop = crop.borrow_mut();
        crop.resize(cw * ch, 0.0);
        for y in 0..ch {
            let s = (y0 + y) * w + x0;
            for (d, &v) in crop[y * cw..(y + 1) * cw].iter_mut().zip(&mosaic[s..s + cw]) {
                *d = f32::from(v);
            }
        }
        astrot_demosaic::demosaic_plan_cold(method, cw, ch, &crop, pat, max_val).ok()
    });
    let Some(rgb) = rgb else { return false };
    // pasted without the margin (except where the crop reaches the edge of the frame), inside
    // the rectangle of `out`
    let px0 = (if x0 == 0 { x0 } else { x0 + MARGIN }).max(rx0);
    let py0 = (if y0 == 0 { y0 } else { y0 + MARGIN }).max(ry0);
    let px1 = (if x1 == w { x1 } else { x1.saturating_sub(MARGIN) }).min(rx1);
    let py1 = (if y1 == h { y1 } else { y1.saturating_sub(MARGIN) }).min(ry1);
    for fy in py0..py1 {
        let s = (fy - y0) * cw;
        let d = (fy - ry0) * 3 * rw;
        for (c, plane) in [&rgb.red, &rgb.green, &rgb.blue].into_iter().enumerate() {
            let row = &mut out.data[d + c * rw..d + (c + 1) * rw];
            for fx in px0..px1 {
                row[fx - rx0] = plane[s + fx - x0].clamp(0.0, max_val);
            }
        }
    }
    true
}

/// `mpp_analysis_in_flight_slots`'s peak_bpp: 8 mono / 14 CFA / 18 RGB.
fn peak_bpp(seq: &Sequence, ser: Option<&SerSource>, is_cfa: bool) -> i32 {
    let rgb = match ser {
        Some(s) => s.header.color.planes() == 3,
        None => seq.nb_layers > 1,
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
fn seq_is_cfa(seq: &Sequence, ser: Option<&SerSource>) -> bool {
    if seq.nb_layers > 1 {
        return false;
    }
    frame_bayer_pattern(seq, ser, 0).is_some()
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
/// When the other programs already use a good part of it, what is left, but not under half of the
/// machine: the frames kept in memory are only faster than the ones read again from the disk.
fn mem_budget() -> u64 {
    let free = astrot_core::host::available_memory_bytes().unwrap_or(u64::MAX);
    astrot_core::host::total_memory_bytes().map_or(6 << 30, |total| (free / 10 * 9).max(total / 2).min(total / 5 * 4))
}

/// What the analysis stage needs to know about the sequence it reads: a CFA frame carries one
/// plane and the pattern of its sites, and both are read once per run.
struct AnalyzeCtx<'a> {
    is_cfa: bool,
    pat: Option<String>,
    _marker: std::marker::PhantomData<&'a Sequence>,
}

fn analyze_ctx<'a>(seq: &'a Sequence, ser: Option<&SerSource>) -> AnalyzeCtx<'a> {
    let is_cfa = seq_is_cfa(seq, ser);
    let pat = frame_bayer_pattern(seq, ser, 0);
    AnalyzeCtx { is_cfa, pat, _marker: std::marker::PhantomData }
}

/// The progress of one stage on the live log, as its share `from..to` of the whole command; `text`
/// names the stage until it reports a step of its own.
fn stage_progress(text: &str, from: f64, to: f64) -> impl FnMut(f64, Option<&str>) + Send + use<> {
    let mut text = text.to_string();
    astrot_core::live::progress(&text, from);
    move |p, step| {
        if let Some(s) = step {
            text = s.to_string();
        }
        astrot_core::live::progress(&text, from + (to - from) * p.clamp(0.0, 1.0));
    }
}

/// Where the first and the second stage end in the progress of a command that runs all three.
const ANALYZE_END: f64 = 0.35;
const REGISTER_END: f64 = 0.6;

/// Stage A (`mpp_analyze`) of `mpp` / `register_mpp`.
#[allow(clippy::too_many_arguments)]
fn mpp_analyze_pipeline(
    seq: &Sequence,
    ser: Option<&SerSource>,
    cfg: &MppConfig,
    included: &[u8],
    seed: &[f64],
    max_threads: usize,
    end: f64,
    messages: &mut Vec<String>,
) -> Result<MppRun> {
    let n = seq.number.max(0) as usize;
    let (w, h) = (seq.rx, seq.ry);
    let nlayers = seq.nb_layers.max(1) as usize;
    let c = analyze_ctx(seq, ser);
    let pb = peak_bpp(seq, ser, c.is_cfa);
    let shift = analysis_shift(seq, ser, cfg);
    let read_analysis = |i: usize| -> Option<Vec<u16>> { shifted(read_analysis_frame(seq, ser, i, cfg, c.pat.as_deref()), shift) };
    let mut log = |m: &str| messages.push(m.to_string());
    let mut progress = stage_progress("Analyze: reading frames", 0.0, end);
    mpp_analyze(n, cfg, included, w, h, nlayers, pb, mem_budget(), max_threads, read_analysis, &mut progress, &mut log, seed)
        .map_err(|e| Error::param("mpp", format!("Stage A failed (code {e})")))
}

/// Stage B entry (`mpp_recompute_qualities`) + per-AP shift compute - runs
/// after Stage A's quality has been published, exactly like the C++ command.
fn mpp_stages_b(
    seq: &Sequence,
    ser: Option<&SerSource>,
    run: &mut MppRun,
    max_threads: usize,
    share: (f64, f64),
    messages: &mut Vec<String>,
) -> Result<()> {
    let cfg = run.cfg.clone();
    let c = analyze_ctx(seq, ser);
    let pb = peak_bpp(seq, ser, c.is_cfa);
    let shift = analysis_shift(seq, ser, &cfg);
    let read_analysis = |i: usize| -> Option<Vec<u16>> { shifted(read_analysis_frame(seq, ser, i, &cfg, c.pat.as_deref()), shift) };
    let mut log = |m: &str| messages.push(m.to_string());
    // the ranking reads the frames the analysis did not keep, the shifts take the rest
    let ranked = share.0 + 0.3 * (share.1 - share.0);
    let mut progress = stage_progress("Register: computing per-AP qualities", share.0, ranked);
    mpp_recompute_qualities(run, read_analysis, mem_budget(), max_threads, pb, &mut progress, &mut log)
        .map_err(|e| Error::param("mpp", format!("per-AP frame ranking failed (code {e})")))?;
    let mut progress = stage_progress("Register: correlating per-AP boxes", ranked, share.1);
    mpp_compute_shifts(run, read_analysis, &mut progress, &mut log)
        .map_err(|e| Error::param("mpp", format!("Stage B failed (code {e})")))?;
    Ok(())
}

/// Stage C (stack) on an existing run, derotating the disc when the caller asked for it.
#[allow(clippy::too_many_arguments)]
fn run_stage_c(
    seq: &Sequence,
    ser: Option<&SerSource>,
    run: &mut MppRun,
    cfg_stack: Option<&MppConfig>,
    derot: Option<DiscDerot>,
    max_threads: usize,
    share: (f64, f64),
    messages: &mut Vec<String>,
) -> Result<StackOutput> {
    let pat = frame_bayer_pattern(seq, ser, 0);
    let is_cfa = seq_is_cfa(seq, ser);
    let n = seq.number.max(0) as usize;
    let live: Vec<u8> = crate::parx::collect_range(n, |i| u8::from(seq.imgparam[i].incl));
    let live_ref: Option<&[u8]> = Some(&live);
    let run_cfg_clone = run.cfg.clone();
    let read_full = |i: usize| -> Option<Vec<u16>> { read_full_frame(seq, ser, i, cfg_stack.unwrap_or(&run_cfg_clone), pat.as_deref()) };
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
    let mut progress = stage_progress("Stack: accumulating frames", share.0, share.1);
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

/// The configuration of one share of `-keeps=` (as the loop of the shares builds it).
fn share_cfg(cfg: &MppConfig, keep: f64, num_frames: usize) -> MppConfig {
    let mut step_cfg = cfg.clone();
    if keep.fract() == 0.0 && keep >= 1.0 {
        step_cfg.stack_frame_percent = keep.clamp(1.0, 100.0) as i32;
        step_cfg.stack_frame_number = -1;
    } else {
        step_cfg.stack_frame_number = ((num_frames as f64 * keep / 100.0).ceil() as i32).max(1);
    }
    step_cfg
}

/// Stage C of every share in one pass (fast profile, warp engine, no derotation).
fn run_stage_c_multi(
    seq: &Sequence,
    ser: Option<&SerSource>,
    run: &mut MppRun,
    cfgs: &[MppConfig],
    max_threads: usize,
    messages: &mut Vec<String>,
) -> Result<Vec<(usize, StackOutput)>> {
    let pat = frame_bayer_pattern(seq, ser, 0);
    let is_cfa = seq_is_cfa(seq, ser);
    let n = seq.number.max(0) as usize;
    let live: Vec<u8> = crate::parx::collect_range(n, |i| u8::from(seq.imgparam[i].incl));
    let first = cfgs.first().cloned().unwrap_or_else(|| run.cfg.clone());
    let read_full = |i: usize| -> Option<Vec<u16>> { read_full_frame(seq, ser, i, &first, pat.as_deref()) };
    // the fast profile: the colour frames are read on the rectangle the points need
    // the fast profile: every frame is read on the rectangle its points need
    let read_rect = |i: usize, rect: [usize; 4], full: bool, out: &mut astrot_register::mpp::warp_multi::RectFrame| -> bool {
        read_rect_frame(seq, ser, i, &first, pat.as_deref(), rect, full, out)
    };
    let rect_reader: Option<astrot_register::mpp::warp_multi::RectFrameProvider<'_>> = (first.alignment_points_method == 1)
        .then_some(&read_rect as &(dyn Fn(usize, [usize; 4], bool, &mut astrot_register::mpp::warp_multi::RectFrame) -> bool + Sync));
    let mut log = |m: &str| messages.push(m.to_string());
    mpp_stack_apply_multi(
        run,
        is_cfa,
        cfgs,
        Some(&live),
        read_full,
        rect_reader,
        seq.rx,
        seq.ry,
        usize::try_from(seq.nb_layers.max(1)).unwrap_or(1),
        None,
        max_threads,
        &mut stage_progress("Stack: accumulating frames", REGISTER_END, 1.0),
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
    e.max_threads()
}

fn ensure_fit_ext(e: &Engine, path: &str) -> String {
    if std::path::Path::new(path).extension().is_none() { format!("{path}.{}", e.fits_ext) } else { path.to_string() }
}

fn share_path(base: &str, keep: f64) -> String {
    let path = std::path::Path::new(base);
    let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = base.strip_suffix(&format!(".{ext}")).unwrap_or(base);
    let share = if keep.fract() == 0.0 { format!("{}", keep as i64) } else { format!("{keep}") };
    if ext.is_empty() { format!("{stem}_{share}pct") } else { format!("{stem}_{share}pct.{ext}") }
}

/// Filter `run.aps.records` according to `-ap-select=auto|disc|prominences|roi`.
fn filter_aps(run: &mut MppRun, p: &MppArgs) -> Result<()> {
    let mode = p.ap_select.as_deref().unwrap_or("auto");
    if mode == "auto" || run.aps.records.is_empty() {
        return Ok(());
    }
    let mw = (run.intersection[3] - run.intersection[2]).max(0) as usize;
    let mh = (run.intersection[1] - run.intersection[0]).max(0) as usize;
    let (ox, oy) = (run.intersection[2], run.intersection[0]);
    match mode {
        "roi" => {
            let (rx, ry, rw, rh) =
                p.roi.ok_or_else(|| Error::param("-roi", "-ap-select=roi needs the rectangle: -roi=x,y,width,height"))?;
            run.aps.records.retain(|ap| {
                let fx = ox + ap.x;
                let fy = oy + ap.y;
                fx >= rx as i32 && fx < (rx + rw) as i32 && fy >= ry as i32 && fy < (ry + rh) as i32
            });
        }
        "disc" | "prominences" => {
            if mw == 0 || mh == 0 || run.mean_frame_i32.len() < mw * mh {
                return Err(Error::param("mpp", "empty reference frame for disc AP selection"));
            }
            let frame = &run.mean_frame_i32[..mw * mh];
            let wider = |(lo, hi): (i32, i32), (a, b): (i32, i32)| (lo.min(a), hi.max(b));
            let (min_v, max_v) =
                crate::parx::blocks(frame, |_, part| part.iter().fold((i32::MAX, i32::MIN), |ends, &v| wider(ends, (v, v))))
                    .into_iter()
                    .fold((i32::MAX, i32::MIN), wider);
            if max_v <= min_v {
                return Err(Error::param("mpp", "flat reference frame: cannot segment disc"));
            }
            let span = (max_v - min_v) as f64;
            // one sample of two
            let hist = crate::parx::histogram(frame.chunks(2).map(|two| two[0]).collect::<Vec<_>>().as_slice(), 256, |v| {
                Some((((v - min_v) as f64 / span) * 255.0).clamp(0.0, 255.0) as usize)
            });
            let total: u64 = hist.iter().sum();
            let pct = |q: f64| -> f64 {
                let target = (total as f64 * q).ceil() as u64;
                let mut acc = 0u64;
                for (b, &cnt) in hist.iter().enumerate() {
                    acc += cnt;
                    if acc >= target {
                        return f64::from(min_v) + (b as f64 / 255.0) * span;
                    }
                }
                f64::from(max_v)
            };
            let bg = pct(0.05);
            let peak = pct(0.99);
            let disc_thr = bg + 0.15 * (peak - bg);
            let (sum_x, sum_y, count) = crate::parx::blocks(frame, |first, part| {
                let on = part.iter().enumerate().filter(|(_, v)| f64::from(**v) >= disc_thr).map(|(i, _)| first + i);
                on.fold((0usize, 0usize, 0usize), |(x, y, n), at| (x + at % mw, y + at / mw, n + 1))
            })
            .into_iter()
            .fold((0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2));
            if count == 0 {
                return Err(Error::param("mpp", "cannot find solar/planetary disc for AP selection"));
            }
            let cx = sum_x as f64 / count as f64;
            let cy = sum_y as f64 / count as f64;
            let radius = (count as f64 / std::f64::consts::PI).sqrt().max(4.0);
            if mode == "disc" {
                run.aps.records.retain(|ap| {
                    let ax = (ap.x as usize).min(mw - 1);
                    let ay = (ap.y as usize).min(mh - 1);
                    let val = f64::from(run.mean_frame_i32[ay * mw + ax]);
                    let d = (f64::from(ap.x) - cx).hypot(f64::from(ap.y) - cy);
                    val >= disc_thr || d <= radius * 1.02
                });
            } else {
                let margin = p.prom_margin.unwrap_or(0.15).clamp(0.01, 2.0);
                let ratio = p.prom_ratio.unwrap_or(0.25).clamp(0.0, 1.0);
                let prom_thr = bg + ratio * (disc_thr - bg);
                run.aps.records.retain(|ap| {
                    let ax = (ap.x as usize).min(mw - 1);
                    let ay = (ap.y as usize).min(mh - 1);
                    let val = f64::from(run.mean_frame_i32[ay * mw + ax]);
                    let d = (f64::from(ap.x) - cx).hypot(f64::from(ap.y) - cy);
                    d >= radius * 0.90 && d <= radius * (1.0 + margin) && val >= prom_thr
                });
            }
        }
        _ => {}
    }
    if run.aps.records.is_empty() {
        return Err(Error::param("mpp", format!("no alignment points remain after -ap-select={mode}")));
    }
    Ok(())
}

/// Build an RGB image of the reference frame (`run.frame_cols x run.frame_rows`,
/// bottom-up FITS row order) with AP boxes drawn in green and optional ROI in red.
fn render_ap_map(run: &MppRun, roi: Option<(usize, usize, usize, usize)>) -> Result<astrot_core::Image> {
    let (w, h) = (run.frame_cols, run.frame_rows);
    let mw = (run.intersection[3] - run.intersection[2]).max(0) as usize;
    let mh = (run.intersection[1] - run.intersection[0]).max(0) as usize;
    let (ox, oy) = (run.intersection[2].max(0) as usize, run.intersection[0].max(0) as usize);
    // The mean frame has a scale of its own, above 8 bits even for a film of 8 bits: the map is only
    // looked at, so its brightest pixel is the white.
    let norm = run.mean_frame_i32.iter().copied().max().unwrap_or(1).max(1) as f32;
    let mut base = vec![0f32; w * h];
    let mh_eff = mh.min(h.saturating_sub(oy));
    let mw_eff = mw.min(w.saturating_sub(ox));
    if mh_eff > 0 && mw_eff > 0 {
        crate::parx::chunks_exact_mut_enum(&mut base[oy * w..(oy + mh_eff) * w], w, |y, row| {
            let srow = &run.mean_frame_i32[y * mw..y * mw + mw_eff];
            for x in 0..mw_eff {
                row[ox + x] = (srow[x] as f32 / norm).clamp(0.0, 1.0);
            }
        });
    }
    let mut planes = [base.clone(), base.clone(), base];
    let put = |planes: &mut [Vec<f32>; 3], x: usize, y: usize, rgb: [f32; 3]| {
        if x < w && y < h {
            for (c, &v) in rgb.iter().enumerate() {
                planes[c][y * w + x] = v;
            }
        }
    };
    let rect = |planes: &mut [Vec<f32>; 3], x0: usize, y0: usize, x1: usize, y1: usize, rgb: [f32; 3]| {
        for x in x0..=x1.min(w.saturating_sub(1)) {
            put(planes, x, y0, rgb);
            put(planes, x, y1, rgb);
        }
        for y in y0..=y1.min(h.saturating_sub(1)) {
            put(planes, x0, y, rgb);
            put(planes, x1, y, rgb);
        }
    };
    for ap in &run.aps.records {
        let x0 = (ox as i32 + ap.box_x_low).max(0) as usize;
        let x1 = (ox as i32 + ap.box_x_high).max(0) as usize;
        let y0 = (oy as i32 + ap.box_y_low).max(0) as usize;
        let y1 = (oy as i32 + ap.box_y_high).max(0) as usize;
        rect(&mut planes, x0, y0, x1, y1, [0.2, 1.0, 0.2]);
        let cx = (ox as i32 + ap.x).max(0) as usize;
        let cy = (oy as i32 + ap.y).max(0) as usize;
        put(&mut planes, cx, cy, [0.2, 1.0, 0.2]);
    }
    if let Some((rx, ry, rw, rh)) = roi {
        rect(&mut planes, rx, ry, (rx + rw).saturating_sub(1), (ry + rh).saturating_sub(1), [1.0, 0.2, 0.2]);
    }
    let mut data = Vec::with_capacity(w * h * 3);
    for p in &planes {
        data.extend_from_slice(p);
    }
    astrot_core::Image::from_planar(w, h, 3, data).map_err(|err| Error::param("mpp", format!("invalid AP map: {err}")))
}

/// The header of a stack: what the capture says of itself. The derotation reads the time of the
/// middle of the film in it.
fn capture_meta(seq: &Sequence, ser: Option<&SerSource>) -> astrot_core::Metadata {
    use astrot_core::CardValue;
    let used: Vec<usize> = (0..seq.imgparam.len()).filter(|&i| seq.imgparam[i].incl).collect();
    let (Some(&first), Some(&last)) = (used.first(), used.last()) else { return Default::default() };
    let mut meta = astrot_core::Metadata::default();
    if let Some(s) = ser {
        for (key, value, comment) in [
            ("INSTRUME", &s.header.instrument, "Camera"),
            ("TELESCOP", &s.header.telescope, "Telescope"),
            ("OBSERVER", &s.header.observer, "Observer"),
        ] {
            let value = value.trim_matches(|c: char| c == '\0' || c.is_whitespace());
            if !value.is_empty() {
                meta.set(key, CardValue::Str(value.to_string()), comment);
            }
        }
        let time = |i: usize| s.header.timestamps.get(i).copied().filter(|t| *t > 0);
        if let (Some(a), Some(b)) = (time(first), time(last)) {
            for (key, at, comment) in [
                ("DATE-OBS", a.min(b), "UTC of the first frame"),
                ("DATE-AVG", a.min(b) + a.abs_diff(b) / 2, "UTC of the middle of the capture"),
                ("DATE-END", a.max(b), "UTC of the last frame"),
            ] {
                if let Some(date) = astrot_io::ser::ser_timestamp_to_fits_date(at) {
                    meta.set(key, CardValue::Str(date), comment);
                }
            }
        }
        meta.set("ROWORDER", CardValue::Str("BOTTOM-UP".into()), "Order of the rows in image array");
    } else {
        let read = |i: usize| seq.frame_metadata(i).ok();
        let ticks = |m: &astrot_core::Metadata| m.get_str("DATE-OBS").and_then(astrot_io::ser::date_obs_to_ser_timestamp);
        let Some(m) = read(first) else { return meta };
        let end = read(last).as_ref().and_then(ticks);
        let start = ticks(&m);
        meta.cards = m.cards;
        for key in ["BAYERPAT", "XBAYROFF", "YBAYROFF", "DATAMAX", "DATAMIN", "DATE-AVG", "DATE-END"] {
            meta.remove(key);
        }
        if let (Some(a), Some(b)) = (start, end)
            && let Some(date) = astrot_io::ser::ser_timestamp_to_fits_date(a.min(b) + a.abs_diff(b) / 2)
        {
            meta.set("DATE-AVG", CardValue::Str(date), "UTC of the middle of the capture");
        }
    }
    meta
}

fn save_stacked(e: &Engine, path: &str, out: &StackOutput, meta: &astrot_core::Metadata) -> Result<usize> {
    let data: Vec<f32> = crate::parx::map_collect(&out.data_u16[..], |&v| f32::from(v) * (1.0 / 65535.0));
    let mut img = astrot_core::Image::from_interleaved(out.width, out.height, out.channels, &data)
        .map_err(|err| Error::param("mpp", format!("invalid stacked image: {err}")))?;
    img.meta = meta.clone();
    let fmt = if out.output_32bit { astrot_core::SampleFormat::F32 } else { astrot_core::SampleFormat::U16 };
    let p = e.cwd.join(path);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
    }
    astrot_fits::write_image(&p, &img, fmt)?;
    Ok(img.width())
}

// ---------------------------------------------------------------------------
// Executors - flow mirrors process_mpp / process_register_mpp / process_stack_mpp.
// ---------------------------------------------------------------------------

/// The alignment points live on one grid: every frame must be as large as the first.
fn same_size(seq: &Sequence) -> Result<()> {
    let differs = |i: usize| {
        seq.imgparam[i].incl && astrot_seq::frames::Frame::open_sequence(seq, i).is_ok_and(|f| (f.width(), f.height()) != (seq.rx, seq.ry))
    };
    let frames = if seq.seq_type == SeqType::Regular { seq.imgparam.len() } else { 0 };
    if seq.is_variable || crate::parx::task_range(frames, differs).contains(&true) {
        return Err(Error::param("sequencename", "Images must have same dimensions."));
    }
    Ok(())
}

fn exec_mpp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MppArgs = de(v)?;
    run_mpp_with(e, &p, "mpp")
}

/// The whole multipoint pipeline on `p`: Stage A, optional AP filtering / AP map,
/// quality publishing, Stage B, and one or more Stage C stacks (`-keeps=`), with
/// optional disc derotation. `label` is the prefix emitted in progress messages.
#[allow(clippy::too_many_lines)]
pub(crate) fn run_mpp_with(e: &mut Engine, p: &MppArgs, label: &str) -> Result<Outcome> {
    let mut seq = load_sequence(e, &p.seqname)?;
    seq.check_basic_data()?;
    same_size(&seq)?;
    let ser = SerSource::open(&seq);
    // The share of the frames every point registers stays the one of the reference (100 % unless
    // -register-percent says otherwise): cutting it to the largest stacked share saved 15 % of the
    // time on a 2464-frame capture but lost detail at 5 to 20 pixels (measured against the
    // reference lucky-imaging stacker).
    let cfg = build_cfg(&seq, p, true, true);
    let shares = &p.keeps;
    let mut messages: Vec<String> = Vec::new();
    messages.push(format!(
        "{label}: {} frames, {}x{}, bitdepth={}{}",
        seq.number,
        seq.rx,
        seq.ry,
        cfg.bitdepth,
        if cfg.output_scale > 1.001 { " (upscaled)" } else { "" }
    ));
    let t0 = std::time::Instant::now();
    let n = seq.number.max(0) as usize;
    let included: Vec<u8> = crate::parx::collect_range(n, |i| u8::from(seq.imgparam[i].incl));
    let seed = if cfg.align_frames_seed_from_regdata { seed_from_regdata(&seq) } else { Vec::new() };
    let mut run = mpp_analyze_pipeline(
        &seq,
        ser.as_ref(),
        &cfg,
        &included,
        &seed,
        max_threads(e),
        if p.ap_only { 1.0 } else { ANALYZE_END },
        &mut messages,
    )?;
    filter_aps(&mut run, p)?;
    let analysed = t0.elapsed().as_secs_f64();
    messages.push(format!(
        "{label}: Stage A done - best={}, {} APs, stack_size={} ({analysed:.2} s)",
        run.best_frame_idx,
        run.aps.records.len(),
        run.stack_size
    ));
    let map_path = if let Some(m) = &p.ap_map {
        Some(ensure_fit_ext(e, m))
    } else if p.ap_only {
        Some(format!("{}_aps.{}", seq.name, e.fits_ext))
    } else {
        None
    };
    if let Some(map) = &map_path {
        let img = render_ap_map(&run, p.roi)?;
        let target = e.cwd.join(map);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
        }
        astrot_fits::write_image(&target, &img, astrot_core::SampleFormat::U16)?;
        messages.push(format!("{label}: map of the {} alignment points saved to {map}", run.aps.records.len()));
    }
    if p.ap_only {
        messages.insert(0, format!("{label}: {} alignment points on the first frame", run.aps.records.len()));
        return Ok(Outcome {
            messages,
            data: Some(serde_json::json!({
                "outputs": Vec::<String>::new(),
                "ap_map": map_path,
                "ap_count": run.aps.records.len(),
            })),
        });
    }
    publish_quality(&mut seq, &run)?;
    mpp_stages_b(&seq, ser.as_ref(), &mut run, max_threads(e), (ANALYZE_END, REGISTER_END), &mut messages)?;
    messages.push(format!(
        "{label}: Stage B done - {} shift failures ({:.2} s)",
        run.shifts.as_ref().map_or(0, |s| s.failure_counter),
        t0.elapsed().as_secs_f64()
    ));
    let derot = p.derot_geometry(&run, cfg.output_scale)?;
    let meta = capture_meta(&seq, ser.as_ref());
    let base = ensure_fit_ext(e, p.out.as_deref().unwrap_or(&format!("{}_stacked", seq.name)));
    let mut outputs = Vec::new();
    if shares.is_empty() {
        let out = run_stage_c(&seq, ser.as_ref(), &mut run, None, derot, max_threads(e), (REGISTER_END, 1.0), &mut messages)?;
        messages.push(format!("{label}: Stage C done - {}x{} stack ({} frames)", out.width, out.height, run.stack_size));
        save_stacked(e, &base, &out, &meta)?;
        messages.push(format!("{label}: stacked image saved to {base} ({}x{})", out.width, out.height));
        if out.output_32bit {
            messages.push("Stacking result will be stored as a 32-bit image".into());
        }
        outputs.push(base);
    } else if cfg.alignment_points_method == 1 && cfg.stack_method == MppStackMethod::Warp && shares.len() > 1 && derot.is_none() {
        // the fast profile: every frame read and warped once for all the shares
        let step_cfgs: Vec<MppConfig> = shares.iter().map(|&keep| share_cfg(&cfg, keep, run.num_frames)).collect();
        let outs = run_stage_c_multi(&seq, ser.as_ref(), &mut run, &step_cfgs, max_threads(e), &mut messages)?;
        for (&keep, (size, out)) in shares.iter().zip(outs) {
            let out_path = share_path(&base, keep);
            save_stacked(e, &out_path, &out, &meta)?;
            messages.push(format!(
                "{label}: {keep}% - {size} frames stacked ({}x{}, {:.2} s)",
                out.width,
                out.height,
                t0.elapsed().as_secs_f64()
            ));
            messages.push(format!("{label}: stacked image saved to {out_path} ({}x{})", out.width, out.height));
            if out.output_32bit && outputs.is_empty() {
                messages.push("Stacking result will be stored as a 32-bit image".into());
            }
            outputs.push(out_path);
        }
    } else {
        // the shares one after the other: each takes its part of the last stage
        let at = |k: usize| REGISTER_END + (1.0 - REGISTER_END) * k as f64 / shares.len() as f64;
        for (k, &keep) in shares.iter().enumerate() {
            let mut step_cfg = cfg.clone();
            let frac_frames = ((run.num_frames as f64 * keep / 100.0).ceil() as i32).max(1);
            if keep.fract() == 0.0 && keep >= 1.0 {
                step_cfg.stack_frame_percent = keep.clamp(1.0, 100.0) as i32;
                step_cfg.stack_frame_number = -1;
            } else {
                step_cfg.stack_frame_number = frac_frames;
            }
            let out = run_stage_c(&seq, ser.as_ref(), &mut run, Some(&step_cfg), derot, max_threads(e), (at(k), at(k + 1)), &mut messages)?;
            let out_path = if shares.len() > 1 { share_path(&base, keep) } else { base.clone() };
            save_stacked(e, &out_path, &out, &meta)?;
            messages.push(format!(
                "{label}: {keep}% - {} frames stacked ({}x{}, {:.2} s)",
                run.stack_size,
                out.width,
                out.height,
                t0.elapsed().as_secs_f64()
            ));
            messages.push(format!("{label}: stacked image saved to {out_path} ({}x{})", out.width, out.height));
            if out.output_32bit && outputs.is_empty() {
                messages.push("Stacking result will be stored as a 32-bit image".into());
            }
            outputs.push(out_path);
        }
    }
    let total = t0.elapsed().as_secs_f64();
    messages.push(format!("{label}: analysis {analysed:.2} s, total {total:.2} s"));
    let data = (outputs.len() > 1 || map_path.is_some()).then(|| {
        serde_json::json!({
            "outputs": outputs,
            "ap_map": map_path,
            "ap_count": run.aps.records.len(),
        })
    });
    Ok(Outcome { messages, data })
}

fn exec_register_mpp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MppArgs = de(v)?;
    let mut seq = load_sequence(e, &p.seqname)?;
    seq.check_basic_data()?;
    same_size(&seq)?;
    let ser = SerSource::open(&seq);
    let cfg = build_cfg(&seq, &p, true, false);
    let mut messages: Vec<String> = Vec::new();
    messages.push(format!("register_mpp: {} frames, {}x{}, bitdepth={}", seq.number, seq.rx, seq.ry, cfg.bitdepth));
    let n = seq.number.max(0) as usize;
    let included: Vec<u8> = crate::parx::collect_range(n, |i| u8::from(seq.imgparam[i].incl));
    let seed = if cfg.align_frames_seed_from_regdata { seed_from_regdata(&seq) } else { Vec::new() };
    let mut run = mpp_analyze_pipeline(&seq, ser.as_ref(), &cfg, &included, &seed, max_threads(e), 0.5, &mut messages)?;
    filter_aps(&mut run, &p)?;
    messages.push(format!(
        "register_mpp: Stage A done - best={}, {} APs, stack_size={}",
        run.best_frame_idx,
        run.aps.records.len(),
        run.stack_size
    ));
    publish_quality(&mut seq, &run)?;
    mpp_stages_b(&seq, ser.as_ref(), &mut run, max_threads(e), (0.5, 1.0), &mut messages)?;
    messages.push(format!("register_mpp: Stage B done - {} shift failures", run.shifts.as_ref().map_or(0, |s| s.failure_counter)));
    let sidecar_path = e.cwd.join(format!("{}.mpp", seq.name));
    let bytes = sidecar::serialize(&run)
        .map_err(|err| Error::param("register_mpp", format!("sidecar write to {} failed: {err}", sidecar_path.display())))?;
    astrot_core::atomic::save(&sidecar_path, bytes).map_err(|err| Error::io(&sidecar_path, err))?;
    messages.push(format!("register_mpp: sidecar written to {}", sidecar_path.display()));
    Ok(Outcome { messages, data: None })
}

fn exec_stack_mpp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MppArgs = de(v)?;
    let mut seq = load_sequence(e, &p.seqname)?;
    seq.check_basic_data()?;
    same_size(&seq)?;
    let ser = SerSource::open(&seq);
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
    let derot = p.derot_geometry(&run, cfg.output_scale)?;
    let meta = capture_meta(&seq, ser.as_ref());
    let out = run_stage_c(&seq, ser.as_ref(), &mut run, Some(&cfg), derot, max_threads(e), (0.0, 1.0), &mut messages)?;
    let out_path = ensure_fit_ext(e, p.out.as_deref().unwrap_or(&format!("{}_mpp_stacked.fit", seq.name)));
    save_stacked(e, &out_path, &out, &meta)?;
    messages.push(format!("stack_mpp: stacked image saved to {out_path} ({}x{})", out.width, out.height));
    if out.output_32bit {
        messages.push("Stacking result will be stored as a 32-bit image".into());
    }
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
            usage: "mpp seqname [-out=file] [-scale=N (1.0..3.0)] [-stack-percent=N] [-stack-frames=N] [-keeps=5,10,20,40] [-bg-fraction=F] [-bg-blend=F] [-skip-failed-aps] [-engine={patch|warp}] [-debayer={rcd|bilinear|vng|ahd|amaze|dcb|hphd|igv|lmmse}] [-align={planet|surface}] [-half-box=N] [-search-width=N] [-search-global=N] [-register-percent=N] [-ref-percent=N] [-fast-changing] [-min-brightness=N] [-min-contrast=N] [-min-structure=F] [-no-shifts] [-no-normalize] [-no-float-rank] [-noseed] [-zero-mean] [-no-refine] [-refine-frames=N] [-ap-step=N] [-shift-smooth=F] [-ap-select={auto|disc|prominences|roi}] [-roi=x,y,w,h] [-prom-margin=F] [-prom-ratio=F] [-ap-map=file] [-ap-only] [-32b] [-avi-bayer={auto|none|rggb|bggr|gbrg|grbg}] [-derot] [-derot-cx=N] [-derot-cy=N] [-derot-r=N] [-derot-pole=D] [-derot-sublat=D] [-derot-step=D] [-derot-period=H [-derot-interval=S]]",
            summary: "Multipoint registration and stacking of a sequence (stages A+B+C)",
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

    #[test]
    fn short_samples_are_brought_to_the_full_scale() {
        // a film of 16 bits, or one that uses them, stays as it is
        assert_eq!([sample_shift(60000, 16), sample_shift(9000, 16), sample_shift(0, 16)], [0, 0, 0]);
        // the depth of the film, unless its samples were already spread over the words
        assert_eq!([sample_shift(3000, 12), sample_shift(500, 14), sample_shift(60000, 12)], [4, 2, 0]);
        // no declared depth: the peak tells
        assert_eq!([sample_shift(4095, 16), sample_shift(1023, 16)], [4, 6]);
        assert_eq!(shifted(Some(vec![1, 4095, 65535]), 4), Some(vec![16, 65520, 65535]));
    }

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
