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
// This file is derived from the VeraLux HyperMetric Stretch script
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! VeraLux HyperMetric Stretch: `process_veralux_v6` with its anchors, the inverse hyperbolic
//! stretch of the luminance, the colour convergence and the hybrid grip, the Ready-to-Use output
//! scaling and soft clip, the Scientific linear expansion and the `AutoSolverThread` of Log D.
//! The arithmetic keeps the types NumPy 2 gives the script: single precision arrays, the stretch
//! promoted to double precision by the scalars `np.arcsinh(b)` and the norm, the Python floats
//! rounded to single precision when they meet a single precision array.

use astrot_core::{Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use super::np;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Error, Outcome, words};

/// `SENSOR_PROFILES` (database v2.2): the name of the profile and its luminance weights.
pub const SENSOR_PROFILES: &[(&str, [f64; 3])] = &[
    ("Rec.709 (Recommended)", [0.2126, 0.7152, 0.0722]),
    ("Sony IMX571 (ASI2600/QHY268)", [0.2944, 0.5021, 0.2035]),
    ("Sony IMX455 (ASI6200/QHY600)", [0.2987, 0.5001, 0.2013]),
    ("Sony IMX410 (ASI2400)", [0.3015, 0.505, 0.1935]),
    ("Sony IMX269 (Altair/ToupTek)", [0.304, 0.501, 0.195]),
    ("Sony IMX294 (ASI294)", [0.3068, 0.5008, 0.1925]),
    ("Sony IMX533 (ASI533)", [0.291, 0.5072, 0.2018]),
    ("Sony IMX676 (ASI676)", [0.288, 0.51, 0.202]),
    ("Sony IMX585 (ASI585) - STARVIS 2", [0.3431, 0.4822, 0.1747]),
    ("Sony IMX662 (ASI662) - STARVIS 2", [0.343, 0.4821, 0.1749]),
    ("Sony IMX678 (ASI678) - STARVIS 2", [0.3426, 0.4825, 0.175]),
    ("Sony IMX462 (ASI462)", [0.3333, 0.4866, 0.1801]),
    ("Sony IMX715 (ASI715)", [0.341, 0.484, 0.175]),
    ("Sony IMX482 (ASI482)", [0.315, 0.495, 0.19]),
    ("Sony IMX183 (ASI183)", [0.2967, 0.4983, 0.205]),
    ("Sony IMX178 (ASI178)", [0.2346, 0.5206, 0.2448]),
    ("Sony IMX224 (ASI224)", [0.3402, 0.4765, 0.1833]),
    ("Canon EOS (Modern - 60D/600D/500D)", [0.26, 0.52, 0.22]),
    ("Canon EOS (Legacy - 300D/40D/20D)", [0.245, 0.535, 0.22]),
    ("Nikon DSLR (Modern - D5100/D7200)", [0.265, 0.51, 0.225]),
    ("Nikon DSLR (Legacy - D3/D300/D90)", [0.25, 0.53, 0.22]),
    ("Fujifilm X-Trans 5 HR", [0.28, 0.51, 0.21]),
    ("Panasonic MN34230 (ASI1600)", [0.265, 0.525, 0.21]),
    ("ZWO Seestar S50", [0.3333, 0.4866, 0.1801]),
    ("ZWO Seestar S30", [0.2928, 0.5053, 0.2019]),
    ("Narrowband HOO", [0.5, 0.25, 0.25]),
    ("Narrowband SHO", [0.3333, 0.34, 0.3267]),
];

/// `DEFAULT_PROFILE`.
pub const DEFAULT_PROFILE: &str = "Rec.709 (Recommended)";

/// The name of a `-space=` or `-sensor=` option (`_` for a space), refused when none of `names`
/// is it or starts with it.
pub(crate) fn known_name<'a>(option: &str, v: &str, mut names: impl Iterator<Item = &'a str>) -> Result<String> {
    let name = v.replace('_', " ");
    let low = name.trim().to_ascii_lowercase();
    if low.is_empty() || !names.any(|n| n.to_ascii_lowercase().starts_with(&low)) {
        return Err(Error::param(option, format!("unknown name {v}")));
    }
    Ok(name)
}

