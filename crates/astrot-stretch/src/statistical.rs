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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};

/// TStar `ImageBuffer::StretchParams` with identical defaults.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatStretchParams {
    pub target_median: f32,
    pub linked: bool,
    pub normalize: bool,
    pub apply_curves: bool,
    pub curves_boost: f32,
    pub blackpoint_sigma: f32,
    pub no_black_clip: bool,
    pub hdr_compress: bool,
    pub hdr_amount: f32,
    pub hdr_knee: f32,
    pub luma_only: bool,
    /// 0 = Rec.709, 1 = Rec.601, 2 = Rec.2020.
    pub luma_mode: u8,
    pub high_range: bool,
    pub hr_pedestal: f32,
    pub hr_soft_ceil_pct: f32,
    pub hr_hard_ceil_pct: f32,
    pub hr_softclip_threshold: f32,
}

impl Default for StatStretchParams {
    fn default() -> Self {
        Self {
            target_median: 0.25,
            linked: true,
            normalize: false,
            apply_curves: false,
            curves_boost: 0.0,
            blackpoint_sigma: 5.0,
            no_black_clip: false,
            hdr_compress: false,
            hdr_amount: 0.0,
            hdr_knee: 0.75,
            luma_only: false,
            luma_mode: 0,
            high_range: false,
            hr_pedestal: 0.001,
            hr_soft_ceil_pct: 99.0,
            hr_hard_ceil_pct: 99.99,
            hr_softclip_threshold: 0.98,
        }
    }
}

/// Black point / median statistics of one channel (TStar `ChannelStats`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChannelStats {
    pub median: f32,
    pub blackpoint: f32,
    pub denominator: f32,
    pub min_value: f32,
    pub noise: f32,
}

fn nth(v: &mut [f32], k: usize) -> f32 {
    let (_, x, _) = v.select_nth_unstable_by(k, f32::total_cmp);
    *x
}

/// TStar `robustSigmaLowerHalf` on an interleaved buffer.
pub fn robust_sigma_lower_half(data: &[f32], stride: usize, offset: usize, channels: usize, max_samples: usize) -> f32 {
    let limit = data.len();
    let total_stride = (stride * channels).max(1);
    let est = limit / total_stride + 1;
    let actual = if est > max_samples { (limit / max_samples.max(1)).max(total_stride) } else { total_stride };
    let mut sample: Vec<f32> = data.iter().skip(offset).step_by(actual).copied().collect();
    if sample.len() < 16 {
        return 0.0;
    }
    let mid = sample.len() / 2;
    let median = nth(&mut sample, mid);
    let mut lower: Vec<f32> = sample.iter().copied().filter(|&v| v <= median).collect();
    let mad = if lower.len() < 16 {
        crate::parx::each_mut(&mut sample[..], |v| {
            *v = (*v - median).abs();
        });
        let k = sample.len() / 2;
        nth(&mut sample, k)
    } else {
        let lo_mid = lower.len() / 2;
        let med_lower = nth(&mut lower, lo_mid);
        crate::parx::each_mut(&mut lower[..], |v| {
            *v = (*v - med_lower).abs();
        });
        nth(&mut lower, lo_mid)
    };
    1.4826 * mad
}

/// TStar `StatisticalStretch::computeStats` on an interleaved buffer.
pub fn compute_stats(data: &[f32], stride: usize, offset: usize, channels: usize, sigma: f32, no_black_clip: bool) -> ChannelStats {
    let mut st = ChannelStats { median: 0.5, blackpoint: 0.0, denominator: 1.0, min_value: 0.0, noise: 0.0 };
    let total_stride = (stride * channels).max(1);
    let mut min_val = 1e30f32;
    let mut sample: Vec<f32> = Vec::with_capacity(data.len() / total_stride + 100);
    for &v in data.iter().skip(offset).step_by(total_stride) {
        sample.push(v);
        if v < min_val {
            min_val = v;
        }
    }
    if sample.is_empty() {
        return st;
    }
    let mid = sample.len() / 2;
    st.median = nth(&mut sample, mid);
    st.min_value = min_val;
    if no_black_clip {
        st.blackpoint = min_val;
    } else {
        let noise = robust_sigma_lower_half(data, stride, offset, channels, 400_000);
        st.noise = noise;
        st.blackpoint = (st.median - sigma * noise).max(min_val).min(0.99);
    }
    st.denominator = (1.0 - st.blackpoint).max(1e-12);
    st
}

