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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// `StarStretchRunner::run`: rational stretch `3^a x / ((3^a - 1) x + 1)` in double on
/// clamped data, mean-based colour boost, `g = min(g, (r + b) / 2)` SCNR.
pub fn star_stretch(planes: &mut [&mut [f32]], amount: f32, color_boost: f32, scnr: bool) {
    let c = planes.len();
    if amount > 0.0 && amount.abs() >= 1e-5 {
        let factor = 3.0f64.powf(amount as f64);
        let denom_factor = factor - 1.0;
        crate::parx::each_mut(&mut (planes)[..], |p| {
            crate::parx::each_mut(&mut (p)[..], |v| {
                let x = clamp01(*v) as f64;
                let val = (factor * x) / (denom_factor * x + 1.0);
                *v = 0.0f64.max(1.0f64.min(val)) as f32;
            });
        });
    }
    if c == 3 && (color_boost - 1.0).abs() > 1e-4 {
        let (rp, rest) = planes.split_at_mut(1);
        let (gp, bp) = rest.split_at_mut(1);
        let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *bp[0]);
        for i in 0..rp.len() {
            let (r, g, b) = (rp[i], gp[i], bp[i]);
            let mean = (r + g + b) / 3.0;
            rp[i] = clamp01(mean + (r - mean) * color_boost);
            gp[i] = clamp01(mean + (g - mean) * color_boost);
            bp[i] = clamp01(mean + (b - mean) * color_boost);
        }
    }
    if c == 3 && scnr {
        let (rp, rest) = planes.split_at_mut(1);
        let (gp, bp) = rest.split_at_mut(1);
        let (rp, gp, bp) = (&*rp[0], &mut *gp[0], &*bp[0]);
        crate::parx::each_mut_enum(&mut gp[..rp.len()], |i, gp_at| {
            let limit = 0.5 * (rp[i] + bp[i]);
            if (*gp_at) > limit {
                (*gp_at) = limit;
            }
        });
    }
}

/// `ImageBlendingParams::BlendMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendMode {
    Normal = 0,
    Multiply,
    Screen,
    Overlay,
    Add,
    Subtract,
    Difference,
    SoftLight,
    HardLight,
}

impl BlendMode {
    pub const NAMES: [&'static str; 9] =
        ["normal", "multiply", "screen", "overlay", "add", "subtract", "difference", "softlight", "hardlight"];

    pub fn from_index(i: i64) -> Self {
        use BlendMode::*;
        [Normal, Multiply, Screen, Overlay, Add, Subtract, Difference, SoftLight, HardLight][i.clamp(0, 8) as usize]
    }

    pub fn parse(s: &str) -> Option<Self> {
        let l = s.to_ascii_lowercase();
        Self::NAMES.iter().position(|n| *n == l).map(|i| Self::from_index(i as i64)).or_else(|| l.parse::<i64>().ok().map(Self::from_index))
    }
}

/// `ImageBlendingRunner::blendPixel`.
pub fn blend_pixel(b: f32, t: f32, mode: BlendMode) -> f32 {
    match mode {
        BlendMode::Normal => t,
        BlendMode::Multiply => b * t,
        BlendMode::Screen => 1.0 - (1.0 - b) * (1.0 - t),
        BlendMode::Overlay | BlendMode::HardLight => {
            let x = if mode == BlendMode::Overlay { b } else { t };
            if x < 0.5 { 2.0 * b * t } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - t) }
        }
        BlendMode::Add => {
            let s = b + t;
            if s < 1.0 { s } else { 1.0 }
        }
        BlendMode::Subtract => {
            let d = b - t;
            if 0.0 < d { d } else { 0.0 }
        }
        BlendMode::Difference => (b - t).abs(),
        BlendMode::SoftLight => (1.0 - 2.0 * t) * b * b + 2.0 * t * b,
    }
}

/// `ImageBlendingParams`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlendParams {
    pub mode: BlendMode,
    pub opacity: f32,
    pub low: f32,
    pub high: f32,
    pub feather: f32,
    /// 0 = R, 1 = G, 2 = B, 3 = all (mono top into colour base).
    pub target_channel: i32,
}

/// `ImageBlendingRunner::run`: the result has the larger channel count of the two inputs.
pub fn image_blend(base: &[&[f32]], top: &[&[f32]], n: usize, p: &BlendParams) -> Vec<Vec<f32>> {
    let (bc, tc) = (base.len(), top.len());
    let out_c = bc.max(tc);
    let mut out = vec![vec![0.0f32; n]; out_c];
    for i in 0..n {
        let top_i = if tc == 3 { (top[0][i] + top[1][i] + top[2][i]) / 3.0 } else { top[0][i] };
        let mut mask = 1.0f32;
        if p.feather > 1e-6 {
            let low_m = clamp01((top_i - (p.low - p.feather)) / p.feather);
            let high_m = clamp01(((p.high + p.feather) - top_i) / p.feather);
            mask = low_m * high_m;
        } else if top_i < p.low || top_i > p.high {
            mask = 0.0;
        }
        let alpha = mask * p.opacity;
        crate::parx::each_mut_enum(&mut (out)[..], |ch, o| {
            let b_val = if bc == 3 { base[ch][i] } else { base[0][i] };
            let t_val = if tc == 3 { top[ch][i] } else { top[0][i] };
            let apply = !(bc == 3 && tc == 1 && p.target_channel != 3 && p.target_channel != ch as i32);
            o[i] = if apply {
                let blended = blend_pixel(b_val, t_val, p.mode);
                clamp01(b_val * (1.0 - alpha) + blended * alpha)
            } else {
                b_val
            };
        });
    }
    out
}
