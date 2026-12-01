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

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};

/// SCNR method (the engine `scnr_type`, TStar `applySCNR` method index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScnrType {
    #[default]
    AverageNeutral,
    MaximumNeutral,
    MaximumMask,
    AdditiveMask,
    /// `min` of the two remaining channels: the third neutral of TStar dialog
    /// (`SCNRDialog`, "Minimum Neutral"). Index 4, after the four the engine types.
    MinimumNeutral,
}

impl ScnrType {
    pub fn from_index(i: u64) -> Option<Self> {
        Some(match i {
            0 => Self::AverageNeutral,
            1 => Self::MaximumNeutral,
            2 => Self::MaximumMask,
            3 => Self::AdditiveMask,
            4 => Self::MinimumNeutral,
            _ => return None,
        })
    }

    /// The word of the command line and of the dialog combo box.
    pub fn word(self) -> &'static str {
        match self {
            Self::AverageNeutral => "average",
            Self::MaximumNeutral => "maximum",
            Self::MaximumMask => "maximum-mask",
            Self::AdditiveMask => "additive-mask",
            Self::MinimumNeutral => "minimum",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "average" | "avg" | "0" => Self::AverageNeutral,
            "maximum" | "max" | "1" => Self::MaximumNeutral,
            "maximum-mask" | "maxmask" | "2" => Self::MaximumMask,
            "additive-mask" | "addmask" | "3" => Self::AdditiveMask,
            "minimum" | "min" | "4" => Self::MinimumNeutral,
            _ => return None,
        })
    }
}

/// Target channel of the unified SCNR. Green is the classical one; red and blue suppress that
/// channel and magenta, cyan and yellow suppress the complementary one on the inverted frame,
/// exactly as `_apply_scnr_rgb` does in the planetary engine dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScnrChannel {
    #[default]
    Green,
    Red,
    Blue,
    Magenta,
    Cyan,
    Yellow,
}

impl ScnrChannel {
    pub fn word(self) -> &'static str {
        match self {
            Self::Green => "G",
            Self::Red => "R",
            Self::Blue => "B",
            Self::Magenta => "M",
            Self::Cyan => "C",
            Self::Yellow => "Y",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "g" | "green" => Self::Green,
            "r" | "red" => Self::Red,
            "b" | "blue" => Self::Blue,
            "m" | "magenta" => Self::Magenta,
            "c" | "cyan" => Self::Cyan,
            "y" | "yellow" => Self::Yellow,
            _ => return None,
        })
    }

    /// The inversion flag and the index of the suppressed channel among the three.
    fn target(self) -> (bool, usize) {
        // Magenta suppresses green, cyan suppresses red, yellow suppresses blue on the
        // inverted triple, which is the complement of the channel named by the dialog.
        match self {
            Self::Green => (false, 1),
            Self::Red => (false, 0),
            Self::Blue => (false, 2),
            Self::Magenta => (true, 1),
            Self::Cyan => (true, 0),
            Self::Yellow => (true, 2),
        }
    }
}

// the engine algos/colors.c (sRGB primaries, D65 white).
fn linrgb_to_xyz(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let (r, g, b) = (r * 100.0, g * 100.0, b * 100.0);
    (
        0.4124564 * r + 0.3575761 * g + 0.1804375 * b,
        0.2126729 * r + 0.7151522 * g + 0.0721750 * b,
        0.0193339 * r + 0.1191920 * g + 0.9503041 * b,
    )
}

