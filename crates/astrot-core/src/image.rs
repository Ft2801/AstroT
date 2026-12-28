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
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use crate::{Error, Metadata, Rect, Result, Samples};

/// Largest accepted width/height (protects against hostile headers allocating terabytes).
pub const MAX_DIMENSION: usize = 1 << 20;
/// Largest accepted number of channels (FITS cubes beyond this are rejected).
pub const MAX_CHANNELS: usize = 64;

/// A planar 32-bit float image.
///
/// Layout: `data[c * width * height + y * width + x]`.
/// Invariant (enforced by every constructor): `width, height ≥ 1`,
/// `1 ≤ channels ≤ MAX_CHANNELS` and `data.len() == width * height * channels`.
/// Because the invariant holds, indexing with in-range coordinates never panics.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    width: usize,
    height: usize,
    channels: usize,
    /// Shared by the copies of the image until one of them changes.
    data: Samples,
    /// Header cards, properties, ICC profile and processing history.
    pub meta: Metadata,
}

fn check_dims(width: usize, height: usize, channels: usize) -> Result<usize> {
    let err = |reason| Err(Error::InvalidDimensions { width, height, channels, reason });
    if width == 0 || height == 0 {
        return err("width and height must be at least 1");
    }
    if channels == 0 || channels > MAX_CHANNELS {
        return err("channel count out of range");
    }
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return err("dimension exceeds MAX_DIMENSION");
    }
    match width.checked_mul(height).and_then(|p| p.checked_mul(channels)) {
        Some(n) => Ok(n),
        None => err("pixel count overflows usize"),
    }
}

impl Image {
    /// A black image.
    pub fn new(width: usize, height: usize, channels: usize) -> Result<Self> {
        let n = check_dims(width, height, channels)?;
        Ok(Self { width, height, channels, data: vec![0.0; n].into(), meta: Metadata::default() })
    }

    /// An image filled with `value`.
    pub fn filled(width: usize, height: usize, channels: usize, value: f32) -> Result<Self> {
        let n = check_dims(width, height, channels)?;
        Ok(Self { width, height, channels, data: vec![value; n].into(), meta: Metadata::default() })
    }

    /// Wrap planar data (`[plane0 | plane1 | …]`).
    pub fn from_planar(width: usize, height: usize, channels: usize, data: Vec<f32>) -> Result<Self> {
        Self::from_samples(width, height, channels, data.into())
    }

    /// Wrap planar samples other copies may hold.
    pub fn from_samples(width: usize, height: usize, channels: usize, data: Samples) -> Result<Self> {
        let n = check_dims(width, height, channels)?;
        if data.len() != n {
            return Err(Error::InvalidDimensions { width, height, channels, reason: "data length does not match width*height*channels" });
        }
        Ok(Self { width, height, channels, data, meta: Metadata::default() })
    }

    /// Build from interleaved data (`RGBRGB…`, the interleaved layout of the reference suite and numpy).
    pub fn from_interleaved(width: usize, height: usize, channels: usize, src: &[f32]) -> Result<Self> {
        let n = check_dims(width, height, channels)?;
        if src.len() != n {
            return Err(Error::InvalidDimensions { width, height, channels, reason: "data length does not match width*height*channels" });
        }
        let np = width * height;
        let mut data = vec![0.0f32; n];
        let threads = crate::host::cores().min(32);
        let per = np.div_ceil((threads / channels).max(1)).max(1 << 16);
        if np <= per || threads <= 1 {
            for (c, plane) in data.chunks_exact_mut(np).enumerate() {
                for (i, px) in plane.iter_mut().enumerate() {
                    *px = src[i * channels + c];
                }
            }
        } else {
            std::thread::scope(|scope| {
                for (c, plane) in data.chunks_exact_mut(np).enumerate() {
                    for (k, block) in plane.chunks_mut(per).enumerate() {
                        scope.spawn(move || {
                            let first = k * per;
                            for (j, px) in block.iter_mut().enumerate() {
                                *px = src[(first + j) * channels + c];
                            }
                        });
                    }
                }
            });
        }
        Ok(Self { width, height, channels, data: data.into(), meta: Metadata::default() })
    }

