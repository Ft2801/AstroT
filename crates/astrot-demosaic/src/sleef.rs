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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

#![allow(clippy::excessive_precision)]

use crate::{cmax, cmin};

const L2UF: f32 = 0.693_145_751_953_125;
const L2LF: f32 = 1.428_606_765_330_187_045e-6;
/// `R_LN2f` (1.4426950408889634...f, the same float as `LOG2_E`).
const R_LN2F: f32 = std::f32::consts::LOG2_E;

#[inline]
fn mlaf(x: f32, y: f32, z: f32) -> f32 {
    x * y + z
}

fn ilogbp1f(d: f32) -> i32 {
    let m = d < 5.421_010_862_427_522e-20;
    let d = if m { 1.844_674_407_370_955_2e19 * d } else { d };
    let q = ((d.to_bits() as i32) >> 23) & 0xff;
    if m { q - (64 + 0x7e) } else { q - 0x7e }
}

fn ldexpkf(x: f32, q: i32) -> f32 {
    let mut m = q >> 31;
    m = (((m + q) >> 6) - m) << 4;
    let q = q - (m << 2);
    let mut u = f32::from_bits(((m + 0x7f) as u32) << 23);
    u = u * u;
    let x = x * u * u;
    let u = f32::from_bits(((q + 0x7f) as u32) << 23);
    x * u
}

/// SLEEF `xlogf`.
#[allow(clippy::approx_constant)] // 0.7071 is SLEEF's literal, not 1/sqrt(2)
pub fn xlogf(d: f32) -> f32 {
    let e = ilogbp1f(d * 0.7071);
    let m = ldexpkf(d, -e);
    let mut x = (m - 1.0) / (m + 1.0);
    let x2 = x * x;
    let mut t = 0.237_159_967_422_485_351_562_5f32;
    t = mlaf(t, x2, 0.285_279_005_765_914_916_992_188);
    t = mlaf(t, x2, 0.400_005_519_390_106_201_171_875);
    t = mlaf(t, x2, 0.666_666_567_325_592_041_015_625);
    t = mlaf(t, x2, 2.0);
    // 0.693147180559945286226764f is the float `LN_2`.
    x = x * t + std::f32::consts::LN_2 * e as f32;
    if d.is_infinite() && d > 0.0 {
        x = f32::INFINITY;
    }
    if d < 0.0 {
        x = f32::NAN;
    }
    if d == 0.0 {
        x = f32::NEG_INFINITY;
    }
    x
}

/// SLEEF `xexpf`.
pub fn xexpf(d: f32) -> f32 {
    if d <= -104.0 {
        return 0.0;
    }
    let q = (d * R_LN2F).round_ties_even() as i32;
    let mut s = mlaf(q as f32, -L2UF, d);
    s = mlaf(q as f32, -L2LF, s);
    let mut u = 0.001_363_246_468_827_128_410_339_36f32;
    u = mlaf(u, s, 0.008_365_969_173_610_210_418_701_17);
    u = mlaf(u, s, 0.041_671_082_377_433_776_855_468_8);
    u = mlaf(u, s, 0.166_665_524_244_308_471_679_688);
    u = mlaf(u, s, 0.499_999_850_988_388_061_523_438);
    u = mlaf(s, mlaf(s, u, 1.0), 1.0);
    ldexpkf(u, q)
}

/// librtprocess `median(std::array<float, 9>)` sorting network.
pub fn median9(mut a: [f32; 9]) -> f32 {
    let sort2 = |a: &mut [f32; 9], i: usize, j: usize| {
        let tmp = cmin(a[i], a[j]);
        a[j] = cmax(a[i], a[j]);
        a[i] = tmp;
    };
    sort2(&mut a, 1, 2);
    sort2(&mut a, 4, 5);
    sort2(&mut a, 7, 8);
    sort2(&mut a, 0, 1);
    sort2(&mut a, 3, 4);
    sort2(&mut a, 6, 7);
    sort2(&mut a, 1, 2);
    sort2(&mut a, 4, 5);
    let mut tmp = cmin(a[7], a[8]);
    a[8] = cmax(a[7], a[8]);
    a[3] = cmax(a[0], a[3]);
    a[5] = cmin(a[5], a[8]);
    a[7] = cmax(a[4], tmp);
    tmp = cmin(a[4], tmp);
    a[6] = cmax(a[3], a[6]);
    a[4] = cmax(a[1], tmp);
    a[2] = cmin(a[2], a[5]);
    a[4] = cmin(a[4], a[7]);
    tmp = cmin(a[4], a[2]);
    a[2] = cmax(a[4], a[2]);
    a[4] = cmax(a[6], tmp);
    cmin(a[4], a[2])
}

/// `LUTf` with a float index: linear interpolation between entries; `clip_below` and
/// `clip_above` return the end entries outside the table, otherwise the end segments are
/// extrapolated.
#[derive(Debug, Clone)]
pub struct Lut {
    pub data: Vec<f32>,
    pub clip_below: bool,
    pub clip_above: bool,
}

impl Lut {
    pub fn new(data: Vec<f32>) -> Self {
        Self { data, clip_below: true, clip_above: true }
    }

    #[inline]
    pub fn at(&self, index: f32) -> f32 {
        let upper = self.data.len() - 1;
        let maxs = upper as i32 - 1;
        let mut idx = index as i32;
        if index < 0.0 {
            if self.clip_below {
                return self.data[0];
            }
            idx = 0;
        } else if idx > maxs {
            if self.clip_above {
                return self.data[upper];
            }
            idx = maxs;
        }
        let idx = idx.max(0) as usize;
        let diff = index - idx as f32;
        let p1 = self.data[idx];
        let p2 = self.data[idx + 1] - p1;
        p1 + p2 * diff
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_log_accuracy() {
        for v in [0.001f32, 0.1, 0.5, 1.0, 2.0, 10.0, 1000.0] {
            let l = xlogf(v);
            assert!((l - v.ln()).abs() <= 2e-6 * v.ln().abs().max(1.0), "{v}: {l}");
            let e = xexpf(l);
            assert!((e - v).abs() <= 4e-6 * v, "{v}: {e}");
        }
        assert_eq!(xexpf(-200.0), 0.0);
        assert_eq!(xlogf(0.0), f32::NEG_INFINITY);
    }

    #[test]
    fn median_network() {
        let m = median9([9.0, 1.0, 8.0, 2.0, 7.0, 3.0, 6.0, 4.0, 5.0]);
        assert_eq!(m, 5.0);
        let m = median9([1.0, 1.0, 1.0, 5.0, 5.0, 5.0, 2.0, 2.0, 2.0]);
        assert_eq!(m, 2.0);
    }
}
