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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Image, MAD_NORM};
use rayon::prelude::*;

use crate::mtf::{MtfParams, mtf};

/// the default shadows clipping of the engine, in MAD-sigma units.
pub const DEFAULT_SHADOWS_CLIP: f32 = -2.80;
/// the default target background of the engine.
pub const DEFAULT_TARGET_BG: f32 = 0.25;

/// `(median, mad)` of one plane as the engine's `statistics()` computes them for
/// `STATS_BASIC | STATS_MAD`, normalised like `find_*_midtones_balance` does
/// (`(float) median / normValue`, `(float) mad / normValue`): zeros (and NaN) are excluded;
/// float data use `histogram_median_float` and `stats_float_mad` of the reference, 16-bit data (`ushort`,
/// samples holding `adu / 65535`) the exact integer histogram median and MAD.
fn plan_median_mad(plane: &[f32], ushort: bool) -> Option<(f32, f32)> {
    use astrot_stats::robust;
    if ushort {
        let words: Vec<u16> = plane.par_iter().map(|&v| robust::word_of(v)).filter(|&w| w != 0).collect();
        let (median, m) = robust::median_mad_u16_par(&words)?;
        let norm = 65535.0f32;
        return Some(((median as f32) / norm, m / norm));
    }
    let (median, m) = robust::median_mad_f32_par(plane, |v| v != 0.0)?;
    Some((median as f32, m as f32))
}

/// the engine holds this image as 16-bit integers (`DATA_USHORT`).
pub fn is_ushort(img: &Image) -> bool {
    !img.meta.plan_float && matches!(img.meta.source_format, Some(astrot_core::SampleFormat::U16 | astrot_core::SampleFormat::I16))
}

/// the engine auto-stretch parameters. Returns one entry (linked) or one per channel (unlinked).
/// Falls back to the engine's failure default `(0, 0.2, 1)` when statistics are unavailable.
pub fn plan_params(img: &Image, shadows_clip: f32, target_bg: f32, linked: bool) -> Vec<MtfParams> {
    plan_params_typed(img, shadows_clip, target_bg, linked, false)
}

/// [`params`] with the statistics of the engine's USHORT representation when `ushort`.
pub fn plan_params_typed(img: &Image, shadows_clip: f32, target_bg: f32, linked: bool, ushort: bool) -> Vec<MtfParams> {
    let fallback = MtfParams { shadows: 0.0, midtones: 0.2, highlights: 1.0 };
    let planes: Vec<&[f32]> = img.planes().collect();
    let Some(stats) = robust_stats(&planes, ushort) else {
        return vec![fallback; if linked { 1 } else { img.channels() }];
    };
    if linked {
        vec![balance(&stats, shadows_clip, target_bg)]
    } else {
        crate::parx::map_collect(&stats[..], |s| balance(std::slice::from_ref(s), shadows_clip, target_bg))
    }
}

/// The linked parameters of the active channels only, at `target_bg`. With every channel active
/// this is the engine's `find_linked_midtones_balance_default`.
pub fn active_params(img: &Image, target_bg: f32, active: &[bool]) -> MtfParams {
    let chosen: Vec<&[f32]> = img.planes().enumerate().filter(|(c, _)| active.get(*c).copied().unwrap_or(false)).map(|(_, p)| p).collect();
    let all: Vec<&[f32]> = img.planes().collect();
    let stats = robust_stats(if chosen.is_empty() { &all } else { &chosen }, is_ushort(img));
    stats.map_or(MtfParams { shadows: 0.0, midtones: 0.2, highlights: 1.0 }, |s| balance(&s, DEFAULT_SHADOWS_CLIP, target_bg))
}

/// `(median, normalised MAD)` of the planes, `None` when one of them has no valid sample.
fn robust_stats(planes: &[&[f32]], ushort: bool) -> Option<Vec<(f32, f32)>> {
    let stats: Vec<Option<(f32, f32)>> = planes
        .par_iter()
        .map(|plane| {
            crate::parx::simd(|| {
                plan_median_mad(plane, ushort).map(|(med, m)| {
                    crate::parx::simd(|| {
                        let madn = m * MAD_NORM as f32;
                        (med, if madn == 0.0 { 0.001 } else { madn })
                    })
                })
            })
        })
        .collect();
    stats.into_iter().collect()
}

/// the engine `find_linked_midtones_balance`, one channel being the unlinked case.
fn balance(set: &[(f32, f32)], shadows_clip: f32, target_bg: f32) -> MtfParams {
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

    /// The statistics of every channel of a colour frame, worked out on every core, are the
    /// sequential ones: the linked and the unlinked stretch keep their numbers, in 32 and 16 bits.
    #[test]
    fn the_stretch_of_every_channel_keeps_its_statistics() {
        use astrot_stats::robust;
        let base = noisy(700, 500, 3, 0.05, 0.004);
        // zeros and NaN are left out of the statistics
        let data: Vec<f32> = base
            .data()
            .iter()
            .enumerate()
            .map(|(i, v)| {
                if i % 37 == 0 {
                    0.0
                } else if i % 101 == 0 {
                    f32::NAN
                } else {
                    *v
                }
            })
            .collect();
        let img = Image::from_planar(700, 500, 3, data).unwrap();
        let planes: Vec<&[f32]> = img.planes().collect();
        let sequential: Vec<(f32, f32)> = planes
            .iter()
            .map(|p| {
                let good: Vec<f32> = p.iter().copied().filter(|v| *v != 0.0 && !v.is_nan()).collect();
                let median = robust::histogram_median_f32(&good);
                (median as f32, robust::mad_f32(&good, median) as f32)
            })
            .collect();
        let words_sequential: Vec<(f32, f32)> = planes
            .iter()
            .map(|p| {
                let words: Vec<u16> = p.iter().map(|&v| robust::word_of(v)).filter(|&w| w != 0).collect();
                let median = robust::histogram_median_u16(&mut words.clone());
                ((median as f32) / 65535.0, robust::mad_u16(&words, median) / 65535.0)
            })
            .collect();
        for (c, plane) in planes.iter().enumerate() {
            assert_eq!(plan_median_mad(plane, false), Some(sequential[c]), "channel {c}");
            assert_eq!(plan_median_mad(plane, true), Some(words_sequential[c]), "channel {c} in 16 bits");
        }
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
    fn active_params_with_all_channels_are_the_linked_ones() {
        let img = noisy(64, 64, 3, 0.1, 0.01);
        assert_eq!(active_params(&img, 0.25, &[true; 3]), plan_params(&img, DEFAULT_SHADOWS_CLIP, 0.25, true)[0]);
    }
}
