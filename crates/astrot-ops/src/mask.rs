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

pub fn roundf_to_byte(f: f32) -> u8 {
    let f = f + 0.5;
    let f = if f > 255.0 { 255.0 } else { f };
    let f = if f < 0.0 { 0.0 } else { f };
    f as u8
}

/// Rounding helper of the engine `roundf_to_WORD`: add 0.5, clamp into `[0, 65535]` and truncate.
pub fn roundf_to_word(f: f32) -> u16 {
    let f = f + 0.5;
    let f = if f > 65535.0 { 65535.0 } else { f };
    let f = if f < 0.0 { 0.0 } else { f };
    f as u16
}

/// Storage of a mask: one weight per pixel at the depth the mask was created with.
#[derive(Debug, Clone, PartialEq)]
pub enum MaskData {
    /// 8-bit weights, 0 to 255.
    U8(Vec<u8>),
    /// 16-bit weights, 0 to 65535.
    U16(Vec<u16>),
    /// 32-bit float weights, 0.0 to 1.0.
    F32(Vec<f32>),
}

/// A the engine mask: the image geometry plus its weights (`mask_t` of `src/core/the engine.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub data: MaskData,
}

/// How [`Mask::feather`] treats the boundary (`feather_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatherMode {
    /// Blend the inside of the mask towards its edge.
    Inner,
    /// Blend the outside of the mask towards its edge.
    Outer,
    /// Both sides.
    Edge,
}

impl Mask {
    /// Bits per weight of this mask: 8, 16 or 32.
    pub fn bitpix(&self) -> u8 {
        match self.data {
            MaskData::U8(_) => 8,
            MaskData::U16(_) => 16,
            MaskData::F32(_) => 32,
        }
    }

    /// Largest value a weight can take at this depth (`maxrange` of the command parsers).
    pub fn max_value(&self) -> f32 {
        match self.bitpix() {
            8 => 255.0,
            16 => 65535.0,
            _ => 1.0,
        }
    }

    /// Number of pixels.
    pub fn len(&self) -> usize {
        self.width * self.height
    }

    /// `true` for a zero-sized mask (never produced by the commands).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `mask_create_ones_like`: every pixel set to the maximum of `bitpix`.
    pub fn ones(width: usize, height: usize, bitpix: u8) -> Option<Self> {
        let n = width * height;
        let data = match bitpix {
            8 => MaskData::U8(vec![255; n]),
            16 => MaskData::U16(vec![65535; n]),
            32 => MaskData::F32(vec![1.0; n]),
            _ => return None,
        };
        Some(Self { width, height, data })
    }

    /// `mask_create_zeroes_like`.
    pub fn zeroes(width: usize, height: usize, bitpix: u8) -> Option<Self> {
        let n = width * height;
        let data = match bitpix {
            8 => MaskData::U8(vec![0; n]),
            16 => MaskData::U16(vec![0; n]),
            32 => MaskData::F32(vec![0.0; n]),
            _ => return None,
        };
        Some(Self { width, height, data })
    }

    /// Weights as physical values (`0..=max_value`), whatever the storage depth.
    pub fn values(&self) -> Vec<f32> {
        match &self.data {
            MaskData::U8(d) => crate::parx::map_collect(&d[..], |&v| f32::from(v)),
            MaskData::U16(d) => crate::parx::map_collect(&d[..], |&v| f32::from(v)),
            MaskData::F32(d) => d.clone(),
        }
    }

    /// Weights normalized to `[0, 1]`, the form the engine keeps between commands.
    pub fn to_normalized(&self) -> Vec<f32> {
        let scale = 1.0 / self.max_value();
        self.values().iter().map(|v| v * scale).collect()
    }

    /// A mask from weights already normalized to `[0, 1]`, quantized at `bitpix`.
    pub fn from_normalized(width: usize, height: usize, bitpix: u8, values: &[f32]) -> Option<Self> {
        if values.len() != width * height {
            return None;
        }
        let data = match bitpix {
            8 => MaskData::U8(crate::parx::map_collect(values, |v| roundf_to_byte(v * 255.0))),
            16 => MaskData::U16(crate::parx::map_collect(values, |v| roundf_to_word(v * 65535.0))),
            32 => MaskData::F32(crate::parx::map_collect(values, |v| v.clamp(0.0, 1.0))),
            _ => return None,
        };
        Some(Self { width, height, data })
    }