    /// Copy out as interleaved data.
    pub fn to_interleaved(&self) -> Vec<f32> {
        let np = self.pixel_count();
        let ch = self.channels;
        let mut out = vec![0.0f32; self.data.len()];
        if np == 0 || ch == 0 {
            return out;
        }
        // Large frames are copied on every core: blocks of pixels, each writing its own part of
        // the output.
        let threads = crate::host::cores().min(32);
        let per = np.div_ceil(threads).max(1 << 16);
        let data = &self.data;
        std::thread::scope(|scope| {
            for (k, block) in out.chunks_mut(per * ch).enumerate() {
                scope.spawn(move || {
                    let first = k * per;
                    for (j, px) in block.chunks_exact_mut(ch).enumerate() {
                        let i = first + j;
                        for (c, v) in px.iter_mut().enumerate() {
                            *v = data[c * np + i];
                        }
                    }
                });
            }
        });
        out
    }

    #[inline]
    pub fn width(&self) -> usize {
        self.width
    }
    #[inline]
    pub fn height(&self) -> usize {
        self.height
    }
    #[inline]
    pub fn channels(&self) -> usize {
        self.channels
    }
    /// Pixels per plane (`width * height`).
    #[inline]
    pub fn pixel_count(&self) -> usize {
        self.width * self.height
    }
    /// `true` for 3-channel images.
    #[inline]
    pub fn is_rgb(&self) -> bool {
        self.channels == 3
    }

    /// All samples, planar.
    #[inline]
    pub fn data(&self) -> &[f32] {
        &self.data
    }
    /// All samples, planar, mutable.
    #[inline]
    pub fn data_mut(&mut self) -> &mut [f32] {
        &mut self.data
    }
    /// Consume the image, returning its planar buffer.
    pub fn into_data(self) -> Vec<f32> {
        self.data.into_vec()
    }
    /// Consume the image, returning its samples as its copies share them.
    pub fn into_samples(self) -> Samples {
        self.data
    }
    /// The samples as the copies of the image share them.
    pub fn samples(&self) -> &Samples {
        &self.data
    }