/// TStar `stretchFormula`.
#[inline]
pub fn stretch_formula(x: f32, med_rescaled: f32, target: f32) -> f32 {
    let x = x.max(0.0);
    let mr = med_rescaled.clamp(1e-6, 1.0 - 1e-6);
    let num = (mr - 1.0) * target * x;
    let den = mr * (target + x - 1.0) - target * x;
    if den.abs() < 1e-6 {
        return x.clamp(0.0, 1.0);
    }
    let r = num / den;
    if !r.is_finite() {
        return x.clamp(0.0, 1.0);
    }
    r.clamp(0.0, 1.0)
}

fn luma_weights(mode: u8) -> [f32; 3] {
    match mode {
        1 => astrot_core::LUMA_REC601,
        2 => astrot_core::LUMA_REC2020,
        _ => astrot_core::LUMA_REC709,
    }
}

fn mtf_tstar(x: f32, m: f32) -> f32 {
    let t1 = (m - 1.0) * x;
    let t2 = (2.0 * m - 1.0) * x - m;
    if t2.abs() < 1e-12 { 0.0 } else { t1 / t2 }
}

fn mtf_parameter(current: f32, target: f32) -> f32 {
    let cb = current.clamp(1e-6, 1.0 - 1e-6);
    let tb = target.clamp(1e-6, 1.0 - 1e-6);
    let mut den = cb * (2.0 * tb - 1.0) - tb;
    if den.abs() < 1e-12 {
        den = 1e-12;
    }
    ((cb * (tb - 1.0)) / den).clamp(1e-6, 1.0 - 1e-6)
}

fn hermite(t: f32, m1: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    (h10 + h01 + h11 * m1).clamp(0.0, 1.0)
}

/// TStar `hdrCompressHighlights`.
pub fn hdr_compress_highlights(data: &mut [f32], amount: f32, knee: f32) {
    if amount <= 0.0 {
        return;
    }
    let a = amount.clamp(0.0, 1.0);
    let k = knee.clamp(0.0, 0.99);
    let m1 = (1.0 + 4.0 * a).clamp(1.0, 5.0);
    crate::parx::each_mut(&mut (data)[..], |v| {
        if *v > k {
            let t = ((*v - k) / (1.0 - k)).clamp(0.0, 1.0);
            *v = k + (1.0 - k) * hermite(t, m1);
        }
        *v = v.clamp(0.0, 1.0);
    });
}

/// TStar `hdrCompressColorLuminance` (interleaved RGB).
pub fn hdr_compress_color_luminance(data: &mut [f32], amount: f32, knee: f32, luma_mode: u8) {
    if amount <= 0.0 {
        return;
    }
    let w = luma_weights(luma_mode);
    let m1 = 1.0 + 4.0 * amount.clamp(0.0, 1.0);
    crate::parx::chunks_exact_mut(&mut (data)[..], 3, |px| {
        let l = w[0] * px[0] + w[1] * px[1] + w[2] * px[2];
        if l > knee && l > 1e-10 {
            let t = ((l - knee) / (1.0 - knee)).clamp(0.0, 1.0);
            let lc = knee + (1.0 - knee) * hermite(t, m1);
            let s = lc / l;
            crate::parx::each_mut(&mut (px)[..], |v| {
                *v = (*v * s).clamp(0.0, 1.0);
            });
        }
    });
}

/// TStar `applyCurvesAdjustment`.
pub fn apply_curves(data: &mut [f32], target: f32, boost: f32) {
    if boost <= 0.0 {
        return;
    }
    let tm = target.clamp(0.01, 0.99);
    let cb = boost.clamp(0.0, 1.0);
    let p3x = 0.25 * (1.0 - tm) + tm;
    let p4x = 0.75 * (1.0 - tm) + tm;
    let p3y = p3x.powf(1.0 - cb);
    let p4y = p4x.powf(1.0 - cb).powf(1.0 - cb);
    let cx = [0.0, 0.5 * tm, tm, p3x, p4x, 1.0];
    let cy = [0.0, 0.5 * tm, tm, p3y, p4y, 1.0];
    for v in data.iter_mut() {
        let x = v.clamp(0.0, 1.0);
        for j in 0..cx.len() - 1 {
            if x >= cx[j] && x <= cx[j + 1] {
                let t = (x - cx[j]) / (cx[j + 1] - cx[j] + 1e-12);
                *v = cy[j] + t * (cy[j + 1] - cy[j]);
                break;
            }
        }
        *v = v.clamp(0.0, 1.0);
    }
}