/// The weights of a profile, by its full name or the start of it ("Rec.709", "Sony IMX571").
pub fn profile_weights(name: &str) -> [f64; 3] {
    let low = name.trim().to_ascii_lowercase();
    SENSOR_PROFILES
        .iter()
        .find(|(n, _)| n.to_ascii_lowercase() == low)
        .or_else(|| SENSOR_PROFILES.iter().find(|(n, _)| !low.is_empty() && n.to_ascii_lowercase().starts_with(&low)))
        .map_or(SENSOR_PROFILES[0].1, |(_, w)| *w)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HmsParams {
    pub log_d: f64,
    pub protect_b: f64,
    pub convergence_power: f64,
    pub working_space: String,
    pub mode: String,
    pub target_bg: f64,
    /// The Unified Color Strategy slider of Ready-to-Use (-100 .. 100).
    pub unified: i64,
    /// Scientific mode: the grip, the shadow convergence and the linear expansion.
    pub color_grip: f64,
    pub shadow_convergence: f64,
    pub linear_expansion: f64,
    pub adaptive_anchor: bool,
    /// Solve Log D first (`AutoSolverThread`), then stretch with it.
    pub auto_log_d: bool,
}

impl Default for HmsParams {
    fn default() -> Self {
        Self {
            log_d: 2.0,
            protect_b: 6.0,
            convergence_power: 3.5,
            working_space: DEFAULT_PROFILE.into(),
            mode: "ready_to_use".into(),
            target_bg: 0.20,
            unified: 0,
            color_grip: 1.0,
            shadow_convergence: 0.0,
            linear_expansion: 0.0,
            adaptive_anchor: false,
            auto_log_d: false,
        }
    }
}

impl HmsParams {
    fn ready(&self) -> bool {
        self.mode == "ready_to_use"
    }

    /// `get_effective_params`: the grip, the shadow convergence and the linear expansion the
    /// mode gives the engine.
    pub fn effective(&self) -> (f64, f64, f64) {
        if self.ready() {
            let val = self.unified.clamp(-100, 100);
            if val < 0 { (1.0, (val.abs() as f64 / 100.0) * 3.0, 0.0) } else { (1.0 - ((val as f64 / 100.0) * 0.6), 0.0, 0.0) }
        } else {
            (self.color_grip, self.shadow_convergence, self.linear_expansion)
        }
    }
}

pub(crate) fn parse_hms(args: &[String]) -> Result<Value> {
    let mut p = HmsParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-log_d=") {
            p.log_d = words::num(v, "log_d")?;
        } else if let Some(v) = a.strip_prefix("-b=") {
            p.protect_b = words::num(v, "b")?;
        } else if let Some(v) = a.strip_prefix("-conv=") {
            p.convergence_power = words::num(v, "conv")?;
        } else if let Some(v) = a.strip_prefix("-space=") {
            p.working_space = known_name("space", v, SENSOR_PROFILES.iter().map(|(n, _)| *n))?;
        } else if let Some(v) = a.strip_prefix("-mode=") {
            if !matches!(v, "ready_to_use" | "scientific") {
                return Err(Error::param("mode", format!("unknown {v} (ready_to_use|scientific)")));
            }
            p.mode = v.into();
        } else if let Some(v) = a.strip_prefix("-target_bg=") {
            p.target_bg = words::num(v, "target_bg")?;
        } else if let Some(v) = a.strip_prefix("-unified=") {
            p.unified = words::num(v, "unified")?.round() as i64;
        } else if let Some(v) = a.strip_prefix("-grip=") {
            p.color_grip = words::num(v, "grip")?;
        } else if let Some(v) = a.strip_prefix("-shadow=") {
            p.shadow_convergence = words::num(v, "shadow")?;
        } else if let Some(v) = a.strip_prefix("-expansion=") {
            p.linear_expansion = words::num(v, "expansion")?;
        } else if a == "-adaptive_anchor" {
            p.adaptive_anchor = true;
        } else if a == "-auto" {
            p.auto_log_d = true;
        } else {
            return Err(astrot_core::Error::param("veralux_hms", format!("unknown option `{a}`")));
        }
    }
    ser(&p)
}