fn xyz_to_lab(x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    let f = |t: f64| if t > 0.008856452 { t.powf(1.0 / 3.0) } else { 7.787037037 * t + 16.0 / 116.0 };
    let (x, y, z) = (f(x / 95.047), f(y / 100.0), f(z / 108.883));
    (116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
}

fn lab_to_xyz(l: f64, a: f64, b: f64) -> (f64, f64, f64) {
    let y = (l + 16.0) / 116.0;
    let x = a / 500.0 + y;
    let z = y - b / 200.0;
    let g = |t: f64| {
        let t3 = t * t * t;
        if t3 > 0.008856452 { t3 } else { (t - 16.0 / 116.0) / 7.787037037 }
    };
    (g(x) * 95.047, g(y) * 100.0, g(z) * 108.883)
}

fn xyz_to_linrgb(x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    let (x, y, z) = (x / 100.0, y / 100.0, z / 100.0);
    (
        3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
        -0.9692660 * x + 1.8760108 * y + 0.0415560 * z,
        0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
    )
}

/// Reference level of TStar's SCNR (`ImageBuffer::applySCNR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScnrMethod {
    /// (R + B) / 2
    #[default]
    Average,
    /// max(R, B)
    Maximum,
    /// min(R, B)
    Minimum,
}

/// TStar SCNR (`ImageBuffer::applySCNR`): green is reduced only where it exceeds the
/// reference, `g' = g - amount * max(0, g - ref)`. Red and blue are untouched; no lightness
/// preservation. Provenance: AstroT `src/ImageBuffer.cpp` (GPL-3.0, Fabio Tempera).
pub fn scnr_method(img: &mut Image, method: ScnrMethod, amount: f32) -> Result<()> {
    if !amount.is_finite() || !(0.0..=1.0).contains(&amount) {
        return Err(Error::param("amount", "must be in [0, 1]"));
    }
    let Some([r, g, b]) = img.rgb_planes_mut() else {
        return Err(Error::param("scnr", "SCNR needs a three-channel image"));
    };
    let run = |gc: &mut [f32], rc: &[f32], bc: &[f32]| {
        crate::parx::simd(|| {
            for ((gv, &rv), &bv) in gc.iter_mut().zip(rc.iter()).zip(bc.iter()) {
                let reference = match method {
                    ScnrMethod::Average => (rv + bv) / 2.0,
                    ScnrMethod::Maximum => rv.max(bv),
                    ScnrMethod::Minimum => rv.min(bv),
                };
                let mask = (*gv - reference).max(0.0);
                *gv -= amount * mask;
            }
        });
    };
    if g.len() < crate::parx::MIN_LEN {
        run(g, r, b);
    } else {
        use rayon::prelude::*;
        const BLOCK: usize = 1 << 14;
        g.par_chunks_mut(BLOCK).zip(r.par_chunks(BLOCK)).zip(b.par_chunks(BLOCK)).for_each(|((gc, rc), bc)| run(gc, rc, bc));
    }
    Ok(())
}

/// Subtractive Chromatic Noise Reduction on green (the engine `rmgreen`, filters/scnr.c).
/// `amount` is used by the mask methods only; `preserve` keeps CIE L* constant.
pub fn scnr(img: &mut Image, kind: ScnrType, amount: f64, preserve: bool) -> Result<()> {
    scnr_impl(img, kind, amount, preserve, false)
}

/// the engine's USHORT path of `scnr`: each WORD becomes `w * (1.0 / 65535)` in double and the
/// results are stored with `round_to_WORD(v * 65535)` (samples are `adu / 65535`).
pub fn scnr_u16(img: &mut Image, kind: ScnrType, amount: f64, preserve: bool) -> Result<()> {
    scnr_impl(img, kind, amount, preserve, true)
}

fn scnr_impl(img: &mut Image, kind: ScnrType, amount: f64, preserve: bool, ushort: bool) -> Result<()> {
    // The mask types carry their own strength; the neutral ones are always full strength in
    // the engine, which is the same single pass as the unified kernel.
    let strength = match kind {
        ScnrType::MaximumMask | ScnrType::AdditiveMask => amount,
        _ => 1.0,
    };
    let p = ScnrParams { channel: ScnrChannel::Green, method: kind, amount: strength, preserve };
    scnr_channel(img, &p, ushort)
}

