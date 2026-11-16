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
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use astrot_stats::platform;

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn nth(v: &mut [f32], k: usize) -> f32 {
    let (_, x, _) = v.select_nth_unstable_by(k, |a, b| crate::parx::cmp_nan_last(a, b));
    *x
}

/// `ChannelOps::NBNParams`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NbnParams {
    /// 0 = SHO, 1 = HSO, 2 = HOS, 3 = HOO.
    pub scenario: i32,
    /// 0 = linear, 1 = non-linear.
    pub mode: i32,
    /// 0 = off, 1 = original, 2 = Ha, 3 = SII (OIII for HOO), 4 = OIII.
    pub lightness: i32,
    pub blackpoint: f32,
    pub hlrecover: f32,
    pub hlreduct: f32,
    pub brightness: f32,
    /// HOO: 0 = Screen, 1 = Add, 2 = Linear Dodge, 3 = Normal.
    pub blendmode: i32,
    pub hablend: f32,
    pub oiiiboost: f32,
    pub siiboost: f32,
    pub oiiiboost2: f32,
    pub scnr: bool,
}

impl Default for NbnParams {
    fn default() -> Self {
        NbnParams {
            scenario: 0,
            mode: 1,
            lightness: 0,
            blackpoint: 0.25,
            hlrecover: 1.0,
            hlreduct: 1.0,
            brightness: 1.0,
            blendmode: 0,
            hablend: 0.6,
            oiiiboost: 1.0,
            siiboost: 1.0,
            oiiiboost2: 1.0,
            scnr: true,
        }
    }
}

/// `ChannelOps::normalizeChannel`: black point `M = min + bp (median - min)`; non-linear mode
/// maps `(x - M) / (1 - M)` into [0, 1], linear mode subtracts M and divides by the maximum.
pub fn normalize_channel(ch: &mut [f32], blackpoint: f32, mode: i32) {
    let n = ch.len();
    if n == 0 {
        return;
    }
    let mut sorted = ch.to_vec();
    let med = nth(&mut sorted, n / 2);
    let mut mn = ch[0];
    for &v in ch.iter() {
        if v < mn {
            mn = v;
        }
    }
    let m = mn + blackpoint * (med - mn);
    if mode == 1 {
        let mut denom = 1.0 - m;
        if denom < 1e-9 {
            denom = 1e-9;
        }
        crate::parx::each_mut(&mut (ch)[..], |v| {
            *v = clamp01((*v - m) / denom);
        });
    } else {
        crate::parx::each_mut(&mut (ch)[..], |v| {
            let d = *v - m;
            *v = if 0.0 < d { d } else { 0.0 };
        });
        let mut mx = ch[0];
        for &v in ch.iter() {
            if mx < v {
                mx = v;
            }
        }
        if mx > 1e-9 {
            crate::parx::each_mut(&mut (ch)[..], |v| {
                *v /= mx;
            });
        }
    }
}

/// `ChannelOps::applySCNR`: `g = min(g, (r + b) / 2)`.
pub fn scnr_average_neutral(r: &[f32], g: &mut [f32], b: &[f32]) {
    for i in 0..g.len() {
        let neutral = (r[i] + b[i]) * 0.5;
        // std::min(g, neutral) = neutral < g ? neutral : g
        if neutral < g[i] {
            g[i] = neutral;
        }
    }
}

#[inline]
fn rec709(r: f32, g: f32, b: f32) -> f32 {
    0.2126f32 * r + 0.7152f32 * g + 0.0722f32 * b
}