/// TStar `highRangeRescale` (interleaved).
#[allow(clippy::too_many_arguments)]
pub fn high_range_rescale(
    data: &mut [f32],
    pixels: usize,
    channels: usize,
    target: f32,
    pedestal: f32,
    soft_pct: f32,
    hard_pct: f32,
    floor_sigma: f32,
    softclip: f32,
) {
    if pixels == 0 {
        return;
    }
    let lum: Vec<f32> = if channels == 1 {
        data[..pixels].to_vec()
    } else {
        let w = luma_weights(0);

        crate::parx::collect_range(pixels, |i| w[0] * data[i * channels] + w[1] * data[i * channels + 1] + w[2] * data[i * channels + 2])
    };
    let mut s = lum.clone();
    let mid = s.len() / 2;
    let median = nth(&mut s, mid);
    let noise = robust_sigma_lower_half(&lum, 1, 0, 1, 400_000);
    let min_val = lum.iter().copied().fold(f32::INFINITY, f32::min);
    let floor = (median - floor_sigma * noise).max(min_val);
    let stride = (lum.len() / 500_000).max(1);
    let mut perc: Vec<f32> = lum.iter().step_by(stride).copied().collect();
    crate::parx::sort_total(&mut perc[..]);
    let idx = |p: f32| ((p / 100.0 * perc.len() as f32) as usize).min(perc.len() - 1);
    let mut soft = perc[idx(soft_pct)];
    let mut hard = perc[idx(hard_pct)];
    if soft <= floor {
        soft = floor + 1e-6;
    }
    if hard <= soft {
        hard = soft + 1e-6;
    }
    let ped = pedestal.clamp(0.0, 0.05);
    let sc = (0.98 - ped) / (soft - floor + 1e-12);
    let ss = (1.0 - ped) / (hard - floor + 1e-12);
    let k = sc.min(ss);
    crate::parx::each_mut(&mut (data)[..], |v| {
        *v = ((*v - floor) * k + ped).clamp(0.0, 1.0);
    });
    if target > 0.0 && target < 1.0 {
        let mut after: Vec<f32> = data.iter().step_by((stride * channels).max(1)).copied().collect();
        if !after.is_empty() {
            let am = after.len() / 2;
            let cur = nth(&mut after, am);
            if cur > 0.0 && cur < 1.0 && (cur - target).abs() > 1e-3 {
                let m = mtf_parameter(cur, target);
                crate::parx::each_mut(&mut (data)[..], |v| {
                    *v = mtf_tstar(*v, m).clamp(0.0, 1.0);
                });
            }
        }
    }
    hdr_compress_highlights(data, 1.0, softclip);
}

/// Apply TStar statistical stretch in place.
pub fn apply(img: &mut Image, p: &StatStretchParams) -> Result<()> {
    if !(p.target_median > 0.0 && p.target_median < 1.0) {
        return Err(Error::param("target_median", "must be in (0, 1)"));
    }
    if !(p.blackpoint_sigma.is_finite() && p.blackpoint_sigma >= 0.0) {
        return Err(Error::param("blackpoint_sigma", "must be >= 0"));
    }
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let pixels = w * h;
    let mut data = img.to_interleaved();
    if p.luma_only && ch == 3 {
        luma_only(&mut data, pixels, p);
    } else {
        let stride = pixels / 100_000 + 1;
        let stats: Vec<ChannelStats> = if p.linked {
            vec![compute_stats(&data, stride, 0, 1, p.blackpoint_sigma, p.no_black_clip)]
        } else {
            crate::parx::collect_range(ch, |c| compute_stats(&data, stride, c, ch, p.blackpoint_sigma, p.no_black_clip))
        };
        let med_rescaled: Vec<f32> =
            crate::parx::map_collect(&stats[..], |s| ((s.median - s.blackpoint) / s.denominator).clamp(1e-6, 1.0 - 1e-6));
        crate::parx::each_mut_enum(&mut (data)[..], |i, v| {
            let si = if p.linked { 0 } else { i % ch };
            let s = stats[si];
            let rescaled = ((*v - s.blackpoint) / s.denominator).max(0.0);
            *v = stretch_formula(rescaled, med_rescaled[si], p.target_median).clamp(0.0, 1.0);
        });
        if p.apply_curves && p.curves_boost > 0.0 {
            apply_curves(&mut data, p.target_median, p.curves_boost);
        }
        if p.hdr_compress && p.hdr_amount > 0.0 {
            if ch == 3 {
                hdr_compress_color_luminance(&mut data, p.hdr_amount, p.hdr_knee, p.luma_mode);
            } else {
                hdr_compress_highlights(&mut data, p.hdr_amount, p.hdr_knee);
            }
        }
        if p.normalize {
            normalize(&mut data);
        }
        if p.high_range {
            high_range_rescale(
                &mut data,
                pixels,
                ch,
                p.target_median,
                p.hr_pedestal,
                p.hr_soft_ceil_pct,
                p.hr_hard_ceil_pct,
                p.blackpoint_sigma,
                p.hr_softclip_threshold,
            );
        }
    }
    let out = Image::from_interleaved(w, h, ch, &data)?;
    img.replace_data(w, h, ch, out.into_data())
}