/// `r_w * R + g_w * G + b_w * B` of three single precision planes.
pub(crate) fn luminance(r: &[f32], g: &[f32], b: &[f32], w: [f64; 3]) -> Vec<f32> {
    let (wr, wg, wb) = (w[0] as f32, w[1] as f32, w[2] as f32);
    crate::parx::collect_range(r.len().min(g.len()).min(b.len()), |i| wr * r[i] + wg * g[i] + wb * b[i])
}

/// `VeraLuxCore.calculate_anchor`: the lowest 0.5 percentile of the channels, less 0.00025.
/// `size` is the number of samples of the whole array the stride is taken from.
pub fn calculate_anchor(planes: &[&[f32]], size: usize) -> f32 {
    if planes.len() == 3 {
        let stride = (size / 500_000).max(1);
        let floor =
            crate::parx::tasks(planes, |p| np::percentile32(&np::strided(p, stride), 0.5)).into_iter().fold(f32::INFINITY, f32::min);
        (floor - 0.00025f32).max(0.0)
    } else {
        let stride = (size / 200_000).max(1);
        (np::percentile32(&np::strided(planes[0], stride), 0.5) - 0.00025f32).max(0.0)
    }
}

/// `VeraLuxCore.calculate_anchor_adaptive`: the left foot (6 % of the peak) of the smoothed
/// 65536-bin histogram of the luminance.
pub fn calculate_anchor_adaptive(planes: &[&[f32]], weights: [f64; 3]) -> f32 {
    let lum;
    let base: &[f32] = if planes.len() == 3 {
        lum = luminance(planes[0], planes[1], planes[2], weights);
        &lum
    } else {
        planes[0]
    };
    let stride = (base.len() / 2_000_000).max(1);
    let sample = np::strided(base, stride);
    const BINS: usize = 65536;
    let hist = crate::parx::histogram(&sample, BINS, |v| (0.0..=1.0).contains(v).then(|| ((v * BINS as f32) as usize).min(BINS - 1)));
    // np.convolve(hist, np.ones(50) / 50, mode='same'): out[i] = sum of hist[i-25 ..= i+24].
    let smooth: Vec<f64> = (0..BINS)
        .map(|i| {
            let lo = i.saturating_sub(25);
            let hi = (i + 24).min(BINS - 1);
            hist[lo..=hi].iter().fold(0.0f64, |s, h| s + *h as f64 * 0.02)
        })
        .collect();
    let search_start = if smooth[..100].iter().any(|v| *v > 0.0) { 0 } else { 100 };
    let mut peak = search_start;
    for i in search_start..BINS {
        if smooth[i] > smooth[peak] {
            peak = i;
        }
    }
    let target = smooth[peak] * 0.06;
    let anchor = match (0..peak).rev().find(|i| smooth[*i] < target) {
        Some(i) => i as f32 / BINS as f32,
        None => np::percentile32(&sample, 0.5),
    };
    anchor.max(0.0)
}

/// `VeraLuxCore.hyperbolic_stretch` of a single precision array: `np.arcsinh` in single
/// precision, the rest in double precision (the scalars are NumPy doubles).
pub(crate) struct Hyper {
    d: f32,
    b: f32,
    d64: f64,
    b64: f64,
    term2: f64,
    norm: f64,
}

impl Hyper {
    pub(crate) fn new(d: f64, b: f64) -> Self {
        let (d, b) = (d.max(0.1), b.max(0.1));
        let term2 = b.asinh();
        let mut norm = (d * 1.0 + b).asinh() - term2;
        if norm.abs() < 1e-12 {
            norm = 1e-6;
        }
        Self { d: d as f32, b: b as f32, d64: d, b64: b, term2, norm }
    }

    #[inline]
    pub(crate) fn apply(&self, x: f32) -> f64 {
        let t1 = np::asinhf_ucrt(self.d * x + self.b);
        (f64::from(t1) - self.term2) / self.norm
    }

    /// The stretch of a Python float (the median of the solver).
    pub(crate) fn apply64(&self, x: f64) -> f64 {
        ((self.d64 * x + self.b64).asinh() - self.term2) / self.norm
    }
}