/// One call of the unified SCNR, shared by every spelling of the tool.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScnrParams {
    pub channel: ScnrChannel,
    pub method: ScnrType,
    /// 0..1: how much of the excess over the neutral reference is removed.
    pub amount: f64,
    /// Keep the CIE L* of every pixel (the engine `rmgreen` without `-nopreserve`).
    pub preserve: bool,
}

impl Default for ScnrParams {
    fn default() -> Self {
        Self { channel: ScnrChannel::Green, method: ScnrType::AverageNeutral, amount: 1.0, preserve: false }
    }
}

/// The single SCNR kernel of the suite: the three neutrals of TStar dialog, the two mask
/// types of the engine, the six target channels of the planetary engine dialog and the L* preservation of
/// the engine, all on one pass. With `amount = 1` and no preservation the average and maximum
/// neutrals are bit-identical to the `min(target, neutral)` of the engine; the word path
/// (`ushort`) reproduces its `round_to_WORD` arithmetic.
pub fn scnr_channel(img: &mut Image, p: &ScnrParams, ushort: bool) -> Result<()> {
    if img.channels() != 3 {
        return Err(Error::unsupported("scnr", "SCNR needs an RGB image"));
    }
    if !(0.0..=1.0).contains(&p.amount) || !p.amount.is_finite() {
        return Err(Error::param("amount", "must be in [0, 1]"));
    }
    let invnorm = 1.0 / 65535.0f64;
    let word = |v: f32| (f64::from(v) * 65535.0).round().clamp(0.0, 65535.0);
    let input = |v: f32| if ushort { word(v) * invnorm } else { f64::from(v) };
    let output = |v: f64| -> f32 {
        if ushort { ((v * 65535.0 + 0.5).clamp(0.0, 65535.0) as u16) as f32 / 65535.0 } else { (v as f32).clamp(0.0, 1.0) }
    };
    let (invert, target) = p.channel.target();
    let other = [0usize, 1, 2].into_iter().filter(|c| *c != target).collect::<Vec<_>>();
    let (o1, o2) = (other[0], other[1]);
    let Some([rp, gp, bp]) = img.rgb_planes_mut() else { return Ok(()) };
    crate::par::map_rgb(rp, gp, bp, |_, pix| {
        let mut px = [input(pix[0]), input(pix[1]), input(pix[2])];
        let original = px;
        if invert {
            px = [1.0 - px[0], 1.0 - px[1], 1.0 - px[2]];
        }
        let l0 = if p.preserve {
            let (x, y, z) = linrgb_to_xyz(original[0], original[1], original[2]);
            Some(xyz_to_lab(x, y, z).0)
        } else {
            None
        };
        let (t, a, b) = (px[target], px[o1], px[o2]);
        let neutral = match p.method {
            ScnrType::AverageNeutral => (a + b) * 0.5,
            ScnrType::MaximumNeutral => a.max(b),
            ScnrType::MinimumNeutral => a.min(b),
            ScnrType::MaximumMask | ScnrType::AdditiveMask => 0.0,
        };
        let new_t = match p.method {
            // Full strength is the `min(target, neutral)` of the engine, written that way so the
            // result is bit-identical to the reference instead of `t - (t - neutral)`.
            ScnrType::AverageNeutral | ScnrType::MaximumNeutral | ScnrType::MinimumNeutral => {
                if p.amount >= 1.0 {
                    t.min(neutral)
                } else {
                    t - p.amount * (t - neutral).max(0.0)
                }
            }
            ScnrType::MaximumMask => {
                let m = a.max(b);
                t * (1.0 - p.amount) * (1.0 - m) + m * t
            }
            ScnrType::AdditiveMask => {
                let m = (a + b).min(1.0);
                t * (1.0 - p.amount) * (1.0 - m) + m * t
            }
        };
        px[target] = new_t;
        if invert {
            px = [1.0 - px[0], 1.0 - px[1], 1.0 - px[2]];
        }
        let (mut r, mut g, mut bl) = (px[0], px[1], px[2]);
        if let Some(l) = l0 {
            // The chrominance is the one of the corrected pixel, the lightness the one of the
            // pixel as it was: that is what keeps a star the same brightness while its green
            // fringe goes away.
            let (x, y, z) = linrgb_to_xyz(px[0], px[1], px[2]);
            let (_, aa, bb) = xyz_to_lab(x, y, z);
            let (x, y, z) = lab_to_xyz(l, aa, bb);
            (r, g, bl) = xyz_to_linrgb(x, y, z);
        }
        [output(r), output(g), output(bl)]
    });
    Ok(())
}