fn normalize(data: &mut [f32]) {
    let mx = data.iter().copied().fold(0.0f32, f32::max);
    if mx > 1e-9 {
        crate::parx::each_mut(&mut (data)[..], |v| {
            *v /= mx;
        });
    }
}

fn luma_only(data: &mut [f32], pixels: usize, p: &StatStretchParams) {
    let w = luma_weights(p.luma_mode);
    let lum: Vec<f32> = crate::parx::collect_range(pixels, |i| w[0] * data[i * 3] + w[1] * data[i * 3 + 1] + w[2] * data[i * 3 + 2]);
    let stride = pixels / 100_000 + 1;
    let st = compute_stats(&lum, stride, 0, 1, p.blackpoint_sigma, p.no_black_clip);
    let mr = (st.median - st.blackpoint) / st.denominator;
    let mut stretched: Vec<f32> = lum
        .iter()
        .map(|&v| stretch_formula(((v - st.blackpoint) / st.denominator).max(0.0), mr, p.target_median).clamp(0.0, 1.0))
        .collect();
    if p.apply_curves && p.curves_boost > 0.0 {
        apply_curves(&mut stretched, p.target_median, p.curves_boost);
    }
    if p.hdr_compress && p.hdr_amount > 0.0 {
        hdr_compress_highlights(&mut stretched, p.hdr_amount, p.hdr_knee);
    }
    for i in 0..pixels {
        let (old, new) = (lum[i], stretched[i]);
        let px = &mut data[i * 3..i * 3 + 3];
        if old > 1e-10 {
            let s = new / old;
            crate::parx::each_mut(&mut (px)[..], |v| {
                *v = (*v * s).clamp(0.0, 1.0);
            });
        } else {
            px.fill(new);
        }
    }
    if p.high_range {
        high_range_rescale(
            data,
            pixels,
            3,
            p.target_median,
            p.hr_pedestal,
            p.hr_soft_ceil_pct,
            p.hr_hard_ceil_pct,
            p.blackpoint_sigma,
            p.hr_softclip_threshold,
        );
    }
    if p.normalize {
        normalize(data);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn noisy(w: usize, h: usize, c: usize) -> Image {
        let mut seed = 5u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 40) as f32) / ((1u64 << 24) as f32)
        };
        let data = (0..w * h * c).map(|_| 0.02 + 0.003 * ((0..12).map(|_| next()).sum::<f32>() - 6.0)).collect();
        Image::from_planar(w, h, c, data).unwrap()
    }

    #[test]
    fn median_lands_near_target() {
        for linked in [true, false] {
            let mut img = noisy(300, 200, 3);
            apply(&mut img, &StatStretchParams { linked, ..Default::default() }).unwrap();
            let med = astrot_stats::median(img.plane(1).unwrap()).unwrap();
            assert!((med - 0.25).abs() < 0.03, "linked={linked} median={med}");
            assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }

    #[test]
    fn options_run_and_stay_in_range() {
        let p = StatStretchParams {
            apply_curves: true,
            curves_boost: 0.5,
            hdr_compress: true,
            hdr_amount: 0.5,
            normalize: true,
            high_range: true,
            ..Default::default()
        };
        for c in [1, 3] {
            let mut img = noisy(120, 80, c);
            apply(&mut img, &p).unwrap();
            assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
            let mut img = noisy(120, 80, c);
            apply(&mut img, &StatStretchParams { luma_only: true, ..p }).unwrap();
            assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }

    #[test]
    fn formula_fixed_points() {
        // x == median maps to target
        assert!((stretch_formula(0.1, 0.1, 0.25) - 0.25).abs() < 1e-6);
        assert_eq!(stretch_formula(0.0, 0.1, 0.25), 0.0);
        assert!((stretch_formula(1.0, 0.1, 0.25) - 1.0).abs() < 1e-6);
    }
}