    /// One channel plane. Returns `None` when `c >= channels`.
    pub fn plane(&self, c: usize) -> Option<&[f32]> {
        let np = self.pixel_count();
        self.data.get(c * np..(c + 1) * np)
    }
    /// One channel plane, mutable.
    pub fn plane_mut(&mut self, c: usize) -> Option<&mut [f32]> {
        let np = self.pixel_count();
        self.data.get_mut(c * np..(c + 1) * np)
    }
    /// Iterate over planes.
    pub fn planes(&self) -> std::slice::ChunksExact<'_, f32> {
        let np = self.pixel_count().max(1);
        self.data.chunks_exact(np)
    }
    /// Iterate over planes, mutable.
    pub fn planes_mut(&mut self) -> std::slice::ChunksExactMut<'_, f32> {
        let np = self.pixel_count().max(1);
        self.data.chunks_exact_mut(np)
    }
    /// Mutable access to the first three planes at once (for RGB kernels).
    pub fn rgb_planes_mut(&mut self) -> Option<[&mut [f32]; 3]> {
        if self.channels < 3 {
            return None;
        }
        let np = self.pixel_count();
        let (r, rest) = self.data.split_at_mut(np);
        let (g, rest) = rest.split_at_mut(np);
        let b = rest.get_mut(..np)?;
        Some([r, g, b])
    }

    /// Sample at `(x, y, c)`; `None` when out of range.
    #[inline]
    pub fn get(&self, x: usize, y: usize, c: usize) -> Option<f32> {
        if x >= self.width || y >= self.height || c >= self.channels {
            return None;
        }
        self.data.get(c * self.pixel_count() + y * self.width + x).copied()
    }

    /// Write a sample; returns `false` when out of range.
    #[inline]
    pub fn set(&mut self, x: usize, y: usize, c: usize, v: f32) -> bool {
        if x >= self.width || y >= self.height || c >= self.channels {
            return false;
        }
        let idx = c * self.pixel_count() + y * self.width + x;
        match self.data.get_mut(idx) {
            Some(p) => {
                *p = v;
                true
            }
            None => false,
        }
    }

    /// Apply `f` to every sample.
    pub fn map_inplace(&mut self, f: impl Fn(f32) -> f32 + Sync) {
        self.data.map(f);
    }

    /// Replace pixel data and geometry, keeping metadata.
    pub fn replace_data(&mut self, width: usize, height: usize, channels: usize, data: Vec<f32>) -> Result<()> {
        let n = check_dims(width, height, channels)?;
        if data.len() != n {
            return Err(Error::InvalidDimensions { width, height, channels, reason: "data length does not match width*height*channels" });
        }
        self.width = width;
        self.height = height;
        self.channels = channels;
        self.data = data.into();
        Ok(())
    }

    /// New image with the same metadata but different pixels/geometry.
    pub fn with_data(&self, width: usize, height: usize, channels: usize, data: Vec<f32>) -> Result<Self> {
        let mut out = Self::from_planar(width, height, channels, data)?;
        out.meta = self.meta.clone();
        Ok(out)
    }

    /// Copy of a sub-rectangle (all channels).
    pub fn sub_image(&self, r: Rect) -> Result<Self> {
        r.check_inside(self.width, self.height)?;
        let np = self.pixel_count();
        let mut data = Vec::with_capacity(r.area() * self.channels);
        for c in 0..self.channels {
            let base = c * np;
            for y in r.y..r.y + r.height {
                let row = base + y * self.width;
                data.extend_from_slice(&self.data[row + r.x..row + r.x + r.width]);
            }
        }
        self.with_data(r.width, r.height, self.channels, data)
    }

    /// Minimum and maximum over all samples, ignoring NaN. `None` if all NaN.
    pub fn min_max(&self) -> Option<(f32, f32)> {
        use rayon::prelude::*;
        let scan = |block: &[f32]| {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for &v in block {
                if v < lo {
                    lo = v;
                }
                if v > hi {
                    hi = v;
                }
            }
            (lo, hi)
        };
        // on every core; between equal extremes the earlier block wins, as in one pass
        let (lo, hi) = self
            .data
            .par_chunks(1 << 16)
            .map(scan)
            .reduce(|| (f32::INFINITY, f32::NEG_INFINITY), |a, b| (if b.0 < a.0 { b.0 } else { a.0 }, if b.1 > a.1 { b.1 } else { a.1 }));
        (lo <= hi).then_some((lo, hi))
    }

    /// Clamp every sample to `[0, 1]` and replace NaN by 0 (the engine's "sanitise" step).
    pub fn clamp01(&mut self) {
        self.map_inplace(|v| if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_dims() {
        assert!(Image::new(0, 4, 1).is_err());
        assert!(Image::new(4, 4, 0).is_err());
        assert!(Image::new(4, 4, MAX_CHANNELS + 1).is_err());
        assert!(Image::new(usize::MAX, 2, 1).is_err());
        assert!(Image::from_planar(2, 2, 1, vec![0.0; 3]).is_err());
    }

    #[test]
    fn interleave_roundtrip() {
        let src: Vec<f32> = (0..24).map(|v| v as f32).collect();
        let img = Image::from_interleaved(4, 2, 3, &src).unwrap();
        assert_eq!(img.plane(0).unwrap()[..3], [0.0, 3.0, 6.0]);
        assert_eq!(img.plane(2).unwrap()[0], 2.0);
        assert_eq!(img.to_interleaved(), src);
        assert_eq!(img.get(1, 0, 1), Some(4.0));
        assert_eq!(img.get(4, 0, 0), None);
    }

    #[test]
    fn sub_image_copies_rect() {
        let data: Vec<f32> = (0..20).map(|v| v as f32).collect();
        let img = Image::from_planar(5, 4, 1, data).unwrap();
        let sub = img.sub_image(Rect::new(1, 2, 3, 2)).unwrap();
        assert_eq!(sub.data(), &[11.0, 12.0, 13.0, 16.0, 17.0, 18.0]);
        assert!(img.sub_image(Rect::new(3, 0, 3, 1)).is_err());
    }

    #[test]
    fn rgb_planes_split() {
        let mut img = Image::new(2, 2, 3).unwrap();
        let [r, _g, b] = img.rgb_planes_mut().unwrap();
        r[0] = 1.0;
        b[3] = 2.0;
        assert_eq!(img.get(0, 0, 0), Some(1.0));
        assert_eq!(img.get(1, 1, 2), Some(2.0));
        assert!(Image::new(2, 2, 1).unwrap().rgb_planes_mut().is_none());
    }
}
