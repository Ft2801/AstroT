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

use astrot_core::{Image, MAD_NORM};
use astrot_stats::upper_median_inplace;

use crate::mtf::{MtfParams, mtf};

/// the engine default shadows clipping, in MAD-sigma units.
pub const DEFAULT_SHADOWS_CLIP: f32 = -2.80;
/// the engine/PixInsight default target background.
pub const DEFAULT_TARGET_BG: f32 = 0.25;

/// `(median, mad)` of one plane as the engine's `statistics()` computes them for
/// `STATS_BASIC | STATS_MAD`, normalised like `find_*_midtones_balance` does
/// (`(float) median / normValue`, `(float) mad / normValue`): zeros (and NaN) are excluded;
/// float data use `histogram_median_float` and `stats_float_mad` of the reference, 16-bit data (`ushort`,
/// samples holding `adu / 65535`) the exact integer histogram median and MAD.
fn plan_median_mad(plane: &[f32], ushort: bool) -> Option<(f32, f32)> {
    use astrot_stats::robust;
    if ushort {
        let mut words: Vec<u16> = plane.iter().map(|&v| robust::word_of(v)).filter(|&w| w != 0).collect();
        if words.is_empty() {
            return None;
        }
        let median = robust::histogram_median_u16(&mut words.clone());
        let m = robust::mad_u16(&words, median);
        words.clear();
        let norm = 65535.0f32;
        return Some(((median as f32) / norm, m / norm));
    }
    let good: Vec<f32> = plane.iter().copied().filter(|v| *v != 0.0 && !v.is_nan()).collect();
    if good.is_empty() {
        return None;
    }
    let median = robust::histogram_median_f32(&good);
    let m = robust::mad_f32(&good, median);
    Some((median as f32, m as f32))
}

/// the engine auto-stretch parameters. Returns one entry (linked) or one per channel (unlinked).
/// Falls back to the engine's failure default `(0, 0.2, 1)` when statistics are unavailable.
pub fn plan_params(img: &Image, shadows_clip: f32, target_bg: f32, linked: bool) -> Vec<MtfParams> {
    plan_params_typed(img, shadows_clip, target_bg, linked, false)
}

/// [`params`] with the statistics of the engine's USHORT representation when `ushort`.
pub fn plan_params_typed(img: &Image, shadows_clip: f32, target_bg: f32, linked: bool, ushort: bool) -> Vec<MtfParams> {
    let fallback = MtfParams { shadows: 0.0, midtones: 0.2, highlights: 1.0 };
    let mut stats = Vec::with_capacity(img.channels());
    for plane in img.planes() {
        match plan_median_mad(plane, ushort) {
            Some((med, m)) => {
                let madn = m * MAD_NORM as f32;
                stats.push((med, if madn == 0.0 { 0.001 } else { madn }));
            }
            None => return vec![fallback; if linked { 1 } else { img.channels() }],
        }
    }
    let one = |set: &[(f32, f32)]| -> MtfParams {
        let n = set.len() as f32;
        let inverted = set.iter().filter(|(med, _)| *med > 0.5).count() == set.len();
        if !inverted {
            let mut c0 = 0.0f32;
            let mut m = 0.0f32;
            for &(med, madn) in set {
                c0 += med + shadows_clip * madn;
                m += med;
            }
            c0 /= n;
            if c0 < 0.0 {
                c0 = 0.0;
            }
            let m2 = m / n - c0;
            MtfParams { shadows: c0, midtones: mtf(m2, target_bg, 0.0, 1.0), highlights: 1.0 }
        } else {
            let mut c1 = 0.0f32;
            let mut m = 0.0f32;
            for &(med, madn) in set {
                m += med;
                c1 += med - shadows_clip * madn;
            }
            c1 /= n;
            if c1 > 1.0 {
                c1 = 1.0;
            }
            let m2 = c1 - m / n;
            MtfParams { shadows: 0.0, midtones: 1.0 - mtf(m2, target_bg, 0.0, 1.0), highlights: c1 }
        }
    };
    if linked { vec![one(&stats)] } else { stats.iter().map(|s| one(std::slice::from_ref(s))).collect() }
}

/// TStar `computeStatsHighPrecision`: subsample to ≤ ~4 M samples, keep values in `[0,1]`,
/// upper median (`nth_element(n/2)`), MAD × 1.4826.
pub fn tstar_channel_stats(img: &Image, c: usize) -> (f32, f32) {
    let (w, h) = (img.width(), img.height());
    let total = w * h;
    let step = if total > 4_000_000 { ((total as f64 / 4_000_000.0).sqrt() as usize).max(1) } else { 1 };
    let Some(plane) = img.plane(c) else { return (0.0, 0.0) };
    let mut s: Vec<f32> = Vec::with_capacity(total / (step * step) + 16);
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let v = plane[y * w + x];
            if (0.0..=1.0).contains(&v) {
                s.push(v);
            }
        }
    }
    let Some(med) = upper_median_inplace(&mut s) else { return (0.0, 0.0) };
    for v in &mut s {
        *v = (*v - med).abs();
    }
    let m = upper_median_inplace(&mut s).unwrap_or(0.0);
    (med, m * MAD_NORM as f32)
}

