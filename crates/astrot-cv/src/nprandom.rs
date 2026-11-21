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
// This file reproduces the behaviour of the legacy random generator of NumPy
// (numpy/random/src/mt19937 and legacy-distributions.c, BSD-3-Clause,
// Copyright (c) 2005-2024 NumPy Developers), which implements the Mersenne
// Twister of M. Matsumoto and T. Nishimura.
// -----------------------------------------------------------------------------

//! `numpy.random.RandomState`: the Mersenne Twister seeded the legacy way and the polar method
//! of its `normal`, so that a seeded draw gives the numbers NumPy gives.

const N: usize = 624;
const M: usize = 397;

/// The state of `RandomState`, with the second normal deviate it keeps for the next call.
#[derive(Debug, Clone)]
pub struct RandomState {
    key: [u32; N],
    pos: usize,
    gauss: Option<f64>,
}

impl RandomState {
    /// `RandomState(seed)` with an integer seed (`mt19937_seed`).
    pub fn new(seed: u32) -> Self {
        let mut key = [0u32; N];
        let mut s = seed;
        for (pos, k) in key.iter_mut().enumerate() {
            *k = s;
            s = 1_812_433_253u32.wrapping_mul(s ^ (s >> 30)).wrapping_add(pos as u32 + 1);
        }
        Self { key, pos: N, gauss: None }
    }

    fn generate(&mut self) {
        const UPPER: u32 = 0x8000_0000;
        const LOWER: u32 = 0x7fff_ffff;
        const MATRIX_A: u32 = 0x9908_b0df;
        for i in 0..N {
            let y = (self.key[i] & UPPER) | (self.key[(i + 1) % N] & LOWER);
            let mut v = self.key[(i + M) % N] ^ (y >> 1);
            if y & 1 != 0 {
                v ^= MATRIX_A;
            }
            self.key[i] = v;
        }
        self.pos = 0;
    }

    /// `mt19937_next32`: the next tempered word.
    pub fn next_u32(&mut self) -> u32 {
        if self.pos == N {
            self.generate();
        }
        let mut y = self.key[self.pos];
        self.pos += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// `legacy_double`: 53 random bits in [0, 1).
    pub fn next_f64(&mut self) -> f64 {
        let a = self.next_u32() >> 5;
        let b = self.next_u32() >> 6;
        (f64::from(a) * 67_108_864.0 + f64::from(b)) / 9_007_199_254_740_992.0
    }

    /// `legacy_gauss`: the polar method, the second deviate kept for the next call.
    pub fn gauss(&mut self) -> f64 {
        if let Some(g) = self.gauss.take() {
            return g;
        }
        loop {
            let x1 = 2.0 * self.next_f64() - 1.0;
            let x2 = 2.0 * self.next_f64() - 1.0;
            let r2 = x1 * x1 + x2 * x2;
            if r2 < 1.0 && r2 != 0.0 {
                let f = (-2.0 * r2.ln() / r2).sqrt();
                self.gauss = Some(f * x1);
                return f * x2;
            }
        }
    }

    /// `RandomState.normal(loc, scale, size)` drawn in order.
    pub fn normal(&mut self, loc: f64, scale: f64, size: usize) -> Vec<f64> {
        (0..size).map(|_| loc + scale * self.gauss()).collect()
    }
}

/// `np.random.default_rng(seed)`: the PCG64 generator seeded through `SeedSequence`, with the
/// draws of `Generator.random` and `Generator.integers` (int64, the 32-bit Lemire path when the
/// range fits in 32 bits).
#[derive(Debug, Clone)]
pub struct Generator {
    state: u128,
    inc: u128,
    has_u32: bool,
    u32_buf: u32,
}

const PCG_MULT: u128 = 0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645;

/// `SeedSequence(seed).generate_state(n_words32)` for a non-negative integer seed.
fn seed_sequence_state(seed: u64, n_words: usize) -> Vec<u32> {
    const INIT_A: u32 = 0x43b0_d7e5;
    const MULT_A: u32 = 0x931e_8875;
    const INIT_B: u32 = 0x8b51_f9dd;
    const MULT_B: u32 = 0x58f3_8ded;
    const MIX_MULT_L: u32 = 0xca01_f9dd;
    const MIX_MULT_R: u32 = 0x4973_f715;
    const XSHIFT: u32 = 16;
    // `_coerce_to_uint32_array`: the 32-bit words of the integer, least significant first.
    let mut entropy = vec![seed as u32];
    if seed >> 32 != 0 {
        entropy.push((seed >> 32) as u32);
    }
    let mut hash_const = INIT_A;
    let hashmix = |value: u32, hc: &mut u32| -> u32 {
        let mut v = value ^ *hc;
        *hc = hc.wrapping_mul(MULT_A);
        v = v.wrapping_mul(*hc);
        v ^ (v >> XSHIFT)
    };
    let mix = |x: u32, y: u32| -> u32 {
        let r = MIX_MULT_L.wrapping_mul(x).wrapping_sub(MIX_MULT_R.wrapping_mul(y));
        r ^ (r >> XSHIFT)
    };
    let mut pool = [0u32; 4];
    for (i, slot) in pool.iter_mut().enumerate() {
        let v = entropy.get(i).copied().unwrap_or(0);
        *slot = hashmix(v, &mut hash_const);
    }
    for i_src in 0..4 {
        for i_dst in 0..4 {
            if i_src != i_dst {
                let h = hashmix(pool[i_src], &mut hash_const);
                pool[i_dst] = mix(pool[i_dst], h);
            }
        }
    }
    for &e in entropy.iter().skip(4) {
        for i_dst in 0..4 {
            let h = hashmix(e, &mut hash_const);
            pool[i_dst] = mix(pool[i_dst], h);
        }
    }
    let mut hc = INIT_B;
    (0..n_words)
        .map(|i| {
            let mut v = pool[i % 4] ^ hc;
            hc = hc.wrapping_mul(MULT_B);
            v = v.wrapping_mul(hc);
            v ^ (v >> XSHIFT)
        })
        .collect()
}

impl Generator {
    /// `np.random.default_rng(seed)` for a non-negative integer seed.
    pub fn new(seed: u64) -> Self {
        let w = seed_sequence_state(seed, 8);
        let word = |k: usize| u64::from(w[2 * k]) | (u64::from(w[2 * k + 1]) << 32);
        let initstate = (u128::from(word(0)) << 64) | u128::from(word(1));
        let initseq = (u128::from(word(2)) << 64) | u128::from(word(3));
        let mut g = Self { state: 0, inc: (initseq << 1) | 1, has_u32: false, u32_buf: 0 };
        g.step();
        g.state = g.state.wrapping_add(initstate);
        g.step();
        g
    }