/// Copy one channel as a mono image (the engine `split`, TStar ChannelOps extract).
pub fn extract_channel(img: &Image, c: usize) -> Result<Image> {
    let plane = img.plane(c).ok_or_else(|| Error::param("channel", format!("image has {} channels", img.channels())))?;
    img.with_data(img.width(), img.height(), 1, plane.to_vec())
}

/// Merge mono images into one multi-channel image (the engine `rgbcomp`, TStar ChannelCombination).
pub fn merge_channels(planes: &[&Image]) -> Result<Image> {
    let first = planes.first().ok_or_else(|| Error::param("channels", "nothing to merge"))?;
    let (w, h) = (first.width(), first.height());
    let mut data = Vec::with_capacity(w * h * planes.len());
    for p in planes {
        if p.width() != w || p.height() != h || p.channels() != 1 {
            return Err(Error::param("channels", "all inputs must be mono and share the same size"));
        }
        data.extend_from_slice(p.data());
    }
    first.with_data(w, h, planes.len(), data)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn scnr_average_neutral_caps_green() {
        let mut img = Image::from_planar(1, 1, 3, vec![0.2, 0.8, 0.4]).unwrap();
        scnr(&mut img, ScnrType::AverageNeutral, 0.0, false).unwrap();
        assert!((img.data()[1] - 0.3).abs() < 1e-6);
        let mut img = Image::from_planar(1, 1, 3, vec![0.2, 0.1, 0.4]).unwrap();
        scnr(&mut img, ScnrType::MaximumNeutral, 0.0, false).unwrap();
        assert!((img.data()[1] - 0.1).abs() < 1e-7);
    }

    #[test]
    fn lab_roundtrip_and_preserve() {
        for &(r, g, b) in &[(0.2, 0.5, 0.1), (0.9, 0.9, 0.9), (0.001, 0.002, 0.0005)] {
            let (x, y, z) = linrgb_to_xyz(r, g, b);
            let (l, a, bb) = xyz_to_lab(x, y, z);
            let (x2, y2, z2) = lab_to_xyz(l, a, bb);
            let (r2, g2, b2) = xyz_to_linrgb(x2, y2, z2);
            assert!((r - r2).abs() < 1e-6 && (g - g2).abs() < 1e-6 && (b - b2).abs() < 1e-6);
        }
        let mut img = Image::from_planar(1, 1, 3, vec![0.2, 0.6, 0.3]).unwrap();
        scnr(&mut img, ScnrType::AverageNeutral, 0.0, true).unwrap();
        assert!(img.data()[1] < 0.6);
    }

    #[test]
    fn extract_and_merge() {
        let img = Image::from_planar(2, 1, 3, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        let g = extract_channel(&img, 1).unwrap();
        assert_eq!(g.data(), &[3.0, 4.0]);
        let r = extract_channel(&img, 0).unwrap();
        let b = extract_channel(&img, 2).unwrap();
        assert_eq!(merge_channels(&[&r, &g, &b]).unwrap().data(), img.data());
        assert!(extract_channel(&img, 3).is_err());
        assert!(scnr(&mut g.clone(), ScnrType::AverageNeutral, 0.0, false).is_err());
    }
}
