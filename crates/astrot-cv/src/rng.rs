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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

//! `cv::RNG`: the multiply-with-carry generator of `opencv2/core/operations.hpp`.

/// OpenCV's random number generator state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rng {
    pub state: u64,
}

/// `CV_RNG_COEFF`.
const COEFF: u64 = 4_164_903_690;

impl Rng {
    /// `RNG(uint64 state)`: a zero state is replaced with `0xffffffff`.
    pub fn new(state: u64) -> Self {
        Self { state: if state != 0 { state } else { 0xffff_ffff } }
    }

    /// `RNG::next`: `state = (uint64)(unsigned)state * COEFF + (unsigned)(state >> 32)`.
    pub fn next_u32(&mut self) -> u32 {
        self.state = u64::from(self.state as u32) * COEFF + (self.state >> 32);
        self.state as u32
    }

    /// `RNG::uniform(int a, int b)`: `a == b ? a : (int)(next() % (b - a) + a)`.
    pub fn uniform(&mut self, a: i32, b: i32) -> i32 {
        if a == b {
            return a;
        }
        (self.next_u32() % (b.wrapping_sub(a) as u32)).wrapping_add(a as u32) as i32
    }

    /// `RNG::operator float()`: `next() * 2^-32`.
    pub fn f32(&mut self) -> f32 {
        self.next_u32() as f32 * 2.328_306_4e-10f32
    }

    /// `RNG::operator double()`: `next() * 2^-32`.
    pub fn f64(&mut self) -> f64 {
        self.next_u32() as f64 * 2.328_306_436_538_696_3e-10f64
    }

    /// `RNG::gaussian(double sigma)` - Marsaglia/Tsang Ziggurat N(0,1) via
    /// `randn_0_1_32f`, returned as `float * sigma`.
    pub fn gaussian(&mut self, sigma: f64) -> f64 {
        f64::from(randn_0_1_1f(self)) * sigma
    }
}

/// OpenCV `randn_0_1_32f` for a single float. Mirrors rand.cpp exactly,
/// including the `int hz = (int)temp; temp = RNG_NEXT(temp);` order: `hz` is
/// the low 32 bits of the CURRENT state, then the state advances.
fn randn_0_1_1f(rng: &mut Rng) -> f32 {
    const R: f32 = 3.44262; // start of the right tail
    const RNG_FLT: f32 = f32::from_bits(0x2F80_0000); // 2^-32
    let (kn, wn, fn_) = ziggurat_tables();
    let mut temp = rng.state;
    let x;
    loop {
        let hz = temp as u32 as i32;
        temp = rng_next(temp);
        let iz = (hz & 127) as usize;
        let xx = hz as f32 * wn[iz];
        if hz.unsigned_abs() < kn[iz] {
            x = xx;
            break;
        }
        if iz == 0 {
            // Base strip: rejection with the exponential tail.
            // x = -log(u + FLT_MIN) * 0.2904764 (0.2904764 = 1/r), y likewise.
            let mut xa;
            loop {
                let u = (temp as u32) as f32 * RNG_FLT;
                temp = rng_next(temp);
                let v = (temp as u32) as f32 * RNG_FLT;
                temp = rng_next(temp);
                // C: (float)(-std::log(u + FLT_MIN) * 0.2904764) - double math.
                xa = (-(f64::from(u) + f64::from(f32::MIN_POSITIVE)).ln() * 0.2904764) as f32;
                // C: (float)-std::log(v + FLT_MIN).
                let ya = (-(f64::from(v) + f64::from(f32::MIN_POSITIVE)).ln()) as f32;
                if ya + ya >= xa * xa {
                    break;
                }
            }
            x = if hz > 0 { R + xa } else { -R - xa };
            break;
        }
        let y = (temp as u32) as f32 * RNG_FLT;
        temp = rng_next(temp);
        // C: fn[iz] + y*(fn[iz-1]-fn[iz]) (float) < std::exp(-.5*x*x) (double).
        let lhs = f64::from(fn_[iz] + y * (fn_[iz - 1] - fn_[iz]));
        let x64 = f64::from(xx);
        if lhs < (-0.5 * x64 * x64).exp() {
            x = xx;
            break;
        }
    }
    rng.state = temp;
    x
}

#[inline(always)]
fn rng_next(t: u64) -> u64 {
    u64::from(t as u32) * COEFF + (t >> 32)
}

/// Lazily-built kn/wn/fn tables, bit-identical to rand.cpp's static init.
fn ziggurat_tables() -> (&'static [u32; 128], &'static [f32; 128], &'static [f32; 128]) {
    use std::sync::OnceLock;
    static TABLES: OnceLock<([u32; 128], [f32; 128], [f32; 128])> = OnceLock::new();
    let (kn, wn, fn_) = TABLES.get_or_init(|| {
        let mut kn = [0u32; 128];
        let mut wn = [0f32; 128];
        let mut fn_ = [0f32; 128];
        let m1: f64 = 2147483648.0;
        let mut dn: f64 = 3.442619855899;
        let mut tn = dn;
        let vn: f64 = 9.91256303526217e-3;
        let q = vn / (-0.5 * dn * dn).exp();
        kn[0] = ((dn / q) * m1) as u32;
        kn[1] = 0;
        wn[0] = (q / m1) as f32;
        wn[127] = (dn / m1) as f32;
        fn_[0] = 1.0;
        fn_[127] = (-0.5 * dn * dn).exp() as f32;
        for i in (1..127).rev() {
            dn = (-2.0 * (vn / dn + (-0.5 * dn * dn).exp()).ln()).sqrt();
            kn[i + 1] = ((dn / tn) * m1) as u32;
            tn = dn;
            fn_[i] = (-0.5 * dn * dn).exp() as f32;
            wn[i] = (dn / m1) as f32;
        }
        (kn, wn, fn_)
    });
    (kn, wn, fn_)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ransac_seed_sequence() {
        // RNG((uint64)-1): first outputs computed by hand from the recurrence.
        let mut r = Rng::new(u64::MAX);
        let s0 = u64::from(u32::MAX) * COEFF + u64::from(u32::MAX);
        assert_eq!(r.next_u32(), s0 as u32);
        assert_eq!(r.state, s0);
        let mut z = Rng::new(0);
        assert_eq!(z.state, 0xffff_ffff);
        assert_eq!(z.uniform(3, 3), 3);
        let v = z.uniform(0, 10);
        assert!((0..10).contains(&v));
    }
}