/// `VeraLuxCore.apply_linear_expansion` of the stretched luminance (`h x w`, double precision).
fn linear_expansion(data: &mut [f64], w: usize, h: usize, factor: f64) {
    if factor <= 0.001 {
        return;
    }
    let factor = factor.clamp(0.0, 1.0);
    let abs_max = crate::parx::blocks(data, |_, part| part.iter().copied().fold(f64::NEG_INFINITY, f64::max))
        .into_iter()
        .fold(f64::NEG_INFINITY, f64::max);
    let mut use_abs = false;
    if abs_max > 0.001 {
        let (y, x) = np::argmax2(data, w);
        let neighbours: Vec<f64> = np::window3(data, w, h, y, x).into_iter().filter(|v| *v < abs_max).collect();
        if let Some(m) = neighbours.iter().copied().reduce(f64::max) {
            use_abs = m >= abs_max * 0.20;
        }
    }
    let sample = np::strided64(data, (data.len() / 500_000).max(1));
    let low = np::percentile64(&sample, 0.001);
    let high = if use_abs { abs_max } else { np::percentile64(&sample, 99.999) };
    if high <= low {
        return;
    }
    crate::parx::each_mut(&mut data[..], |v| {
        let norm = ((*v - low) / (high - low)).clamp(0.0, 1.0);
        *v = *v * (1.0 - factor) + norm * factor;
    });
}

/// `VeraLuxCore.apply_mtf` of a single precision array with a Python float midtone.
pub(crate) fn apply_mtf(data: &mut [f32], m: f64) {
    let (t1, t2, mm) = ((m - 1.0) as f32, (2.0 * m - 1.0) as f32, m as f32);
    crate::parx::each_mut(&mut data[..], |v| {
        let r = (t1 * *v) / (t2 * *v - mm);
        *v = if r.is_nan() || r == f32::NEG_INFINITY {
            0.0
        } else if r == f32::INFINITY {
            1.0
        } else {
            r
        };
    });
}

/// A scalar of the output scaling with the type NumPy gives it: a NumPy single precision value
/// or a Python float.
#[derive(Clone, Copy)]
struct Num {
    v: f64,
    single: bool,
}

impl Num {
    fn f32(v: f32) -> Self {
        Self { v: f64::from(v), single: true }
    }
    fn py(v: f64) -> Self {
        Self { v, single: false }
    }
    /// `a <= b`: a mixed comparison rounds the weak Python float to single precision.
    fn le(self, b: Num) -> bool {
        if self.single != b.single { (self.v as f32) <= (b.v as f32) } else { self.v <= b.v }
    }
    fn lt(self, b: Num) -> bool {
        if self.single != b.single { (self.v as f32) < (b.v as f32) } else { self.v < b.v }
    }
    /// `self + k` with a Python float `k`.
    fn add_py(self, k: f64) -> Num {
        if self.single { Num::f32(self.v as f32 + k as f32) } else { Num::py(self.v + k) }
    }
    /// `self - k` with a Python float `k`.
    fn sub_py(self, k: f64) -> Num {
        if self.single { Num::f32(self.v as f32 - k as f32) } else { Num::py(self.v - k) }
    }
    /// `k / self` with a Python float `k`.
    fn py_div(self, k: f64) -> Num {
        if self.single { Num::f32(k as f32 / self.v as f32) } else { Num::py(k / self.v) }
    }
}

const RTU_PEDESTAL: f64 = 0.001;