    fn step(&mut self) {
        self.state = self.state.wrapping_mul(PCG_MULT).wrapping_add(self.inc);
    }

    /// The next 64 bits (XSL-RR output of the advanced state).
    pub fn next_u64(&mut self) -> u64 {
        self.step();
        let hi = (self.state >> 64) as u64;
        let lo = self.state as u64;
        (hi ^ lo).rotate_right((self.state >> 122) as u32)
    }

    /// The next 32 bits: the low half of a 64-bit draw, then its high half.
    pub fn next_u32(&mut self) -> u32 {
        if self.has_u32 {
            self.has_u32 = false;
            return self.u32_buf;
        }
        let v = self.next_u64();
        self.has_u32 = true;
        self.u32_buf = (v >> 32) as u32;
        v as u32
    }

    /// `Generator.random()`: 53 random bits over `2^53`.
    pub fn random(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }

    /// `Generator.integers(low, high)` (high excluded) of int64.
    pub fn integers(&mut self, low: i64, high: i64) -> i64 {
        let rng = (high - low - 1) as u64;
        if rng == 0 {
            return low;
        }
        if rng <= u64::from(u32::MAX) {
            if rng == u64::from(u32::MAX) {
                return low + i64::from(self.next_u32());
            }
            let rng = rng as u32;
            let excl = rng.wrapping_add(1);
            let mut m = u64::from(self.next_u32()) * u64::from(excl);
            let mut leftover = m as u32;
            if leftover < excl {
                let threshold = (u32::MAX - rng) % excl;
                while leftover < threshold {
                    m = u64::from(self.next_u32()) * u64::from(excl);
                    leftover = m as u32;
                }
            }
            return low + (m >> 32) as i64;
        }
        // 64-bit Lemire with the 128-bit product.
        if rng == u64::MAX {
            return low.wrapping_add(self.next_u64() as i64);
        }
        let excl = rng + 1;
        let mut m = u128::from(self.next_u64()) * u128::from(excl);
        let mut leftover = m as u64;
        if leftover < excl {
            let threshold = (u64::MAX - rng) % excl;
            while leftover < threshold {
                m = u128::from(self.next_u64()) * u128::from(excl);
                leftover = m as u64;
            }
        }
        low + (m >> 64) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `np.random.default_rng(1)` and `(9)`: bounded integers on the 32 and 64-bit paths, doubles.
    #[test]
    fn the_default_generator_is_the_one_of_numpy() {
        let mut r = Generator::new(1);
        let a: Vec<i64> = (0..3).map(|_| r.integers(0, 480)).collect();
        assert_eq!(a, [227, 245, 362]);
        assert_eq!([r.integers(0, 640), r.integers(0, 640)], [608, 22]);
        assert_eq!(r.random().to_bits(), 0x3fee_5b56_15da_558d);
        assert_eq!(r.random().to_bits(), 0x3fd3_f50b_e80f_f35c);
        assert_eq!(r.integers(0, 7), 1);
        let mut r = Generator::new(9);
        assert_eq!([r.integers(0, 123_456_789_012), r.integers(0, 123_456_789_012)], [107_438_172_362, 35_409_531_667]);
        assert_eq!(r.random().to_bits(), 0x3fe3_4cfd_5963_a8d4);
    }

    /// The first numbers of `np.random.RandomState(42)`: `randint(0, 2**32)` words and `normal()`.
    #[test]
    fn the_seeded_stream_is_the_one_of_numpy() {
        let mut r = RandomState::new(42);
        // `randint(0, 2**31)` masks the first word with 0x7fffffff.
        assert_eq!(r.next_u32() & 0x7fff_ffff, 1_608_637_542);
        let mut r = RandomState::new(42);
        let n = r.normal(0.0, 1.0, 3);
        // 0x1.fca2a28a9307cp-2, -0x1.1b2a505de052ap-3, 0x1.4b9dd50245e68p-1 bit for bit.
        assert_eq!(
            n.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            vec![0x3FDF_CA2A_28A9_307C, 0xBFC1_B2A5_05DE_052A, 0x3FE4_B9DD_5024_5E68]
        );
    }
}
