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
use astrot_stats::robust::find_min_max_percentile;

/// Palettes of the Perfect Palette Picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    Sho,
    Hoo,
    Hso,
    Hos,
    Oss,
    Ohh,
    Osh,
    Ohs,
    Hss,
    Foraxx,
    Realistic1,
    Realistic2,
}

impl Palette {
    /// TStar palette names, in the dialog order.
    pub const NAMES: [&'static str; 12] =
        ["SHO", "HOO", "HSO", "HOS", "OSS", "OHH", "OSH", "OHS", "HSS", "Foraxx", "Realistic1", "Realistic2"];

    pub fn parse(s: &str) -> Option<Self> {
        let all = [
            Self::Sho,
            Self::Hoo,
            Self::Hso,
            Self::Hos,
            Self::Oss,
            Self::Ohh,
            Self::Osh,
            Self::Ohs,
            Self::Hss,
            Self::Foraxx,
            Self::Realistic1,
            Self::Realistic2,
        ];
        Self::NAMES.iter().position(|n| n.eq_ignore_ascii_case(s)).map(|i| all[i])
    }

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

/// `PerfectPaletteParams`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaletteParams {
    pub palette: Palette,
    pub ha_factor: f32,
    pub oiii_factor: f32,
    pub sii_factor: f32,
    pub stretch: bool,
    pub target_median: f32,
}

impl Default for PaletteParams {
    fn default() -> Self {
        Self { palette: Palette::Sho, ha_factor: 1.0, oiii_factor: 1.0, sii_factor: 1.0, stretch: true, target_median: 0.25 }
    }
}

/// libstdc++ `std::max(0.0f, std::min(1.0f, v))`.
fn clamp01(v: f32) -> f32 {
    let m = if v < 1.0 { v } else { 1.0 };
    if 0.0 < m { m } else { 0.0 }
}

/// `applyStatisticalStretch` on one channel (planar samples).
pub fn statistical_stretch(data: &mut [f32], target_median: f32) {
    let n = data.len();
    if n == 0 {
        return;
    }
    let med = find_min_max_percentile(data, 0.5, 0.5).map_or(0.0, |(m, _)| m);
    let mut min_val = 1.0f32;
    let (mut sum, mut sq_sum) = (0.0f64, 0.0f64);
    for &v in data.iter() {
        if v < min_val {
            min_val = v;
        }
        sum += f64::from(v);
        sq_sum += f64::from(v) * f64::from(v);
    }
    let mean = (sum / n as f64) as f32;
    let var = sq_sum / n as f64 - f64::from(mean) * f64::from(mean);
    let std_dev = (if 0.0 < var { var } else { 0.0 }).sqrt() as f32;
    let cand = med - 2.8 * std_dev;
    let bp = if min_val < cand { cand } else { min_val };
    let mut denom = 1.0 - bp;
    if denom.abs() < 1e-6 {
        denom = 1e-6;
    }
    crate::parx::each_mut(&mut (data)[..], |v| {
        *v = clamp01((*v - bp) / denom);
    });
    let new_med = clamp01((med - bp) / denom);
    if new_med > 0.0 && new_med < 1.0 {
        let m = (new_med * (target_median - 1.0)) / (new_med * (2.0 * target_median - 1.0) - target_median);
        let m = {
            let lo = if m < 0.9999 { m } else { 0.9999 };
            if 0.0001 < lo { lo } else { 0.0001 }
        };
        let m_1 = m - 1.0;
        let m2_1 = 2.0 * m - 1.0;
        crate::parx::each_mut(&mut (data)[..], |v| {
            let x = *v;
            let mut den = m2_1 * x - m;
            if den.abs() < 1e-9 {
                den = 1e-9;
            }
            *v = (m_1 * x) / den;
        });
    }
}

/// `ImageBuffer::multiply`: `max(0, min(1, v * factor))`.
fn multiply(data: &mut [f32], factor: f32) {
    crate::parx::each_mut(&mut (data)[..], |v| {
        *v = clamp01(*v * factor);
    });
}

// Indexing the three outputs and inputs by the same sample index mirrors `getPixelFlat`.
#[allow(clippy::needless_range_loop)]
/// `PerfectPaletteRunner::run` on mono planes (channel 0 of each input). The output has the
/// size of Ha (or OIII without Ha); samples beyond a shorter input read 0 (`getPixelFlat`).
pub fn perfect_palette(ha: Option<&[f32]>, oiii: &[f32], sii: Option<&[f32]>, npix: usize, p: &PaletteParams) -> Option<[Vec<f32>; 3]> {
    if ha.is_none() && sii.is_none() {
        return None;
    }
    let mut f_ha = ha.map(<[f32]>::to_vec);
    let mut f_o = oiii.to_vec();
    let mut f_s = sii.map(<[f32]>::to_vec);
    if p.stretch {
        if let Some(h) = f_ha.as_mut() {
            statistical_stretch(h, p.target_median);
        }
        statistical_stretch(&mut f_o, p.target_median);
        if let Some(s) = f_s.as_mut() {
            statistical_stretch(s, p.target_median);
        }
    }
    if p.ha_factor != 1.0
        && let Some(h) = f_ha.as_mut()
    {
        multiply(h, p.ha_factor);
    }
    if p.oiii_factor != 1.0 && !f_o.is_empty() {
        multiply(&mut f_o, p.oiii_factor);
    }
    if p.sii_factor != 1.0
        && let Some(s) = f_s.as_mut()
    {
        multiply(s, p.sii_factor);
    }
    if f_ha.is_none() {
        f_ha = f_s.clone();
    }
    if f_s.is_none() {
        f_s = f_ha.clone();
    }
    let (h, o, s) = (f_ha.unwrap_or_default(), f_o, f_s.unwrap_or_default());
    let at = |v: &[f32], i: usize| v.get(i).copied().unwrap_or(0.0);
    let mut out = [vec![0.0f32; npix], vec![0.0f32; npix], vec![0.0f32; npix]];
    let generic = |r: &[f32], g: &[f32], b: &[f32], out: &mut [Vec<f32>; 3]| {
        crate::parx::simd(|| {
            for i in 0..npix {
                out[0][i] = at(r, i);
                out[1][i] = at(g, i);
                out[2][i] = at(b, i);
            }
        });
    };
    match p.palette {
        Palette::Sho => generic(&s, &h, &o, &mut out),
        Palette::Hoo => generic(&h, &o, &o, &mut out),
        Palette::Hso => generic(&h, &s, &o, &mut out),
        Palette::Hos => generic(&h, &o, &s, &mut out),
        Palette::Oss => generic(&o, &s, &s, &mut out),
        Palette::Ohh => generic(&o, &h, &h, &mut out),
        Palette::Osh => generic(&o, &s, &h, &mut out),
        Palette::Ohs => generic(&o, &h, &s, &mut out),
        Palette::Hss => generic(&h, &s, &s, &mut out),
        Palette::Foraxx => {
            crate::parx::simd(|| {
                for i in 0..npix {
                    let (hv, ov, sv) = (at(&h, i), at(&o, i), at(&s, i));
                    let oc = if 1e-6 < ov { ov } else { 1e-6 };
                    let t = platform::powf(oc, 1.0 - oc);
                    out[0][i] = t * sv + (1.0 - t) * hv;
                    let t2 = hv * ov;
                    let pw = platform::powf(t2, 1.0 - t2);
                    out[1][i] = pw * hv + (1.0 - pw) * ov;
                    out[2][i] = ov;
                }
            });
        }
        Palette::Realistic1 => {
            crate::parx::simd(|| {
                for i in 0..npix {
                    let (hv, ov, sv) = (at(&h, i), at(&o, i), at(&s, i));
                    out[0][i] = (hv + sv) * 0.5;
                    out[1][i] = 0.3 * hv + 0.7 * ov;
                    out[2][i] = 0.9 * ov + 0.1 * hv;
                }
            });
        }
        Palette::Realistic2 => {
            crate::parx::simd(|| {
                for i in 0..npix {
                    let (hv, ov, sv) = (at(&h, i), at(&o, i), at(&s, i));
                    out[0][i] = 0.7 * hv + 0.3 * sv;
                    out[1][i] = 0.3 * sv + 0.7 * ov;
                    out[2][i] = ov;
                }
            });
        }
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn palettes_route_channels() {
        let (h, o, s) = (vec![0.1f32, 0.2], vec![0.3f32, 0.4], vec![0.5f32, 0.6]);
        let p = PaletteParams { stretch: false, ..Default::default() };
        let out = perfect_palette(Some(&h), &o, Some(&s), 2, &p).unwrap();
        assert_eq!(out, [s.clone(), h.clone(), o.clone()]);
        let out = perfect_palette(Some(&h), &o, None, 2, &PaletteParams { palette: Palette::Hos, ..p }).unwrap();
        assert_eq!(out, [h.clone(), o.clone(), h.clone()]);
        assert!(perfect_palette(None, &o, None, 2, &p).is_none());
        assert_eq!(Palette::parse("foraxx"), Some(Palette::Foraxx));
    }

    #[test]
    fn stretch_reaches_the_target_median() {
        let mut v: Vec<f32> = (0..1000).map(|i| 0.05 + 0.1 * (i as f32 / 1000.0)).collect();
        statistical_stretch(&mut v, 0.25);
        let mut s = v.clone();
        s.sort_by(f32::total_cmp);
        assert!((s[500] - 0.25).abs() < 0.02, "{}", s[500]);
    }
}