/// `adaptive_output_scaling`: the floor at the median less 2.7 standard deviations, the soft
/// ceiling at the 99th percentile of the channels (or the physical maximum of the luminance when
/// it is no hot pixel), then the MTF that puts the background at `target_bg`.
fn adaptive_output_scaling(planes: &mut [Vec<f32>], w: usize, h: usize, weights: [f64; 3], target_bg: f64) {
    let rgb = planes.len() == 3;
    let l_owned;
    let l_raw: &[f32] = if rgb {
        l_owned = luminance(&planes[0], &planes[1], &planes[2], weights);
        &l_owned
    } else {
        &planes[0]
    };
    let median_l = f64::from(np::median32(l_raw));
    let std_l = f64::from(np::std32(l_raw));
    let (min_l32, max_l) = l_raw.iter().copied().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let min_l = f64::from(min_l32);
    let candidate = median_l - 2.7 * std_l;
    let global_floor = if candidate > min_l { candidate } else { min_l };
    let mut abs_max = Num::py(f64::from(max_l));
    let mut valid_physical_max = true;
    if abs_max.v > 0.001 {
        let (y, x) = np::argmax2(l_raw, w);
        let neighbours: Vec<f32> = np::window3(l_raw, w, h, y, x).into_iter().filter(|v| *v < max_l).collect();
        if let Some(m) = neighbours.iter().copied().reduce(f32::max)
            && m < (abs_max.v * 0.20) as f32
        {
            valid_physical_max = false;
        }
    }
    let mut soft_ceil = if rgb {
        let stride = (planes[0].len() / 500_000).max(1);
        let c: Vec<f32> = crate::parx::tasks(planes, |p| np::percentile32(&np::strided(p, stride), 99.0));
        let mut best = c[0];
        for v in &c[1..] {
            if *v > best {
                best = *v;
            }
        }
        Num::f32(best)
    } else {
        let stride = (l_raw.len() / 200_000).max(1);
        Num::f32(np::percentile32(&np::strided(l_raw, stride), 99.0))
    };
    let floor = Num::py(global_floor);
    if soft_ceil.le(floor) {
        soft_ceil = Num::py(global_floor + 1e-6);
    }
    if abs_max.le(soft_ceil) {
        abs_max = soft_ceil.add_py(1e-6);
    }
    let scale_contrast = soft_ceil.sub_py(global_floor).add_py(1e-9).py_div(0.98 - RTU_PEDESTAL);
    let final_scale = if valid_physical_max {
        let physical = abs_max.sub_py(global_floor).add_py(1e-9).py_div(1.0 - RTU_PEDESTAL);
        if physical.lt(scale_contrast) { physical } else { scale_contrast }
    } else {
        scale_contrast
    };
    let (gf, fs, ped) = (global_floor as f32, final_scale.v as f32, RTU_PEDESTAL as f32);
    for p in planes.iter_mut() {
        crate::parx::each_mut(&mut p[..], |v| *v = ((*v - gf) * fs + ped).clamp(0.0, 1.0));
    }
    let current_bg = if rgb {
        let l = luminance(&planes[0], &planes[1], &planes[2], weights);
        f64::from(np::median32(&l))
    } else {
        f64::from(np::median32(&planes[0]))
    };
    if current_bg > 0.0 && current_bg < 1.0 && (current_bg - target_bg).abs() > 1e-3 {
        let m = (current_bg * (target_bg - 1.0)) / (current_bg * (2.0 * target_bg - 1.0) - target_bg);
        crate::parx::each_mut(&mut planes[..], |p| {
            apply_mtf(p, m);
        });
    }
}

/// `apply_ready_to_use_soft_clip(threshold=0.98, rolloff=2.0)`.
fn soft_clip(planes: &mut [Vec<f32>]) {
    let thresh = 0.98f64;
    let (t32, span, den) = (thresh as f32, (1.0 - thresh) as f32, (1.0 - thresh + 1e-9) as f32);
    for p in planes.iter_mut() {
        crate::parx::each_mut(&mut p[..], |v| {
            if *v > t32 {
                let t = ((*v - t32) / den).clamp(0.0, 1.0);
                let u = 1.0f32 - t;
                *v = t32 + span * (1.0 - u * u);
            }
            *v = v.clamp(0.0, 1.0);
        });
    }
}