    /// `mask_create_from_channel`: one channel of a planar float image (values in `[0, 1]`)
    /// becomes the weights. The float branch of the engine's `mask_create_from_channel` is the one
    /// AstroT takes, because its frames are float throughout.
    pub fn from_channel(width: usize, height: usize, channel: &[f32], bitpix: u8) -> Option<Self> {
        if channel.len() != width * height {
            return None;
        }
        let data = match bitpix {
            8 => MaskData::U8(crate::parx::map_collect(channel, |c| roundf_to_byte(c * 255.0))),
            16 => MaskData::U16(crate::parx::map_collect(channel, |c| roundf_to_word(c * 65535.0))),
            32 => MaskData::F32(channel.to_vec()),
            _ => return None,
        };
        Some(Self { width, height, data })
    }

    /// `mask_create_from_luminance(weights)`: weighted sum of the three channels.
    ///
    /// A mono image falls back to its single channel, exactly as the engine does, and the
    /// 8-bit depth divides by 257 to turn the 16-bit sum into the 0..255 range.
    pub fn from_luminance(width: usize, height: usize, channels: &[Vec<f32>], weights: [f32; 3], bitpix: u8) -> Option<Self> {
        let [rw, gw, bw] = weights;
        match channels.len() {
            0 => None,
            1 => Self::from_channel(width, height, &channels[0], bitpix),
            2 => None,
            _ => {
                let n = width * height;
                if channels.iter().any(|c| c.len() != n) {
                    return None;
                }
                let lum = |i: usize| channels[0][i] * rw + channels[1][i] * gw + channels[2][i] * bw;
                let data = match bitpix {
                    8 => MaskData::U8(crate::parx::collect_range(n, |i| roundf_to_byte(lum(i) * 255.0))),
                    16 => MaskData::U16(crate::parx::collect_range(n, |i| roundf_to_word(lum(i) * 65535.0))),
                    32 => MaskData::F32((0..n).map(lum).collect()),
                    _ => return None,
                };
                Some(Self { width, height, data })
            }
        }
    }

    /// `mask_create_from_luminance_even`: the three channels averaged.
    pub fn from_luminance_even(width: usize, height: usize, channels: &[Vec<f32>], bitpix: u8) -> Option<Self> {
        let third = 1.0 / 3.0;
        Self::from_luminance(width, height, channels, [third, third, third], bitpix)
    }

    /// `mask_create_from_luminance_human`: ITU-R BT.709 weights.
    pub fn from_luminance_human(width: usize, height: usize, channels: &[Vec<f32>], bitpix: u8) -> Option<Self> {
        Self::from_luminance(width, height, channels, [0.2126, 0.7152, 0.0722], bitpix)
    }

    /// `mask_create_from_chromaticity_luminance`: keep the pixels whose chromaticity lies
    /// within `tolerance` of the requested colour and whose luminance is inside
    /// `[lum_min, lum_max]`, then optionally feather the result.
    ///
    /// The chromaticity centre is normalized to sum 1 first, as the engine does, and the
    /// comparison is the euclidean distance in the normalized RGB plane.
    #[allow(clippy::too_many_arguments)]
    pub fn from_chromaticity_luminance(
        width: usize,
        height: usize,
        channels: &[Vec<f32>],
        center: [f32; 3],
        tolerance: f32,
        lum_range: [f32; 2],
        feather_radius: usize,
        invert: bool,
        bitpix: u8,
    ) -> Option<Self> {
        if channels.len() < 3 {
            return None;
        }
        let n = width * height;
        if channels[..3].iter().any(|c| c.len() != n) {
            return None;
        }
        let sum = center[0] + center[1] + center[2];
        if sum < 0.001 {
            return None;
        }
        let c = [center[0] / sum, center[1] / sum, center[2] / sum];
        let [lum_min, lum_max] = lum_range;
        let mut tmp = vec![0.0f32; n];
        crate::parx::each_mut_enum(&mut tmp[..n], |i, tmp_at| {
            let (r, g, b) = (channels[0][i], channels[1][i], channels[2][i]);
            let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let rgb_sum = r + g + b;
            // A very dark pixel has no chromaticity: the reference gives it the neutral
            // (1/3, 1/3, 1/3) triple and then drops it regardless ("exclude it anyway").
            let (cr, cg, cb) = if rgb_sum > 0.0001 { (r / rgb_sum, g / rgb_sum, b / rgb_sum) } else { (1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0) };
            let dist = ((cr - c[0]).powi(2) + (cg - c[1]).powi(2) + (cb - c[2]).powi(2)).sqrt();
            let in_chrom = dist <= tolerance;
            let in_lum = luminance >= lum_min && luminance <= lum_max;
            (*tmp_at) = if rgb_sum < 0.001 {
                0.0
            } else if in_chrom && in_lum {
                1.0
            } else {
                0.0
            };
        });
        if invert {
            crate::parx::each_mut(&mut tmp[..], |v| {
                *v = 1.0 - *v;
            });
        }
        let mut mask = Self::from_normalized(width, height, bitpix, &tmp)?;
        // The feather of the colour mask is `mask_feather(..., FEATHER_OUTER)` on the stored mask.
        if feather_radius > 0 {
            mask.feather(feather_radius as f32, FeatherMode::Outer).ok()?;
        }
        Some(mask)
    }