/// TStar `mtf_func(m, x)` (argument order as in TStar).
pub(crate) fn tstar_mtf(m: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    if m <= 0.0 {
        return 0.0;
    }
    if m >= 1.0 {
        return x;
    }
    ((m - 1.0) * x) / ((2.0 * m - 1.0) * x - m)
}

/// TStar display auto-stretch: one parameter set (unlinked mode *averages* the
/// per-channel parameters, TStar behaviour, unlike the engine's true per-channel STF).
pub fn tstar_display_params(img: &Image, linked: bool, target_median: f32, active: &[bool]) -> MtfParams {
    const SHADOW_CLIP: f32 = -2.8;
    let stats: Vec<(f32, f32)> = (0..img.channels()).map(|c| tstar_channel_stats(img, c)).collect();
    let non_empty = |s: &(f32, f32)| s.0 > 1e-9 || s.1 > 1e-9;
    let mut act: Vec<(f32, f32)> =
        stats.iter().enumerate().filter(|(c, s)| active.get(*c).copied().unwrap_or(false) && non_empty(s)).map(|(_, s)| *s).collect();
    if act.is_empty() {
        act = stats.iter().copied().filter(non_empty).collect();
    }
    if act.is_empty() {
        act = stats.clone();
    }
    if act.is_empty() {
        return MtfParams::default();
    }
    let n = act.len() as f32;
    let shadow_mid = |med: f32, madv: f32| {
        let mut shadow = (med + SHADOW_CLIP * madv).max(0.0);
        if shadow >= med {
            shadow = (med - 0.001).max(0.0);
        }
        let mut mid = med - shadow;
        if mid <= 0.0 {
            mid = 0.5;
        }
        (shadow, tstar_mtf(target_median, mid))
    };
    if linked {
        let avg_med = act.iter().map(|s| s.0).sum::<f32>() / n;
        let avg_mad = act.iter().map(|s| s.1).sum::<f32>() / n;
        let (s, m) = shadow_mid(avg_med, avg_mad);
        MtfParams { shadows: s, midtones: m, highlights: 1.0 }
    } else {
        let (mut ss, mut mm) = (0.0f32, 0.0f32);
        for &(med, madv) in &act {
            let (s, m) = shadow_mid(med, madv);
            ss += s;
            mm += m;
        }
        MtfParams { shadows: ss / n, midtones: mm / n, highlights: 1.0 }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn noisy(w: usize, h: usize, c: usize, bg: f32, sigma: f32) -> Image {
        let mut seed = 1u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 40) as f32) / ((1u64 << 24) as f32)
        };
        let data = (0..w * h * c).map(|_| bg + sigma * ((0..12).map(|_| next()).sum::<f32>() - 6.0)).collect();
        Image::from_planar(w, h, c, data).unwrap()
    }

    #[test]
    fn linked_params_put_background_at_target() {
        let img = noisy(256, 256, 1, 0.05, 0.002);
        let p = plan_params(&img, DEFAULT_SHADOWS_CLIP, DEFAULT_TARGET_BG, true)[0];
        assert!(p.shadows > 0.04 && p.shadows < 0.05, "{p:?}");
        // the median must land on the target background after stretching
        let out = mtf(0.05, p.midtones, p.shadows, p.highlights);
        assert!((out - 0.25).abs() < 0.01, "{out}");
    }

    #[test]
    fn inverted_branch() {
        let img = noisy(64, 64, 1, 0.8, 0.01);
        let p = plan_params(&img, DEFAULT_SHADOWS_CLIP, DEFAULT_TARGET_BG, true)[0];
        assert_eq!(p.shadows, 0.0);
        assert!(p.highlights < 1.0 && p.highlights > 0.8);
    }

    #[test]
    fn unlinked_gives_one_set_per_channel() {
        let img = noisy(32, 32, 3, 0.1, 0.01);
        assert_eq!(plan_params(&img, -2.8, 0.25, false).len(), 3);
        let all_zero = Image::new(8, 8, 1).unwrap();
        assert_eq!(plan_params(&all_zero, -2.8, 0.25, true)[0].midtones, 0.2);
    }

    #[test]
    fn tstar_display_matches_plan_on_clean_data() {
        let img = noisy(200, 200, 1, 0.1, 0.005);
        let t = tstar_display_params(&img, true, 0.25, &[true]);
        let s = plan_params(&img, -2.8, 0.25, true)[0];
        assert!((t.shadows - s.shadows).abs() < 2e-4, "{t:?} vs {s:?}");
        assert!((t.midtones - s.midtones).abs() < 2e-3, "{t:?} vs {s:?}");
    }
}