/// `process_veralux_v6` on planar single precision data (`planes` is 1 or 3 planes of `w x h`).
pub fn process(planes: &mut Vec<Vec<f32>>, w: usize, h: usize, p: &HmsParams, log_d: f64) {
    let weights = profile_weights(&p.working_space);
    let (color_grip, shadow_convergence, expansion) = p.effective();
    crate::parx::each_task(planes, |plane| np::normalize_input(plane));
    let rgb = planes.len() == 3;
    let n = w * h;
    let refs: Vec<&[f32]> = planes.iter().map(|v| v.as_slice()).collect();
    let anchor = if p.adaptive_anchor { calculate_anchor_adaptive(&refs, weights) } else { calculate_anchor(&refs, n * planes.len()) };
    let anchored: Vec<Vec<f32>> = planes.iter().map(|c| crate::parx::map_collect(&c[..], |v| (*v - anchor).max(0.0))).collect();
    let l_anchored = if rgb { luminance(&anchored[0], &anchored[1], &anchored[2], weights) } else { anchored[0].clone() };
    let hy = Hyper::new(10f64.powf(log_d), p.protect_b);
    let mut l_str: Vec<f64> = crate::parx::map_collect(&l_anchored[..], |v| hy.apply(*v).clamp(0.0, 1.0));
    if !p.ready() && expansion > 0.001 {
        linear_expansion(&mut l_str, w, h, expansion);
        crate::parx::each_mut(&mut l_str[..], |v| {
            *v = v.clamp(0.0, 1.0);
        });
    }
    let mut out: Vec<Vec<f32>> = Vec::with_capacity(planes.len());
    if rgb {
        let eps = 1e-9f32;
        let hybrid = color_grip < 1.0 || shadow_convergence > 0.01;
        for c in 0..3 {
            let ch: Vec<f32> = crate::parx::collect_range(n, |i| {
                let ls = l_str[i];
                let k = ls.powf(p.convergence_power);
                let ratio = anchored[c][i] / (l_anchored[i] + eps);
                let vector = (ls * (f64::from(ratio) * (1.0 - k) + 1.0 * k)) as f32;
                if hybrid {
                    let scalar = (hy.apply(anchored[c][i]) as f32).clamp(0.0, 1.0);
                    let mut grip = color_grip;
                    if shadow_convergence > 0.01 {
                        grip *= ls.powf(shadow_convergence);
                    }
                    let v = f64::from(vector) * grip + f64::from(scalar) * (1.0 - grip);
                    ((v * (1.0 - 0.005) + 0.005).clamp(0.0, 1.0)) as f32
                } else {
                    (vector * (1.0 - 0.005f64) as f32 + 0.005f32).clamp(0.0, 1.0)
                }
            });
            out.push(ch);
        }
    } else {
        out.push(crate::parx::map_collect(&l_str[..], |v| ((v * (1.0 - 0.005) + 0.005).clamp(0.0, 1.0)) as f32));
    }
    if p.ready() {
        adaptive_output_scaling(&mut out, w, h, weights, p.target_bg);
        soft_clip(&mut out);
    }
    *planes = out;
}

/// `VeraLuxCore.solve_log_d`: the bisection of Log D that brings the median to the target.
fn solve_log_d(luma: &[f32], target: f64, b: f64) -> f64 {
    let median_in = f64::from(np::median32(luma));
    if median_in < 1e-9 {
        return 2.0;
    }
    let (mut low, mut high, mut best) = (0.0f64, 7.0f64, 2.0f64);
    for _ in 0..40 {
        let mid = (low + high) / 2.0;
        let test = Hyper::new(10f64.powf(mid), b).apply64(median_in);
        if (test - target).abs() < 0.0001 {
            best = mid;
            break;
        }
        if test < target {
            low = mid;
        } else {
            high = mid;
        }
    }
    best
}

/// `VeraLuxCore.estimate_star_pressure` of the anchored luminance sample.
fn star_pressure(l: &[f32]) -> f64 {
    if l.is_empty() {
        return 0.0;
    }
    let stride = (l.len() / 300_000).max(1);
    let sample: Vec<f32> = np::strided(l, stride).into_iter().filter(|v| *v > 1e-7).collect();
    if sample.len() < 100 {
        return 0.0;
    }
    let p999 = np::percentile32(&sample, 99.9);
    let p9999 = np::percentile32(&sample, 99.99);
    let bright = sample.iter().filter(|v| **v > p999).count() as f64 / sample.len() as f64;
    let p_term = (f64::from(p9999 / (p999 + 1e-9f32)).clamp(1.0, 5.0) - 1.0) / 4.0;
    let f_term = (bright * 200.0).clamp(0.0, 1.0);
    (0.7 * p_term + 0.3 * f_term).clamp(0.0, 1.0)
}