    /// `mask_threshold`: keep the weights inside `[lo, hi]`, with an optional
    /// smoothstep feather of `range` on both sides of the interval.
    ///
    /// the engine interprets values below 1 as fractions of the maximum depth, so the
    /// same numbers mean the same thing at every bit depth.
    pub fn threshold(&mut self, lo: f32, hi: f32, range: f32) -> Result<(), String> {
        // `mask_threshold` of masks.c, step by step: the bounds below one are scaled to the depth
        // (one itself is not), the 8-bit band without feather is the unsigned wrap-around test of
        // the source, and the feather is a smoothstep ramp on each side.
        if lo > hi {
            return Err("Low value must be less than high value, aborting.".into());
        }
        let bitpix = self.bitpix();
        let fw = range
            / match bitpix {
                8 => 255.0,
                16 => 65535.0,
                _ => 1.0,
            };
        if !(0.0..=1.0).contains(&fw) {
            return Err("Feathering range is outside mask value range, aborting.".into());
        }
        let (mut amin, mut amax, mut af) = (lo, hi, fw);
        if bitpix == 8 {
            if amin < 1.0 {
                amin = lo * 255.0;
            }
            if amax < 1.0 {
                amax = hi * 255.0;
            }
            af = fw * 255.0;
        } else if bitpix == 16 {
            if amin < 1.0 {
                amin = lo * 65535.0;
            }
            if amax < 1.0 {
                amax = hi * 65535.0;
            }
            af = fw * 65535.0;
        }
        let inv = if af > 0.0 { 1.0 / af } else { 0.0 };
        let (f_lo, f_hi) = (amin - af, amax + af);
        let feather = af > 0.0;
        let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
        let ladder = |v: f32| -> f32 {
            if v >= amin && v <= amax {
                1.0
            } else if v >= f_lo && v < amin {
                smooth((v - f_lo) * inv)
            } else if v > amax && v <= f_hi {
                smooth((f_hi - v) * inv)
            } else {
                0.0
            }
        };
        match &mut self.data {
            MaskData::U8(d) => {
                if feather {
                    d.iter_mut().for_each(|m| {
                        let v = f32::from(*m);
                        let t_lo = smooth(((v - f_lo) * inv).clamp(0.0, 1.0));
                        let t_hi = smooth(((f_hi - v) * inv).clamp(0.0, 1.0));
                        let inside = f32::from(u8::from(v >= amin && v <= amax));
                        let low = f32::from(u8::from(v >= f_lo && v < amin));
                        let high = f32::from(u8::from(v > amax && v <= f_hi));
                        let t = inside * 1.0 + low * t_lo + high * t_hi;
                        *m = (t * 255.0 + 0.5) as u8;
                    });
                } else {
                    let (u_min, u_max) = (roundf_to_byte(amin), roundf_to_byte(amax));
                    let span = u_max.wrapping_sub(u_min);
                    d.iter_mut().for_each(|m| *m = u8::from(m.wrapping_sub(u_min) <= span) * 255);
                }
            }
            MaskData::U16(d) => d.iter_mut().for_each(|m| {
                let v = f32::from(*m);
                *m = if feather {
                    (ladder(v) * 65535.0 + 0.5) as u16
                } else if v >= amin && v <= amax {
                    u16::MAX
                } else {
                    0
                };
            }),
            MaskData::F32(d) => d.iter_mut().for_each(|m| {
                *m = if feather {
                    ladder(*m)
                } else if *m >= amin && *m <= amax {
                    1.0
                } else {
                    0.0
                };
            }),
        }
        Ok(())
    }

    /// `mask_invert`: `~v` at 8 and 16 bits, `1 - v` clamped at 32.
    pub fn invert(&mut self) {
        match &mut self.data {
            MaskData::U8(d) => d.iter_mut().for_each(|v| *v = !*v),
            MaskData::U16(d) => d.iter_mut().for_each(|v| *v = !*v),
            MaskData::F32(d) => d.iter_mut().for_each(|v| *v = (1.0 - *v).clamp(0.0, 1.0)),
        }
    }

    /// `mask_scale`: multiply every weight by `factor` (`mask_fmul`).
    pub fn scale(&mut self, factor: f32) {
        match &mut self.data {
            MaskData::U8(d) => d.iter_mut().for_each(|v| *v = roundf_to_byte(f32::from(*v) * factor)),
            MaskData::U16(d) => d.iter_mut().for_each(|v| *v = roundf_to_word(f32::from(*v) * factor)),
            MaskData::F32(d) => d.iter_mut().for_each(|v| *v = (*v * factor).clamp(0.0, 1.0)),
        }
    }