/// `ChannelOps::normalizeNarrowband`: normalised channels mapped to RGB (SHO, HSO, HOS or
/// HOO). Empty slices stand for missing channels.
pub fn normalize_narrowband(ha_in: &[f32], oiii_in: &[f32], sii_in: &[f32], n: usize, p: &NbnParams) -> [Vec<f32>; 3] {
    let mut ha = ha_in.to_vec();
    let mut oiii = oiii_in.to_vec();
    let mut sii = sii_in.to_vec();
    let is_hoo = p.scenario == 3;
    for ch in [&mut ha, &mut oiii, &mut sii] {
        if !ch.is_empty() {
            normalize_channel(ch, p.blackpoint, p.mode);
        }
    }
    let scale = |ch: &mut Vec<f32>, f: f32| {
        crate::parx::each_mut(&mut (ch)[..], |v| {
            *v = clamp01(*v * f);
        });
    };
    if is_hoo {
        if !oiii.is_empty() && (p.oiiiboost - 1.0).abs() > 1e-6 {
            scale(&mut oiii, p.oiiiboost);
        }
    } else {
        if !sii.is_empty() && (p.siiboost - 1.0).abs() > 1e-6 {
            scale(&mut sii, p.siiboost);
        }
        if !oiii.is_empty() && (p.oiiiboost2 - 1.0).abs() > 1e-6 {
            scale(&mut oiii, p.oiiiboost2);
        }
    }
    if (p.hlrecover - 1.0).abs() > 1e-6 {
        for ch in [&mut ha, &mut oiii, &mut sii] {
            crate::parx::each_mut(&mut (ch)[..], |v| {
                if *v > 0.5 {
                    let excess = *v - 0.5;
                    *v = clamp01(0.5 + excess * p.hlrecover);
                }
            });
        }
    }
    if (p.hlreduct - 1.0).abs() > 1e-6 {
        for ch in [&mut ha, &mut oiii, &mut sii] {
            scale(ch, p.hlreduct);
        }
    }
    if (p.brightness - 1.0).abs() > 1e-6 {
        for ch in [&mut ha, &mut oiii, &mut sii] {
            scale(ch, p.brightness);
        }
    }
    let mut r = vec![0.0f32; n];
    let mut g = vec![0.0f32; n];
    let mut b = vec![0.0f32; n];
    let at = |c: &Vec<f32>, i: usize| if c.is_empty() { 0.0 } else { c[i] };
    crate::parx::each_mut_enum3(&mut r[..n], &mut g[..n], &mut b[..n], |i, r_at, g_at, b_at| {
        let ha_v = at(&ha, i);
        let o_v = at(&oiii, i);
        if is_hoo {
            let hab = p.hablend;
            (*r_at) = ha_v;
            let gv = match p.blendmode {
                0 => 1.0 - (1.0 - o_v) * (1.0 - ha_v * hab),
                1 | 2 => clamp01(o_v + ha_v * hab),
                _ => hab * ha_v + (1.0 - hab) * o_v,
            };
            (*g_at) = clamp01(gv);
            (*b_at) = clamp01(o_v);
        } else {
            let s_v = at(&sii, i);
            let (rv, gv, bv) = match p.scenario {
                0 => (s_v, ha_v, o_v),
                1 => (ha_v, s_v, o_v),
                _ => (ha_v, o_v, s_v),
            };
            (*r_at) = clamp01(rv);
            (*g_at) = clamp01(gv);
            (*b_at) = clamp01(bv);
        }
    });
    if p.mode == 1 && p.lightness > 0 {
        let lum_src: Option<&Vec<f32>> = match p.lightness {
            2 => Some(&ha),
            3 => Some(if is_hoo { &oiii } else { &sii }),
            4 => Some(&oiii),
            _ => None,
        };
        if p.lightness == 1 || lum_src.is_some_and(|v| !v.is_empty()) {
            crate::parx::each_mut_enum3(&mut r[..n], &mut g[..n], &mut b[..n], |i, r_at, g_at, b_at| {
                let orig_l = if p.lightness == 1 { rec709(*r_at, *g_at, *b_at) } else { lum_src.map_or(0.0, |v| v[i]) };
                let cur_l = rec709(*r_at, *g_at, *b_at);
                if cur_l > 1e-9 {
                    let ratio = orig_l / cur_l;
                    (*r_at) = clamp01((*r_at) * ratio);
                    (*g_at) = clamp01((*g_at) * ratio);
                    (*b_at) = clamp01((*b_at) * ratio);
                }
            });
        }
    }
    if p.scnr && !is_hoo {
        scnr_average_neutral(&r, &mut g, &b);
    }
    [r, g, b]
}

/// `ChannelOps::NBStarsParams`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NbStarsParams {
    pub ratio: f32,
    pub star_stretch: bool,
    pub stretch_factor: f32,
    pub saturation: f32,
    pub apply_scnr: bool,
}