/// `AutoSolverThread.run`: the Log D that puts the sky at the target, lowered while the noise
/// floor of Ready-to-Use would not land on zero.
pub fn auto_log_d(planes: &[Vec<f32>], w: usize, h: usize, p: &HmsParams) -> f64 {
    let weights = profile_weights(&p.working_space);
    let mut norm: Vec<Vec<f32>> = planes.to_vec();
    crate::parx::each_task(&mut norm, |plane| np::normalize_input(plane));
    let step = ((w * h) / 100_000).max(1);
    let sub: Vec<Vec<f32>> = norm.iter().map(|c| np::strided(c, step)).collect();
    let refs: Vec<&[f32]> = sub.iter().map(|v| v.as_slice()).collect();
    let size = sub.iter().map(Vec::len).sum();
    let anchor = if p.adaptive_anchor { calculate_anchor_adaptive(&refs, weights) } else { calculate_anchor(&refs, size) };
    let anchored: Vec<Vec<f32>> = sub.iter().map(|c| c.iter().map(|v| (*v - anchor).max(0.0)).collect()).collect();
    let l = if anchored.len() == 3 { luminance(&anchored[0], &anchored[1], &anchored[2], weights) } else { anchored[0].clone() };
    let pressure = star_pressure(&l);
    let valid: Vec<f32> = l.into_iter().filter(|v| *v > 1e-7).collect();
    if valid.is_empty() {
        return 2.0;
    }
    let mut target = p.target_bg;
    let mut best = 2.0;
    for _ in 0..15 {
        best = solve_log_d(&valid, target, p.protect_b);
        if pressure > 0.6 {
            target *= 1.0 - 0.15 * pressure;
        }
        if !p.ready() {
            break;
        }
        let hy = Hyper::new(10f64.powf(best), p.protect_b);
        let stretched: Vec<f64> = valid.iter().map(|v| hy.apply(*v)).collect();
        let med = np::median64(&stretched);
        let std = np::std64(&stretched);
        let min_v = stretched.iter().copied().fold(f64::INFINITY, f64::min);
        let candidate = med - 2.7 * std;
        let floor = if candidate > min_v { candidate } else { min_v };
        if floor <= 0.001 {
            break;
        }
        target -= 0.015;
        if target < 0.05 {
            break;
        }
    }
    best
}

/// The planes `process` works on: the three colour planes, or the first plane of a mono image.
pub(crate) fn planes_of(img: &Image) -> Vec<Vec<f32>> {
    let n = img.width() * img.height();
    let used = if img.channels() >= 3 { 3 } else { 1 };
    crate::parx::task_range(used, |k| img.data()[k * n..(k + 1) * n].to_vec())
}

/// Write `planes` back into `img`.
pub(crate) fn store_planes(img: &mut Image, planes: &[Vec<f32>]) {
    let n = img.width() * img.height();
    let data = img.data_mut();
    for (k, plane) in planes.iter().enumerate() {
        crate::parx::each_mut_zip(&mut data[k * n..(k + 1) * n], plane, |to, v| *to = *v);
    }
}

/// The stretch of a whole image; returns the Log D it used.
pub fn execute_hms_on_image(img: &mut Image, p: &HmsParams) -> Result<f64> {
    let (w, h) = (img.width(), img.height());
    let mut planes = planes_of(img);
    let log_d = if p.auto_log_d { auto_log_d(&planes, w, h, p) } else { p.log_d };
    process(&mut planes, w, h, p, log_d);
    store_planes(img, &planes);
    Ok(log_d)
}

pub(crate) fn exec_hms(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: HmsParams = de(p)?;
    let img = e.image_mut()?;
    let log_d = execute_hms_on_image(img, &params)?;
    let mode = if params.ready() { "Ready-to-Use" } else { "Scientific" };
    let mut messages = Vec::new();
    if params.auto_log_d {
        messages.push(format!("VeraLux Solver: Optimal Log D={log_d:.2} [{}]", params.working_space));
    }
    messages.push(format!("VeraLux HyperMetric Stretch: {mode} mode applied [{}]", params.working_space));
    Ok(Outcome { messages, ..Outcome::default() })
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_hms",
        aliases: &["hms", "hypermetric"],
        usage: "veralux_hms [-log_d=2.0] [-b=6.0] [-conv=3.5] [-space=Rec.709] [-mode=ready_to_use|scientific] [-target_bg=0.20] [-unified=0] [-grip=1.0] [-shadow=0.0] [-expansion=0.0] [-adaptive_anchor] [-auto]",
        summary: "VeraLux HyperMetric Stretch: precision linear-to-nonlinear photometric stretching engine",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_hms,
        exec: |e, p| crate::commands::border::without(e, p, exec_hms),
        params: &[],
    }
}