    /// `mask_change_bitpix`: re-quantize the weights at `new_bitpix`.
    pub fn change_bitpix(&mut self, new_bitpix: u8) -> Result<(), String> {
        if !matches!(new_bitpix, 8 | 16 | 32) {
            return Err("bitdepth must be 8, 16 or 32".into());
        }
        if new_bitpix == self.bitpix() {
            return Ok(());
        }
        let norm = self.to_normalized();
        let Some(m) = Self::from_normalized(self.width, self.height, new_bitpix, &norm) else {
            return Err("bitdepth must be 8, 16 or 32".into());
        };
        self.data = m.data;
        Ok(())
    }

    /// `mask_apply_gaussian_blur`: separable Gaussian of sigma `radius`
    /// (OpenCV `GaussianBlur` with `ksize = 2 * ceil(3 * sigma) + 1`).
    pub fn blur(&mut self, radius: f32) -> Result<(), String> {
        if radius.is_nan() || radius <= 0.0 {
            return Err("radius must be positive".into());
        }
        // `mask_apply_gaussian_blur`: a kernel of `2 * ceil(3 * radius) + 1` taps and sigma the
        // radius, `cv::GaussianBlur` on the mask at its own depth (the fixed-point paths of 8 and
        // 16 bits, the float one of 32 bits), the result stored as it comes back.
        let ksize = 2 * (3.0 * radius).ceil() as usize + 1;
        let sigma = f64::from(radius);
        let (w, h) = (self.width, self.height);
        match &mut self.data {
            MaskData::U8(d) => {
                let mut out = vec![0_u8; d.len()];
                astrot_cv::smooth::gaussian_blur_8u_ksize(d, &mut out, w, h, ksize, sigma);
                *d = out;
            }
            MaskData::U16(d) => {
                let mut out = vec![0_u16; d.len()];
                astrot_cv::smooth::gaussian_blur_16u_ksize(d, &mut out, w, h, ksize, sigma);
                *d = out;
            }
            MaskData::F32(d) => {
                let mut out = vec![0_f32; d.len()];
                astrot_cv::smooth::gaussian_blur_32f_ksize(d, &mut out, w, h, ksize, sigma);
                *d = out;
            }
        }
        Ok(())
    }

    /// `mask_feather`: binarize at the depth midpoint, take the euclidean distance to
    /// the boundary and turn it into a linear ramp over `distance` pixels.
    pub fn feather(&mut self, distance: f32, mode: FeatherMode) -> Result<(), String> {
        if distance.is_nan() || distance <= 0.0 {
            return Err("distance must be positive".into());
        }
        let (w, h) = (self.width, self.height);
        let vals = self.values();
        let mid = match self.bitpix() {
            8 => 127.0,
            16 => 32767.0,
            _ => 0.5,
        };
        let ramp = match self.bitpix() {
            8 => 255.0,
            16 => 65535.0,
            _ => 1.0,
        };
        let binary: Vec<bool> = crate::parx::map_collect(&vals[..], |v| *v > mid);
        let need_inside = matches!(mode, FeatherMode::Inner | FeatherMode::Edge);
        let need_outside = matches!(mode, FeatherMode::Outer | FeatherMode::Edge);
        let eff = if mode == FeatherMode::Edge { distance / 2.0 } else { distance };
        // `cv::distanceTransform(DIST_MASK_PRECISE)` measures the distance of the non-zero pixels
        // to the nearest zero one: the binary gives the inside map, its inverse the outside one.
        let inv: Vec<bool> = crate::parx::map_collect(&binary[..], |b| !b);
        let d_in = if need_inside { astrot_cv::distance::distance_transform_l2_precise(&binary, w, h) } else { vec![0.0; w * h] };
        let d_out = if need_outside { astrot_cv::distance::distance_transform_l2_precise(&inv, w, h) } else { vec![0.0; w * h] };
        let mut out = vec![0.0f32; w * h];
        crate::parx::each_mut_enum(&mut out[..w * h], |i, out_at| {
            let value = match mode {
                FeatherMode::Inner => {
                    if d_in[i] >= distance {
                        1.0
                    } else {
                        d_in[i] / distance
                    }
                }
                FeatherMode::Outer => {
                    if binary[i] {
                        1.0
                    } else if d_out[i] >= distance {
                        0.0
                    } else {
                        1.0 - d_out[i] / distance
                    }
                }
                FeatherMode::Edge => {
                    if binary[i] {
                        if d_in[i] >= eff { 1.0 } else { 0.5 + d_in[i] / distance }
                    } else if d_out[i] >= eff {
                        0.0
                    } else {
                        0.5 - d_out[i] / distance
                    }
                }
            };
            (*out_at) = value * ramp;
        });
        match &mut self.data {
            MaskData::U8(d) => d.iter_mut().zip(&out).for_each(|(v, o)| *v = roundf_to_byte(*o)),
            MaskData::U16(d) => d.iter_mut().zip(&out).for_each(|(v, o)| *v = roundf_to_word(*o)),
            MaskData::F32(d) => d.iter_mut().zip(&out).for_each(|(v, o)| *v = *o),
        }
        Ok(())
    }