impl Default for NbStarsParams {
    fn default() -> Self {
        NbStarsParams { ratio: 0.30, star_stretch: true, stretch_factor: 5.0, saturation: 1.0, apply_scnr: true }
    }
}

/// `ChannelOps::adjustSaturation`: chroma around Rec.709 luma scaled by `factor`.
pub fn adjust_saturation(r: &mut [f32], g: &mut [f32], b: &mut [f32], factor: f32) {
    if (factor - 1.0).abs() < 1e-6 {
        return;
    }
    for i in 0..r.len() {
        let (rr, gg, bb) = (r[i], g[i], b[i]);
        let lum = rec709(rr, gg, bb);
        r[i] = clamp01(lum + factor * (rr - lum));
        g[i] = clamp01(lum + factor * (gg - lum));
        b[i] = clamp01(lum + factor * (bb - lum));
    }
}

/// `ChannelOps::combineNBtoRGBStars`. `osc` holds 0, 1 or 3 planes; without OSC data Ha and
/// OIII are required (SII falls back to Ha).
pub fn combine_nb_to_rgb_stars(ha: &[f32], oiii: &[f32], sii: &[f32], osc: &[&[f32]], n: usize, p: &NbStarsParams) -> [Vec<f32>; 3] {
    let mut r = vec![0.0f32; n];
    let mut g = vec![0.0f32; n];
    let mut b = vec![0.0f32; n];
    let ratio = p.ratio;
    if !osc.is_empty() {
        crate::parx::each_mut_enum3(&mut r[..n], &mut g[..n], &mut b[..n], |i, r_at, g_at, b_at| {
            let (osc_r, osc_g, osc_b) = if osc.len() >= 3 { (osc[0][i], osc[1][i], osc[2][i]) } else { (osc[0][i], osc[0][i], osc[0][i]) };
            let ha_v = if ha.is_empty() { osc_r } else { ha[i] };
            let o_v = if oiii.is_empty() { osc_b } else { oiii[i] };
            let s_v = if sii.is_empty() { osc_r } else { sii[i] };
            (*r_at) = clamp01(0.5 * osc_r + 0.5 * s_v);
            (*g_at) = clamp01(ratio * ha_v + (1.0 - ratio) * osc_g);
            (*b_at) = o_v;
        });
    } else {
        let s_ref = if sii.is_empty() { ha } else { sii };
        crate::parx::each_mut_enum3(&mut r[..n], &mut g[..n], &mut b[..n], |i, r_at, g_at, b_at| {
            let (ha_v, o_v, s_v) = (ha[i], oiii[i], s_ref[i]);
            (*r_at) = clamp01(0.5 * ha_v + 0.5 * s_v);
            (*g_at) = clamp01(ratio * ha_v + (1.0 - ratio) * o_v);
            (*b_at) = o_v;
        });
    }
    if p.star_stretch {
        let t = platform::powf(3.0, p.stretch_factor);
        let tm1 = t - 1.0;
        for plane in [&mut r, &mut g, &mut b] {
            crate::parx::each_mut(&mut (plane)[..], |x| {
                *x = clamp01((t * *x) / (tm1 * *x + 1.0));
            });
        }
    }
    if p.apply_scnr {
        scnr_average_neutral(&r, &mut g, &b);
    }
    adjust_saturation(&mut r, &mut g, &mut b, p.saturation);
    [r, g, b]
}

/// `JSContinuumSubtractionProcess::executeOn`: `x - continuum x factor[c]`, clamped to
/// [0, 1]; a mono continuum is used for every channel, a mono target uses `factors[0]`. The
/// continuum is read at the target's interleaved index, so a mono target with an RGB
/// continuum reads `cont[i % 3][i / 3]` as TStar does.
pub fn continuum_subtract_simple(planes: &mut [&mut [f32]], cont: &[&[f32]], factors: [f32; 3]) {
    let c = planes.len();
    crate::parx::each_mut_enum(&mut (planes)[..], |ci, p| {
        let factor = if c == 3 { factors[ci] } else { factors[0] };
        crate::parx::each_mut_enum(&mut (p)[..], |px, v| {
            let cv = if cont.len() == 3 {
                let i = px * c + ci;
                cont[i % 3][i / 3]
            } else {
                cont[0][px]
            };
            *v = clamp01(*v - cv * factor);
        });
    });
}