    /// `mask_update_with_gradient` (`src/opencv/opencv.cpp`): replaces the weights with the
    /// magnitude of their Sobel gradient, normalized by its maximum.
    ///
    /// OpenCV runs a 3x3 Sobel (`cv::Sobel(..., 1, 0, 3)`) with the default `BORDER_REFLECT_101`
    /// border, so the pixels just outside the frame repeat the second row/column inside it. The
    /// weights are first read as `[0, 1]` floats, whatever the depth, and written back at the
    /// same depth.
    pub fn from_gradient(&mut self) -> Result<f32, String> {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 {
            return Err("the mask is empty".into());
        }
        // The weights as `mask_update_with_gradient` reads them: `v / 255.0f`, `v / 65535.0f`.
        let src: Vec<f32> = match &self.data {
            MaskData::U8(d) => d.iter().map(|&v| f32::from(v) / 255.0).collect(),
            MaskData::U16(d) => d.iter().map(|&v| f32::from(v) / 65535.0).collect(),
            MaskData::F32(d) => d.clone(),
        };
        let (gx, gy) = sobel3_32f(&src, w, h);
        let mut mag = vec![0.0f32; w * h];
        let mut max_mag = 0.0f32;
        crate::parx::simd(|| {
            for i in 0..w * h {
                let m = (gx[i] * gx[i] + gy[i] * gy[i]).sqrt();
                mag[i] = m;
                if m > max_mag {
                    max_mag = m;
                }
            }
        });
        // "Warning: gradient magnitude is zero everywhere": the reference substitutes 1 so the
        // mask becomes all zeroes instead of dividing by zero.
        let divisor = if max_mag == 0.0 { 1.0 } else { max_mag };
        match &mut self.data {
            MaskData::U8(d) => d.iter_mut().zip(&mag).for_each(|(v, m)| *v = (m / divisor * 255.0).round() as u8),
            MaskData::U16(d) => d.iter_mut().zip(&mag).for_each(|(v, m)| *v = (m / divisor * 65535.0).round() as u16),
            MaskData::F32(d) => d.iter_mut().zip(&mag).for_each(|(v, m)| *v = m / divisor),
        }
        Ok(max_mag)
    }

    /// `mask_autostretch`: the mask is turned into a floating image, stretched with the
    /// linked midtones balance and read back at the same depth.
    ///
    /// The stretch itself comes from `astrot-stretch`; the conversion in and out is the engine's
    /// (`mask_to_fits`/`fits_to_mask`), where an 8-bit mask is widened to the 16-bit range
    /// before being processed and narrowed again afterwards.
    pub fn autostretch(&mut self, stretch: impl Fn(&mut [f32], usize, usize)) {
        let (w, h) = (self.width, self.height);
        let mut img = self.to_normalized();
        stretch(&mut img, w, h);
        self.data = Self::from_normalized(w, h, self.bitpix(), &img).map(|m| m.data).unwrap_or(self.data.clone());
    }
}

/// `blend_fits_with_mask`: keep `original` where the mask is zero and `processed`
/// where it is one, with the mask weight as the interpolation factor.
///
/// `mask` holds weights normalized to `[0, 1]`; `channels` are the processed planes
/// and `original` the planes before the operation, both planar and equally sized.
pub fn blend_with_mask(channels: &mut [Vec<f32>], original: &[Vec<f32>], mask: &[f32]) {
    crate::parx::each_mut_zip(&mut (channels)[..], original, |c, o| {
        for i in 0..c.len().min(o.len()).min(mask.len()) {
            let alpha = mask[i];
            if alpha == 1.0 {
                continue;
            }
            c[i] = o[i] + alpha * (c[i] - o[i]);
        }
    });
}

/// `cv::Sobel(src, gx, CV_32F, 1, 0, 3)` and `cv::Sobel(src, gy, CV_32F, 0, 1, 3)` of one float
/// plane with the AVX2 build of OpenCV: the separable filters of three taps, eight lanes a row with
/// a fused multiply-add on the `[1, 2, 1]` taps (`fma(x, 2, left + right)`, and
/// `fma(centre, 2, (up + down) + 0)` in the columns), the scalar tail of each row unfused
/// (`(left + x * 2) + right` by pairs and `2 * x + (left + right)` for an odd last sample,
/// `((up + centre * 2) + down) + 0`), the border mirrored without its edge.
fn sobel3_32f(src: &[f32], w: usize, h: usize) -> (Vec<f32>, Vec<f32>) {
    let rx = |x: i64| -> usize { astrot_cv::smooth::reflect101_pub(x, w) };
    let ry = |y: i64| -> usize { astrot_cv::smooth::reflect101_pub(y, h) };
    let vec_end = w - w % 8;
    // The scalar tail of the row smoothing goes two samples at a time; an odd last sample takes
    // the generic loop, `2 * x + (left + right)`.
    let pair_end = vec_end + (w - vec_end) / 2 * 2;
    // Row passes: the derivative `right - left` and the smoothing `[1, 2, 1]`.
    let mut row_d = vec![0.0f32; w * h];
    let mut row_s = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum2(&mut row_d, &mut row_s, w, |y, d_row, s_row| {
        let src_row = &src[y * w..y * w + w];
        for x in 0..w {
            let (l, c, r) = (src_row[rx(x as i64 - 1)], src_row[x], src_row[rx(x as i64 + 1)]);
            d_row[x] = r - l;
            s_row[x] = if x < vec_end {
                c.mul_add(2.0, l + r)
            } else if x < pair_end {
                (l + c * 2.0) + r
            } else {
                2.0 * c + (l + r)
            };
        }
    });
    let mut gx = vec![0.0f32; w * h];
    let mut gy = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum2(&mut gx, &mut gy, w, |y, gx_row, gy_row| {
        let (up, down) = (ry(y as i64 - 1), ry(y as i64 + 1));
        let rd_u = &row_d[up * w..up * w + w];
        let rd_c = &row_d[y * w..y * w + w];
        let rd_d = &row_d[down * w..down * w + w];
        let rs_u = &row_s[up * w..up * w + w];
        let rs_d = &row_s[down * w..down * w + w];
        for x in 0..w {
            let (u, c, d) = (rd_u[x], rd_c[x], rd_d[x]);
            gx_row[x] = if x < vec_end { c.mul_add(2.0, (u + d) + 0.0) } else { ((u + c * 2.0) + d) + 0.0 };
            gy_row[x] = (rs_d[x] - rs_u[x]) + 0.0;
        }
    });
    (gx, gy)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn ramp(w: usize, h: usize) -> Vec<f32> {
        (0..w * h).map(|i| i as f32 / (w * h - 1) as f32).collect()
    }

    #[test]
    fn rounding_helpers_match_the_reference() {
        assert_eq!(roundf_to_byte(0.4), 0);
        assert_eq!(roundf_to_byte(0.5), 1);
        assert_eq!(roundf_to_byte(254.6), 255);
        assert_eq!(roundf_to_byte(300.0), 255);
        assert_eq!(roundf_to_byte(-3.0), 0);
        assert_eq!(roundf_to_word(65534.9), 65535);
        assert_eq!(roundf_to_word(70000.0), 65535);
    }

    #[test]
    fn creation_from_channel_and_luminance() {
        let data = ramp(4, 4);
        let m8 = Mask::from_channel(4, 4, &data, 8).unwrap();
        assert_eq!(m8.bitpix(), 8);
        assert_eq!(m8.values()[0], 0.0);
        assert_eq!(m8.values()[15], 255.0);
        let m16 = Mask::from_channel(4, 4, &data, 16).unwrap();
        assert_eq!(m16.values()[15], 65535.0);
        let m32 = Mask::from_channel(4, 4, &data, 32).unwrap();
        assert!((m32.values()[7] - data[7]).abs() < 1e-7);
        // Bad depth and bad length are refused.
        assert!(Mask::from_channel(4, 4, &data, 12).is_none());
        assert!(Mask::from_channel(4, 4, &data[..5], 8).is_none());

        // Luminance of three channels, mono falls back to the channel itself (the engine's debug path).
        let r = vec![1.0f32; 16];
        let g = vec![0.5f32; 16];
        let b = vec![0.0f32; 16];
        let lum = Mask::from_luminance(4, 4, &[r.clone(), g.clone(), b.clone()], [0.2126, 0.7152, 0.0722], 32).unwrap();
        assert!((lum.values()[0] - (0.2126 + 0.7152 * 0.5)).abs() < 1e-6);
        let mono = Mask::from_luminance(4, 4, std::slice::from_ref(&r), [0.3, 0.3, 0.4], 32).unwrap();
        assert_eq!(mono.values()[0], 1.0);
        // even and human presets
        let even = Mask::from_luminance_even(4, 4, &[r.clone(), g.clone(), b.clone()], 32).unwrap();
        assert!((even.values()[0] - 0.5).abs() < 1e-6);
        let human = Mask::from_luminance_human(4, 4, &[r, g, b], 32).unwrap();
        assert!((human.values()[0] - (0.2126 + 0.7152 * 0.5)).abs() < 1e-6);
    }

    #[test]
    fn threshold_uses_fractions_below_one() {
        // 16-bit mask, lo/hi given as fractions of 65535 and a feather of 0.1.
        let data = ramp(8, 8);
        let mut m = Mask::from_channel(8, 8, &data, 16).unwrap();
        m.threshold(0.25, 0.75, 0.0).unwrap();
        let v = m.values();
        assert_eq!(v[0], 0.0);
        assert_eq!(v[63], 0.0);
        // 0.25 * 65535 = 16383.75: the first value inside the band is kept at full weight.
        let inside = v.iter().filter(|x| **x > 0.0).count();
        assert!(inside > 0 && inside < 64, "inside={inside}");
        assert!(v.iter().all(|x| *x == 0.0 || *x == 65535.0));
        // Inverted bounds are an argument error with the engine's message.
        let err = m.threshold(0.9, 0.1, 0.0).unwrap_err();
        assert_eq!(err, "Low value must be less than high value, aborting.");
        // A feather wider than the depth range is refused on a 32-bit mask (range is 0..1),
        // while on a 16-bit one the same number is a fraction of 65535 and stays valid.
        assert!(m.threshold(0.1, 0.5, 2.0).is_ok());
        let mut f = Mask::from_channel(8, 8, &data, 32).unwrap();
        assert!(f.threshold(0.1, 0.5, 2.0).is_err());
        // With a feather the band is ramped with a smoothstep, not with a step.
        let mut g = Mask::from_channel(8, 8, &data, 32).unwrap();
        g.threshold(0.3, 0.6, 0.1).unwrap();
        let mid = g.values()[5]; // 5/63 = 0.079, outside the lower feather zone -> 0
        assert_eq!(mid, 0.0);
        let soft = g.values().iter().filter(|x| **x > 0.0 && **x < 1.0).count();
        assert!(soft > 0, "the feather zone must produce intermediate weights");
    }

    #[test]
    fn invert_scale_and_depth_changes_are_lossless() {
        let data: Vec<f32> = (0..16).map(|i| i as f32 / 15.0).collect();
        let mut m = Mask::from_channel(4, 4, &data, 8).unwrap();
        m.invert();
        assert_eq!(m.values()[0], 255.0);
        assert_eq!(m.values()[15], 0.0);
        m.invert();
        assert_eq!(m.values()[0], 0.0);
        m.scale(0.5);
        assert_eq!(m.values()[15], 128.0); // roundf_to_byte(255 * 0.5) = 128
        // 8 -> 16 widens with the (v << 8) | v form: exact round trip back to 8.
        let mut m = Mask::from_channel(4, 4, &data, 8).unwrap();
        let before8 = m.values();
        m.change_bitpix(16).unwrap();
        assert_eq!(m.values()[15], 65535.0);
        m.change_bitpix(8).unwrap();
        assert_eq!(m.values(), before8);
        // 32-bit keeps the exact float values.
        let mut m = Mask::from_channel(4, 4, &data, 32).unwrap();
        m.change_bitpix(8).unwrap();
        m.change_bitpix(32).unwrap();
        assert!((m.values()[15] - 1.0).abs() < 1e-7);
        assert!(m.change_bitpix(7).is_err());
    }

    #[test]
    fn feather_and_blur_behave_like_the_reference() {
        // A filled 8x8 square in the middle of a 16x16 frame, feathered outwards.
        let (w, h) = (16, 16);
        let mut m = Mask::zeroes(w, h, 32).unwrap();
        if let MaskData::F32(d) = &mut m.data {
            for y in 4..12 {
                for x in 4..12 {
                    d[y * w + x] = 1.0;
                }
            }
        }
        let mut f = m.clone();
        f.feather(3.0, FeatherMode::Outer).unwrap();
        let v = f.values();
        // Centre keeps full weight, the pixel just outside the square is partially covered.
        assert_eq!(v[8 * w + 8], 1.0);
        // One pixel outside the square, with a feather of 3: 1 - 1/3.
        let just_out = v[8 * w + 3];
        assert!((just_out - (1.0 - 1.0 / 3.0)).abs() < 1e-3, "just_out={just_out}");
        // Far away it is zero.
        assert_eq!(v[0], 0.0);
        // Inner feather leaves the outside untouched and ramps the inside towards the edge.
        let mut i = m.clone();
        i.feather(3.0, FeatherMode::Inner).unwrap();
        assert_eq!(i.values()[0], 0.0);
        assert!(i.values()[8 * w + 4] < 1.0);
        assert_eq!(i.values()[8 * w + 8], 1.0);
        // Edge mode ramps on both sides of the boundary.
        let mut e = m.clone();
        e.feather(4.0, FeatherMode::Edge).unwrap();
        // Edge mode: 0.5 -/+ d/distance on the two sides of the boundary.
        assert!((e.values()[8 * w + 3] - 0.25).abs() < 1e-3);
        assert!((e.values()[8 * w + 4] - 0.75).abs() < 1e-3);

        // A blur of a hard edge spreads it over about three sigma.
        let mut b = m.clone();
        b.blur(2.0).unwrap();
        let v = b.values();
        assert!(v[8 * w + 8] < 1.0);
        assert!(v[8 * w + 3] > 0.0);
    }

    #[test]
    fn chromaticity_selection_keeps_only_the_matching_colour() {
        let (w, h) = (2, 1);
        // Pixel 0: pure red; pixel 1: pure blue.
        let r = vec![1.0f32, 0.0];
        let g = vec![0.0f32, 0.0];
        let b = vec![0.0f32, 1.0];
        // The centre is the chromaticity to keep: pure red is (1, 0, 0).
        let m = Mask::from_chromaticity_luminance(w, h, &[r, g, b], [1.0, 0.0, 0.0], 0.15, [0.0, 1.0], 0, false, 32).unwrap();
        assert_eq!(m.values()[0], 1.0);
        assert_eq!(m.values()[1], 0.0);
        // The euclidean distance in chromaticity space is what the engine compares: the documented
        // centre (0.6, 0.2, 0.2) is 0.49 away from pure red, so it does not select it.
        let r2 = vec![1.0f32, 0.0];
        let g2 = vec![0.0f32, 0.0];
        let b2 = vec![0.0f32, 1.0];
        let far = Mask::from_chromaticity_luminance(w, h, &[r2, g2, b2], [0.6, 0.2, 0.2], 0.15, [0.0, 1.0], 0, false, 32).unwrap();
        assert_eq!(far.values()[0], 0.0);
        // Inverted selection swaps the two.
        let r = vec![1.0f32, 0.0];
        let g = vec![0.0f32, 0.0];
        let b = vec![0.0f32, 1.0];
        let m = Mask::from_chromaticity_luminance(w, h, &[r, g, b], [1.0, 0.0, 0.0], 0.15, [0.0, 1.0], 0, true, 32).unwrap();
        assert_eq!(m.values()[0], 0.0);
        assert_eq!(m.values()[1], 1.0);
    }

    #[test]
    fn gradient_is_the_normalized_sobel_magnitude() {
        // A hard vertical edge: the gradient is one column of maximum magnitude.
        let (w, h) = (8, 4);
        let vals: Vec<f32> = (0..w * h).map(|i| if i % w < 4 { 0.0 } else { 1.0 }).collect();
        let mut m = Mask::from_normalized(w, h, 32, &vals).unwrap();
        let max = m.from_gradient().unwrap();
        // Sobel dx across a 0/1 step is 4 * 1 = 4.
        assert!((max - 4.0).abs() < 1e-5, "max={max}");
        let v = m.values();
        // Inside the flat areas the gradient is zero, on the edge it is the maximum.
        assert_eq!(v[0], 0.0);
        assert!((v[3].max(v[4]) - 1.0).abs() < 1e-5);
        // A flat mask has no gradient: the reference substitutes a unit maximum.
        let mut flat = Mask::from_normalized(w, h, 8, &vec![0.5f32; w * h]).unwrap();
        assert_eq!(flat.from_gradient().unwrap(), 0.0);
        assert!(flat.values().iter().all(|x| *x == 0.0));
    }

    #[test]
    fn blend_keeps_the_original_where_the_mask_is_zero() {
        let mut processed = vec![vec![1.0f32; 4], vec![1.0f32; 4]];
        let original = vec![vec![0.0f32; 4], vec![0.0f32; 4]];
        let mask = vec![0.0, 0.5, 1.0, 0.25];
        blend_with_mask(&mut processed, &original, &mask);
        assert_eq!(processed[0], vec![0.0, 0.5, 1.0, 0.25]);
        assert_eq!(processed[1], vec![0.0, 0.5, 1.0, 0.25]);
    }

    #[test]
    fn normalized_round_trip_keeps_the_depth_quantization() {
        let vals = vec![0.0f32, 0.001, 0.5, 0.999, 1.0];
        let m = Mask::from_normalized(5, 1, 8, &vals).unwrap();
        let back = m.to_normalized();
        assert_eq!(back[0], 0.0);
        assert_eq!(back[2], 128.0 / 255.0);
        assert_eq!(back[4], 1.0);
        let m = Mask::from_normalized(5, 1, 32, &vals).unwrap();
        assert_eq!(m.to_normalized(), vals);
        assert!(Mask::from_normalized(5, 1, 8, &[0.0, 1.0]).is_none());
    }
}
