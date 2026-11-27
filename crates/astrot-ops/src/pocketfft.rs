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
// This file is derived from pocketfft (https://github.com/mreineck/pocketfft),
// Copyright (C) 2010-2022 Max-Planck-Society, Martin Reinecke, licensed under
// the BSD-3-Clause license; the algorithms descend from FFTPACK by Paul N.
// Swarztrauber.  Ported to Rust by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The single precision transforms of pocketfft, operation by operation: the twiddles in
//! double precision rounded to single, the factors of 8, 4, 2 and the odd primes in the same
//! order, the same butterflies, in single or double precision. `numpy.fft` runs the double
//! precision transform on every axis and rounds each result to the type of the array;
//! `scipy.fft` keeps single precision.
#![allow(clippy::excessive_precision)]

/// The floating point types of the transforms.
pub trait Real:
    Copy
    + Default
    + PartialEq
    + std::fmt::Debug
    + Send
    + Sync
    + std::ops::Add<Output = Self>
    + std::ops::Sub<Output = Self>
    + std::ops::Mul<Output = Self>
    + std::ops::Neg<Output = Self>
    + std::ops::AddAssign
    + std::ops::SubAssign
{
    /// One.
    const ONE: Self;
    /// Zero.
    const ZERO: Self;
    /// The value rounded from double precision.
    fn from_f64(x: f64) -> Self;
}

impl Real for f32 {
    const ONE: Self = 1.0;
    const ZERO: Self = 0.0;
    #[inline]
    fn from_f64(x: f64) -> Self {
        x as f32
    }
}

impl Real for f64 {
    const ONE: Self = 1.0;
    const ZERO: Self = 0.0;
    #[inline]
    fn from_f64(x: f64) -> Self {
        x
    }
}

/// A complex sample.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cx<T> {
    /// The real part.
    pub r: T,
    /// The imaginary part.
    pub i: T,
}

/// A single precision complex sample.
pub type C32 = Cx<f32>;
/// A double precision complex sample.
pub type C64 = Cx<f64>;

impl<T: Real> Cx<T> {
    /// A sample from its parts.
    pub const fn new(r: T, i: T) -> Self {
        Self { r, i }
    }
    #[inline]
    fn add(self, o: Self) -> Self {
        Self::new(self.r + o.r, self.i + o.i)
    }
    #[inline]
    fn sub(self, o: Self) -> Self {
        Self::new(self.r - o.r, self.i - o.i)
    }
    #[inline]
    fn scale(self, f: T) -> Self {
        Self::new(self.r * f, self.i * f)
    }
}

/// `PM(a, b, c, d)`: `a = c + d`, `b = c - d`.
#[inline]
fn pm<T: Real>(c: Cx<T>, d: Cx<T>) -> (Cx<T>, Cx<T>) {
    (c.add(d), c.sub(d))
}

/// `special_mul<fwd>`: the product by the twiddle, conjugated going forward.
#[inline]
fn smul<T: Real, const FWD: bool>(v: Cx<T>, w: Cx<T>) -> Cx<T> {
    if FWD { Cx::new(v.r * w.r + v.i * w.i, v.i * w.r - v.r * w.i) } else { Cx::new(v.r * w.r - v.i * w.i, v.r * w.i + v.i * w.r) }
}

/// `ROTX90<fwd>`.
#[inline]
fn rot90<T: Real, const FWD: bool>(a: Cx<T>) -> Cx<T> {
    if FWD { Cx::new(a.i, -a.r) } else { Cx::new(-a.i, a.r) }
}

const HSQT2: f64 = 0.707_106_781_186_547_524_400_844_362_104_849;

#[inline]
fn rot45<T: Real, const FWD: bool>(a: Cx<T>) -> Cx<T> {
    let h = T::from_f64(HSQT2);
    if FWD { Cx::new(h * (a.r + a.i), h * (a.i - a.r)) } else { Cx::new(h * (a.r - a.i), h * (a.i + a.r)) }
}

#[inline]
fn rot135<T: Real, const FWD: bool>(a: Cx<T>) -> Cx<T> {
    let h = T::from_f64(HSQT2);
    if FWD { Cx::new(h * (a.i - a.r), h * (-a.r - a.i)) } else { Cx::new(h * (-a.r - a.i), h * (a.r - a.i)) }
}

/// `sincos_2pibyn`: the roots of unity of `n` in double precision, from two short tables.
pub(crate) struct SinCos {
    n: usize,
    mask: usize,
    shift: usize,
    v1: Vec<(f64, f64)>,
    v2: Vec<(f64, f64)>,
}

impl SinCos {
    fn calc(x: usize, n: usize, ang: f64) -> (f64, f64) {
        let mut x = x << 3;
        let f = |v: usize| v as f64 * ang;
        if x < 4 * n {
            if x < 2 * n {
                if x < n {
                    return (f(x).cos(), f(x).sin());
                }
                return (f(2 * n - x).sin(), f(2 * n - x).cos());
            }
            x -= 2 * n;
            if x < n {
                return (-f(x).sin(), f(x).cos());
            }
            return (-f(2 * n - x).cos(), f(2 * n - x).sin());
        }
        x = 8 * n - x;
        if x < 2 * n {
            if x < n {
                return (f(x).cos(), -f(x).sin());
            }
            return (f(2 * n - x).sin(), -f(2 * n - x).cos());
        }
        x -= 2 * n;
        if x < n {
            return (-f(x).sin(), -f(x).cos());
        }
        (-f(2 * n - x).cos(), -f(2 * n - x).sin())
    }

    /// The roots of a build where `long double` is `double` (MSVC: NumPy).
    pub(crate) fn new(n: usize) -> Self {
        Self::with_ang(n, 0.25 * std::f64::consts::PI / n as f64)
    }

    /// The roots of a mingw build (SciPy's ducc0): `0.25L * pi / n` in the 80-bit
    /// `long double`, rounded to double.
    pub(crate) fn new_ducc(n: usize) -> Self {
        Self::with_ang(n, ang80(n))
    }

    fn with_ang(n: usize, ang: f64) -> Self {
        let nval = (n + 2) / 2;
        let mut shift = 1;
        while (1usize << shift) * (1usize << shift) < nval {
            shift += 1;
        }
        let mask = (1usize << shift) - 1;
        let mut v1 = vec![(1.0, 0.0); mask + 1];
        for (i, v) in v1.iter_mut().enumerate().skip(1) {
            *v = Self::calc(i, n, ang);
        }
        let mut v2 = vec![(1.0, 0.0); nval.div_ceil(mask + 1)];
        for (i, v) in v2.iter_mut().enumerate().skip(1) {
            *v = Self::calc(i * (mask + 1), n, ang);
        }
        Self { n, mask, shift, v1, v2 }
    }

    /// The root `idx` rounded to single precision.
    pub(crate) fn at<T: Real>(&self, idx: usize) -> Cx<T> {
        let (flip, idx) = if 2 * idx <= self.n { (false, idx) } else { (true, self.n - idx) };
        let (x1, x2) = (self.v1[idx & self.mask], self.v2[idx >> self.shift]);
        let r = T::from_f64(x1.0 * x2.0 - x1.1 * x2.1);
        let i = T::from_f64(x1.0 * x2.1 + x1.1 * x2.0);
        Cx::new(r, if flip { -i } else { i })
    }
}

/// The cosines and sines of the odd prime butterflies, as the literals of the passes.
fn prime_tw(p: usize) -> &'static [(f64, f64)] {
    match p {
        3 => &[(-0.5, 0.866_025_403_784_438_646_763_723_170_752_936_2)],
        5 => &[
            (0.309_016_994_374_947_424_102_293_417_182_819_1, 0.951_056_516_295_153_572_116_439_333_379_382_1),
            (-0.809_016_994_374_947_424_102_293_417_182_819_1, 0.587_785_252_292_473_129_168_705_954_639_072_8),
        ],
        7 => &[
            (0.623_489_801_858_733_530_525_004_884_004_239_8, 0.781_831_482_468_029_808_708_444_526_674_057_8),
            (-0.222_520_933_956_314_404_288_902_564_496_794_8, 0.974_927_912_181_823_607_018_131_682_993_931_2),
            (-0.900_968_867_902_419_126_236_102_319_507_445_1, 0.433_883_739_117_558_120_475_768_332_848_359),
        ],
        _ => &[
            (0.841_253_532_831_181_168_861_811_648_919_367_7, 0.540_640_817_455_597_582_107_635_954_318_691_7),
            (0.415_415_013_001_886_425_529_274_149_229_623_2, 0.909_631_995_354_518_371_411_715_383_079_028_5),
            (-0.142_314_838_273_285_140_443_792_668_616_369_7, 0.989_821_441_880_932_732_376_092_037_776_718_8),
            (-0.654_860_733_945_285_064_056_925_072_466_293_6, 0.755_749_574_354_258_283_774_035_843_972_344_4),
            (-0.959_492_973_614_497_389_890_368_057_066_327_7, 0.281_732_556_841_429_697_711_417_915_346_616_9),
        ],
    }
}

#[derive(Debug)]
struct Fact<T> {
    fct: usize,
    tw: Vec<Cx<T>>,
    tws: Vec<Cx<T>>,
}

/// The factors of a complex length: the eights, the fours, a two moved to the front, the odd
/// primes.
fn cfft_factors(length: usize) -> Vec<usize> {
    let mut fct = Vec::new();
    if length > 1 {
        let mut len = length;
        while len & 7 == 0 {
            fct.push(8);
            len >>= 3;
        }
        while len & 3 == 0 {
            fct.push(4);
            len >>= 2;
        }
        if len & 1 == 0 {
            len >>= 1;
            fct.push(2);
            let last = fct.len() - 1;
            fct.swap(0, last);
        }
        let mut d = 3;
        while d * d <= len {
            while len % d == 0 {
                fct.push(d);
                len /= d;
            }
            d += 2;
        }
        if len > 1 {
            fct.push(len);
        }
    }
    fct
}

/// `cfftp`: the complex transform of one length, factor by factor.
#[derive(Debug)]
pub struct Cfftp<T> {
    length: usize,
    fact: Vec<Fact<T>>,
}

impl<T: Real> Cfftp<T> {
    /// The plan of a length, with its factors and twiddles.
    pub fn new(length: usize) -> Self {
        assert!(length > 0, "zero-length FFT requested");
        let fct = cfft_factors(length);
        Self::with_roots(length, &SinCos::new(length), 1, fct)
    }

    /// The plan of SciPy's ducc0, with its roots.
    pub fn new_ducc(length: usize) -> Self {
        Self::with_roots(length, &SinCos::new_ducc(length), 1, cfft_factors(length))
    }

    /// The plan of a length on the roots of a multiple of it (`rfct` roots apart).
    fn with_roots(length: usize, twiddle: &SinCos, rfct: usize, fct: Vec<usize>) -> Self {
        let mut l1 = 1;
        let fact = fct
            .into_iter()
            .map(|ip| {
                let ido = length / (l1 * ip);
                let mut tw = vec![Cx::default(); (ip - 1) * (ido - 1)];
                for j in 1..ip {
                    for i in 1..ido {
                        tw[(j - 1) * (ido - 1) + i - 1] = twiddle.at(rfct * j * l1 * i);
                    }
                }
                let tws = if ip > 11 { (0..ip).map(|j| twiddle.at(rfct * j * l1 * ido)).collect() } else { Vec::new() };
                l1 *= ip;
                Fact { fct: ip, tw, tws }
            })
            .collect();
        Self { length, fact }
    }

    /// `exec`: the transform in place, scaled by `fct`.
    pub fn exec(&self, c: &mut [Cx<T>], fct: T, fwd: bool) {
        if fwd { self.pass_all::<true>(c, fct) } else { self.pass_all::<false>(c, fct) }
    }

    fn pass_all<const FWD: bool>(&self, c: &mut [Cx<T>], fct: T) {
        let n = self.length;
        if n == 1 {
            c[0] = c[0].scale(fct);
            return;
        }
        let mut ch = vec![Cx::default(); n];
        // `in_c`: the data is in `c` (p1 == c)
        let mut in_c = true;
        let mut l1 = 1;
        for f in &self.fact {
            let ip = f.fct;
            let l2 = ip * l1;
            let ido = n / l2;
            let (src, dst): (&mut [Cx<T>], &mut [Cx<T>]) = if in_c { (&mut *c, &mut ch[..]) } else { (&mut ch[..], &mut *c) };
            match ip {
                4 => pass4::<T, FWD>(ido, l1, src, dst, &f.tw),
                8 => pass8::<T, FWD>(ido, l1, src, dst, &f.tw),
                2 => pass2::<T, FWD>(ido, l1, src, dst, &f.tw),
                3 | 5 | 7 | 11 => pass_odd::<T, FWD>(ido, ip, l1, src, dst, &f.tw),
                _ => {
                    passg::<T, FWD>(ido, ip, l1, src, dst, &f.tw, &f.tws);
                    // the result is back in the source
                    in_c = !in_c;
                }
            }
            in_c = !in_c;
            l1 = l2;
        }
        if !in_c {
            if fct != T::ONE {
                for (a, b) in c.iter_mut().zip(&ch) {
                    *a = b.scale(fct);
                }
            } else {
                c.copy_from_slice(&ch);
            }
        } else if fct != T::ONE {
            for a in c.iter_mut() {
                *a = a.scale(fct);
            }
        }
    }
}

fn pass2<T: Real, const FWD: bool>(ido: usize, l1: usize, cc: &[Cx<T>], ch: &mut [Cx<T>], wa: &[Cx<T>]) {
    let cci = |a: usize, b: usize, c: usize| cc[a + ido * (b + 2 * c)];
    let chi = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    for k in 0..l1 {
        ch[chi(0, k, 0)] = cci(0, 0, k).add(cci(0, 1, k));
        ch[chi(0, k, 1)] = cci(0, 0, k).sub(cci(0, 1, k));
        for i in 1..ido {
            ch[chi(i, k, 0)] = cci(i, 0, k).add(cci(i, 1, k));
            ch[chi(i, k, 1)] = smul::<T, FWD>(cci(i, 0, k).sub(cci(i, 1, k)), wa[i - 1]);
        }
    }
}

fn pass4<T: Real, const FWD: bool>(ido: usize, l1: usize, cc: &[Cx<T>], ch: &mut [Cx<T>], wa: &[Cx<T>]) {
    let cci = |a: usize, b: usize, c: usize| cc[a + ido * (b + 4 * c)];
    let chi = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let w = |x: usize, i: usize| wa[i - 1 + x * (ido - 1)];
    for k in 0..l1 {
        {
            let (t2, t1) = pm(cci(0, 0, k), cci(0, 2, k));
            let (t3, t4) = pm(cci(0, 1, k), cci(0, 3, k));
            let t4 = rot90::<T, FWD>(t4);
            let (a, b) = pm(t2, t3);
            ch[chi(0, k, 0)] = a;
            ch[chi(0, k, 2)] = b;
            let (a, b) = pm(t1, t4);
            ch[chi(0, k, 1)] = a;
            ch[chi(0, k, 3)] = b;
        }
        for i in 1..ido {
            let (t2, t1) = pm(cci(i, 0, k), cci(i, 2, k));
            let (t3, t4) = pm(cci(i, 1, k), cci(i, 3, k));
            let t4 = rot90::<T, FWD>(t4);
            ch[chi(i, k, 0)] = t2.add(t3);
            ch[chi(i, k, 1)] = smul::<T, FWD>(t1.add(t4), w(0, i));
            ch[chi(i, k, 2)] = smul::<T, FWD>(t2.sub(t3), w(1, i));
            ch[chi(i, k, 3)] = smul::<T, FWD>(t1.sub(t4), w(2, i));
        }
    }
}

fn pass8<T: Real, const FWD: bool>(ido: usize, l1: usize, cc: &[Cx<T>], ch: &mut [Cx<T>], wa: &[Cx<T>]) {
    let cci = |a: usize, b: usize, c: usize| cc[a + ido * (b + 8 * c)];
    let chi = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let w = |x: usize, i: usize| wa[i - 1 + x * (ido - 1)];
    for k in 0..l1 {
        {
            let (a1, a5) = pm(cci(0, 1, k), cci(0, 5, k));
            let (a3, a7) = pm(cci(0, 3, k), cci(0, 7, k));
            let (a1, a3) = pm(a1, a3);
            let a3 = rot90::<T, FWD>(a3);
            let a7 = rot90::<T, FWD>(a7);
            let (a5, a7) = pm(a5, a7);
            let a5 = rot45::<T, FWD>(a5);
            let a7 = rot135::<T, FWD>(a7);
            let (a0, a4) = pm(cci(0, 0, k), cci(0, 4, k));
            let (a2, a6) = pm(cci(0, 2, k), cci(0, 6, k));
            let (x, y) = pm(a0.add(a2), a1);
            ch[chi(0, k, 0)] = x;
            ch[chi(0, k, 4)] = y;
            let (x, y) = pm(a0.sub(a2), a3);
            ch[chi(0, k, 2)] = x;
            ch[chi(0, k, 6)] = y;
            let a6 = rot90::<T, FWD>(a6);
            let (x, y) = pm(a4.add(a6), a5);
            ch[chi(0, k, 1)] = x;
            ch[chi(0, k, 5)] = y;
            let (x, y) = pm(a4.sub(a6), a7);
            ch[chi(0, k, 3)] = x;
            ch[chi(0, k, 7)] = y;
        }
        for i in 1..ido {
            let (a1, a5) = pm(cci(i, 1, k), cci(i, 5, k));
            let (a3, a7) = pm(cci(i, 3, k), cci(i, 7, k));
            let a7 = rot90::<T, FWD>(a7);
            let (a1, a3) = pm(a1, a3);
            let a3 = rot90::<T, FWD>(a3);
            let (a5, a7) = pm(a5, a7);
            let a5 = rot45::<T, FWD>(a5);
            let a7 = rot135::<T, FWD>(a7);
            let (a0, a4) = pm(cci(i, 0, k), cci(i, 4, k));
            let (a2, a6) = pm(cci(i, 2, k), cci(i, 6, k));
            let (a0, a2) = pm(a0, a2);
            ch[chi(i, k, 0)] = a0.add(a1);
            ch[chi(i, k, 4)] = smul::<T, FWD>(a0.sub(a1), w(3, i));
            ch[chi(i, k, 2)] = smul::<T, FWD>(a2.add(a3), w(1, i));
            ch[chi(i, k, 6)] = smul::<T, FWD>(a2.sub(a3), w(5, i));
            let a6 = rot90::<T, FWD>(a6);
            let (a4, a6) = pm(a4, a6);
            ch[chi(i, k, 1)] = smul::<T, FWD>(a4.add(a5), w(0, i));
            ch[chi(i, k, 5)] = smul::<T, FWD>(a4.sub(a5), w(4, i));
            ch[chi(i, k, 3)] = smul::<T, FWD>(a6.add(a7), w(2, i));
            ch[chi(i, k, 7)] = smul::<T, FWD>(a6.sub(a7), w(6, i));
        }
    }
}

/// `pass3`, `pass5`, `pass7` and `pass11`: the sums and differences of the mirrored inputs,
/// then for every output pair the cosine terms added left to right and the sine terms as the
/// macros of the passes write them.
fn pass_odd<T: Real, const FWD: bool>(ido: usize, p: usize, l1: usize, cc: &[Cx<T>], ch: &mut [Cx<T>], wa: &[Cx<T>]) {
    let h = (p - 1) / 2;
    let tw: Vec<(T, T)> = prime_tw(p).iter().map(|&(r, i)| (T::from_f64(r), if FWD { -T::from_f64(i) } else { T::from_f64(i) })).collect();
    // the coefficients of the output `u` (1..=h) on the term `j` (1..=h)
    let coef = |u: usize, j: usize| {
        let k = (u * j) % p;
        if k <= h {
            tw[k - 1]
        } else {
            let (r, i) = tw[p - k - 1];
            (r, -i)
        }
    };
    let cci = |a: usize, b: usize, c: usize| cc[a + ido * (b + p * c)];
    let chi = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let w = |x: usize, i: usize| wa[i - 1 + x * (ido - 1)];
    let mut s = [Cx::default(); 5];
    let mut d = [Cx::default(); 5];
    for k in 0..l1 {
        for i in 0..ido {
            let t0 = cci(i, 0, k);
            for j in 1..=h {
                (s[j - 1], d[j - 1]) = pm(cci(i, j, k), cci(i, p - j, k));
            }
            let mut sum = t0;
            for v in &s[..h] {
                sum = sum.add(*v);
            }
            ch[chi(i, k, 0)] = sum;
            for u in 1..=h {
                let (mut car, mut cai) = (t0.r, t0.i);
                let (c1, _) = coef(u, 1);
                // the first sine term starts the sum
                let (_, y1) = coef(u, 1);
                car += c1 * s[0].r;
                cai += c1 * s[0].i;
                let mut cbi = y1 * d[0].r;
                let mut cbr = y1 * d[0].i;
                for j in 2..=h {
                    let (x, y) = coef(u, j);
                    car += x * s[j - 1].r;
                    cai += x * s[j - 1].i;
                    cbi += y * d[j - 1].r;
                    cbr += y * d[j - 1].i;
                }
                let ca = Cx::new(car, cai);
                let cb = Cx::new(-cbr, cbi);
                let (x, y) = pm(ca, cb);
                if i == 0 {
                    ch[chi(0, k, u)] = x;
                    ch[chi(0, k, p - u)] = y;
                } else {
                    ch[chi(i, k, u)] = smul::<T, FWD>(x, w(u - 1, i));
                    ch[chi(i, k, p - u)] = smul::<T, FWD>(y, w(p - u - 1, i));
                }
            }
        }
    }
}

/// `passg`: a factor without its own butterfly; the result is left in `cc`.
fn passg<T: Real, const FWD: bool>(ido: usize, ip: usize, l1: usize, cc: &mut [Cx<T>], ch: &mut [Cx<T>], wa: &[Cx<T>], csarr: &[Cx<T>]) {
    let cdim = ip;
    let ipph = ip.div_ceil(2);
    let idl1 = ido * l1;
    let chi = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let cci = |a: usize, b: usize, c: usize| a + ido * (b + cdim * c);
    let mut wal = vec![Cx::new(T::ONE, T::ZERO); ip];
    for i in 1..ip {
        wal[i] = Cx::new(csarr[i].r, if FWD { -csarr[i].i } else { csarr[i].i });
    }
    for k in 0..l1 {
        for i in 0..ido {
            ch[chi(i, k, 0)] = cc[cci(i, 0, k)];
        }
    }
    let (mut j, mut jc) = (1, ip - 1);
    while j < ipph {
        for k in 0..l1 {
            for i in 0..ido {
                let (a, b) = pm(cc[cci(i, j, k)], cc[cci(i, jc, k)]);
                ch[chi(i, k, j)] = a;
                ch[chi(i, k, jc)] = b;
            }
        }
        j += 1;
        jc -= 1;
    }
    for k in 0..l1 {
        for i in 0..ido {
            let mut tmp = ch[chi(i, k, 0)];
            for j in 1..ipph {
                tmp = tmp.add(ch[chi(i, k, j)]);
            }
            cc[chi(i, k, 0)] = tmp;
        }
    }
    let (mut l, mut lc) = (1, ip - 1);
    while l < ipph {
        for ik in 0..idl1 {
            let c2 = |b: usize| ch[ik + idl1 * b];
            cc[ik + idl1 * l] =
                Cx::new(c2(0).r + wal[l].r * c2(1).r + wal[2 * l].r * c2(2).r, c2(0).i + wal[l].r * c2(1).i + wal[2 * l].r * c2(2).i);
            cc[ik + idl1 * lc] =
                Cx::new(-wal[l].i * c2(ip - 1).i - wal[2 * l].i * c2(ip - 2).i, wal[l].i * c2(ip - 1).r + wal[2 * l].i * c2(ip - 2).r);
        }
        let mut iwal = 2 * l;
        let (mut j, mut jc) = (3, ip - 3);
        while j + 1 < ipph {
            iwal += l;
            if iwal > ip {
                iwal -= ip;
            }
            let xw = wal[iwal];
            iwal += l;
            if iwal > ip {
                iwal -= ip;
            }
            let xw2 = wal[iwal];
            for ik in 0..idl1 {
                let c2 = |b: usize| ch[ik + idl1 * b];
                let a = &mut cc[ik + idl1 * l];
                a.r += c2(j).r * xw.r + c2(j + 1).r * xw2.r;
                a.i += c2(j).i * xw.r + c2(j + 1).i * xw2.r;
                let b = &mut cc[ik + idl1 * lc];
                b.r -= c2(jc).i * xw.i + c2(jc - 1).i * xw2.i;
                b.i += c2(jc).r * xw.i + c2(jc - 1).r * xw2.i;
            }
            j += 2;
            jc -= 2;
        }
        while j < ipph {
            iwal += l;
            if iwal > ip {
                iwal -= ip;
            }
            let xw = wal[iwal];
            for ik in 0..idl1 {
                let c2 = |b: usize| ch[ik + idl1 * b];
                let a = &mut cc[ik + idl1 * l];
                a.r += c2(j).r * xw.r;
                a.i += c2(j).i * xw.r;
                let b = &mut cc[ik + idl1 * lc];
                b.r -= c2(jc).i * xw.i;
                b.i += c2(jc).r * xw.i;
            }
            j += 1;
            jc -= 1;
        }
        l += 1;
        lc -= 1;
    }
    let (mut j, mut jc) = (1, ip - 1);
    while j < ipph {
        if ido == 1 {
            for ik in 0..idl1 {
                let (a, b) = pm(cc[ik + idl1 * j], cc[ik + idl1 * jc]);
                cc[ik + idl1 * j] = a;
                cc[ik + idl1 * jc] = b;
            }
        } else {
            for k in 0..l1 {
                let (a, b) = pm(cc[chi(0, k, j)], cc[chi(0, k, jc)]);
                cc[chi(0, k, j)] = a;
                cc[chi(0, k, jc)] = b;
                for i in 1..ido {
                    let (x1, x2) = pm(cc[chi(i, k, j)], cc[chi(i, k, jc)]);
                    cc[chi(i, k, j)] = smul::<T, FWD>(x1, wa[(j - 1) * (ido - 1) + i - 1]);
                    cc[chi(i, k, jc)] = smul::<T, FWD>(x2, wa[(jc - 1) * (ido - 1) + i - 1]);
                }
            }
        }
        j += 1;
        jc -= 1;
    }
}

/// The transform of a plane of `h` rows of `w` samples in the precision of `T` (`ifft2`
/// with `fwd == false`, scaled by `1 / (w h)`): the rows first, then the columns.
pub fn fft2<T: Real>(data: &mut [Cx<T>], w: usize, h: usize, fwd: bool) {
    let row = Cfftp::new(w);
    let fr = if fwd { T::ONE } else { T::from_f64(1.0 / w as f64) };
    crate::parx::chunks_mut_enum(data, w, |_, line| row.exec(line, fr, fwd));
    let col = Cfftp::new(h);
    let fc = if fwd { T::ONE } else { T::from_f64(1.0 / h as f64) };
    by_columns(data, w, h, |_, line| col.exec(line, fc, fwd));
}

/// `numpy.fft.fft2` / `ifft2` of a complex64 plane. Going forward the factor is the integer
/// `1` and numpy picks the double precision loop: every axis is transformed in double
/// precision and rounded to single. Going back the factor is a float32 `1 / n` and the single
/// precision loop runs.
pub fn numpy_fft2(data: &mut [C32], w: usize, h: usize, fwd: bool) {
    if !fwd {
        // `fct = reciprocal(n, dtype=float32)` on each axis
        let row = Cfftp::<f32>::new(w);
        let col = Cfftp::<f32>::new(h);
        let (fr, fc) = (1.0f32 / w as f32, 1.0f32 / h as f32);
        crate::parx::chunks_mut_enum(data, w, |_, line| row.exec(line, fr, false));
        by_columns(data, w, h, |_, line| col.exec(line, fc, false));
        return;
    }
    let row = Cfftp::<f64>::new(w);
    let col = Cfftp::<f64>::new(h);
    let wide = |line: &mut [C32], plan: &Cfftp<f64>| {
        let mut d: Vec<C64> = line.iter().map(|v| C64::new(f64::from(v.r), f64::from(v.i))).collect();
        plan.exec(&mut d, 1.0, true);
        for (a, b) in line.iter_mut().zip(&d) {
            *a = C32::new(b.r as f32, b.i as f32);
        }
    };
    crate::parx::chunks_mut_enum(data, w, |_, line| wide(line, &row));
    by_columns(data, w, h, |_, line| wide(line, &col));
}

/// Runs `f` on every column of a plane of `h` rows of `w` samples.
fn by_columns<T: Real>(data: &mut [Cx<T>], w: usize, h: usize, f: impl Fn(usize, &mut [Cx<T>]) + Sync + Send) {
    let mut t = vec![Cx::<T>::default(); w * h];
    crate::parx::chunks_mut_enum(&mut t[..], h, |x, line| {
        for (y, v) in line.iter_mut().enumerate() {
            *v = data[y * w + x];
        }
        f(x, line);
    });
    crate::parx::chunks_mut_enum(data, w, |y, line| {
        for (x, v) in line.iter_mut().enumerate() {
            *v = t[x * h + y];
        }
    });
}

// ---- SciPy: ducc0 -------------------------------------------------------------------------

/// `Thigh(0.25L * pi / n)` of a mingw build: pi in the 64-bit mantissa of the x87 `long double`,
/// the quotient rounded to 64 bits, then to double.
fn ang80(n: usize) -> f64 {
    // pi * 2^62 rounded to 64 bits; 0.25 pi = M * 2^-64
    const M: u128 = 0xC90F_DAA2_2168_C235;
    let n = n as u128;
    let num = M << 64;
    let (q, r) = (num / n, num % n);
    let bits = 128 - q.leading_zeros();
    let mut shift = bits - 64;
    let mut keep = q >> shift;
    let rest = q & ((1u128 << shift) - 1);
    let half = 1u128 << (shift - 1);
    if rest > half || (rest == half && (r != 0 || keep & 1 == 1)) {
        keep += 1;
        if keep >> 64 != 0 {
            keep >>= 1;
            shift += 1;
        }
    }
    // the value is keep * 2^(shift - 128); round the 64 bits to 53
    let mut k2 = keep >> 11;
    let rem = keep & 0x7FF;
    if rem > 0x400 || (rem == 0x400 && k2 & 1 == 1) {
        k2 += 1;
    }
    k2 as f64 * 2f64.powi(shift as i32 - 128 + 11)
}

/// `cfftp_vecpass<4>`: a pass of four on the whole length, then the four quarters as transforms
/// of their own on the roots of the whole length, the outputs interleaved.
struct VecPass<T> {
    ip: usize,
    tw4: Vec<Cx<T>>,
    sub: Cfftp<T>,
}

impl<T: Real> VecPass<T> {
    fn new(ip: usize) -> Self {
        let roots = SinCos::new_ducc(ip);
        let m = ip / 4;
        let mut tw4 = vec![Cx::default(); 3 * (m - 1)];
        for j in 1..4 {
            for i in 1..m {
                tw4[(j - 1) * (m - 1) + i - 1] = roots.at(j * i);
            }
        }
        Self { ip, tw4, sub: Cfftp::with_roots(m, &roots, 4, cfft_factors(m)) }
    }

    fn exec(&self, c: &mut [Cx<T>], fct: T, fwd: bool) {
        let m = self.ip / 4;
        let mut res = vec![Cx::default(); self.ip];
        if fwd {
            pass4::<T, true>(m, 1, c, &mut res, &self.tw4);
        } else {
            pass4::<T, false>(m, 1, c, &mut res, &self.tw4);
        }
        for lane in res.chunks_exact_mut(m) {
            self.sub.exec(lane, T::ONE, fwd);
        }
        for i in 0..m {
            for j in 0..4 {
                c[i * 4 + j] = res[j * m + i];
            }
        }
        if fct != T::ONE {
            for v in c.iter_mut() {
                *v = v.scale(fct);
            }
        }
    }
}

/// The complex plan ducc0 runs on a line: the vectorised one or the plain one.
enum CPlan<T> {
    Plain(Cfftp<T>),
    Vec(VecPass<T>),
}

impl<T: Real> CPlan<T> {
    fn new(n: usize, vectorize: bool) -> Self {
        if vectorize && n > 300 && n <= 100_000 && n % 4 == 0 { Self::Vec(VecPass::new(n)) } else { Self::Plain(Cfftp::new_ducc(n)) }
    }
    fn exec(&self, c: &mut [Cx<T>], fct: T, fwd: bool) {
        match self {
            Self::Plain(p) => p.exec(c, fct, fwd),
            Self::Vec(p) => p.exec(c, fct, fwd),
        }
    }
}

/// `MULPM(a, b, c, d, e, f)`: `a = c e + d f`, `b = c f - d e`.
#[inline]
fn mulpm<T: Real>(c: T, d: T, e: T, f: T) -> (T, T) {
    (c * e + d * f, c * f - d * e)
}

#[inline]
fn pmr<T: Real>(c: T, d: T) -> (T, T) {
    (c + d, c - d)
}

/// `POCKETFFT_REARRANGE`: `(rx, ix, ry, iy) = (rx + ry, ix + iy, ix - iy, ry - rx)`.
#[inline]
fn rearrange<T: Real>(rx: T, ix: T, ry: T, iy: T) -> (T, T, T, T) {
    (rx + ry, ix + iy, ix - iy, ry - rx)
}

#[derive(Debug)]
struct RPass<T> {
    ip: usize,
    l1: usize,
    ido: usize,
    wa: Vec<T>,
}

/// The real transform of ducc0 (`rfftp2` .. `rfftp5` in a multipass) for lengths whose
/// factors are 2, 3 and 5.
#[derive(Debug)]
pub struct Rfftp<T> {
    n: usize,
    passes: Vec<RPass<T>>,
    /// `rfftp_complexify`: the roots of the length and the complex plan of half of it.
    complexify: Option<(Vec<Cx<T>>, Cfftp<T>)>,
}

/// A complex length ducc0 runs with the passes here: factors of the hard-coded passes, or
/// below 110 for the generic one (larger primes go to Bluestein).
fn ducc_cfft_supported(n: usize) -> bool {
    n <= 10_000 && cfft_factors(n).iter().all(|&f| matches!(f, 2 | 3 | 4 | 5 | 7 | 8 | 11) || f < 110)
}

impl<T: Real> Rfftp<T> {
    /// The plan of a length, or `None` when ducc0 would take another path (a factor above 5,
    /// or a length past 10000 that it runs as a complex transform).
    pub fn new_ducc(n: usize) -> Option<Self> {
        if n == 0 {
            return None;
        }
        let mut fct = Vec::new();
        let mut len = n;
        while len & 3 == 0 {
            fct.push(4);
            len >>= 2;
        }
        if len & 1 == 0 {
            len >>= 1;
            fct.push(2);
            let last = fct.len() - 1;
            fct.swap(0, last);
        }
        let mut d = 3;
        while d * d <= len {
            while len % d == 0 {
                fct.push(d);
                len /= d;
            }
            d += 2;
        }
        if len > 1 {
            fct.push(len);
        }
        // rfftpass::make_pass: an even length past 1000 goes through the complex transform of its
        // half when it is past 10000 or has a factor above 5
        if n > 1000 && n % 2 == 0 && (n > 10_000 || fct.iter().any(|&f| f > 5)) {
            if !ducc_cfft_supported(n / 2) {
                return None;
            }
            let roots = SinCos::new_ducc(n);
            let w: Vec<Cx<T>> = (0..n / 2).map(|i| roots.at(i)).collect();
            return Some(Self { n, passes: Vec::new(), complexify: Some((w, Cfftp::new_ducc(n / 2))) });
        }
        if fct.iter().any(|&f| f > 5) {
            return None;
        }
        let roots = SinCos::new_ducc(n);
        let mut l1 = 1;
        let passes = fct
            .into_iter()
            .map(|ip| {
                let ido = n / (ip * l1);
                let mut wa = vec![T::ZERO; (ip - 1) * (ido.max(1) - 1)];
                for j in 1..ip {
                    for i in 1..=(ido - 1) / 2 {
                        let v: Cx<T> = roots.at(j * l1 * i);
                        wa[(j - 1) * (ido - 1) + 2 * i - 2] = v.r;
                        wa[(j - 1) * (ido - 1) + 2 * i - 1] = v.i;
                    }
                }
                let p = RPass { ip, l1, ido, wa };
                l1 *= ip;
                p
            })
            .collect();
        Some(Self { n, passes, complexify: None })
    }

    /// `rfftp_complexify::exec_`: the real transform of an even length from the complex one of
    /// its half, the halves recombined with the roots of the length.
    fn exec_complexify(&self, c: &mut [T], fwd: bool) {
        let Some((w, plan)) = &self.complexify else { return };
        let n = self.n;
        let half = lit::<T>(0.5);
        let mut z: Vec<Cx<T>> = c.chunks_exact(2).map(|p| Cx::new(p[0], p[1])).collect();
        if fwd {
            plan.exec(&mut z, T::ONE, true);
            let mut r = vec![T::ZERO; n];
            r[0] = z[0].r + z[0].i;
            let (mut i, mut xi) = (1usize, n / 2 - 1);
            while i <= xi {
                // xe = res[i] + conj(res[xi]); xo = (res[i].i + res[xi].i, res[xi].r - res[i].r) * conj(w[i])
                let xe = Cx::new(z[i].r + z[xi].r, z[i].i - z[xi].i);
                let a = Cx::new(z[i].i + z[xi].i, z[xi].r - z[i].r);
                let wc = Cx::new(w[i].r, -w[i].i);
                let xo = Cx::new(a.r * wc.r - a.i * wc.i, a.r * wc.i + a.i * wc.r);
                r[2 * i - 1] = half * (xe.r + xo.r);
                r[2 * i] = half * (xe.i + xo.i);
                r[2 * xi - 1] = half * (xe.r - xo.r);
                r[2 * xi] = half * (xo.i - xe.i);
                i += 1;
                xi -= 1;
            }
            r[n - 1] = z[0].r - z[0].i;
            c.copy_from_slice(&r);
        } else {
            let mut h = vec![Cx::<T>::default(); n / 2];
            h[0] = Cx::new(c[0] + c[n - 1], c[0] - c[n - 1]);
            let (mut i, mut xi) = (1usize, n / 2 - 1);
            while i <= xi {
                let t1 = Cx::new(c[2 * i - 1], c[2 * i]);
                let t2 = Cx::new(c[2 * xi - 1], -c[2 * xi]);
                let xe = Cx::new(t1.r + t2.r, t1.i + t2.i);
                let d = Cx::new(t1.r - t2.r, t1.i - t2.i);
                let xo = Cx::new(d.r * w[i].r - d.i * w[i].i, d.r * w[i].i + d.i * w[i].r);
                h[i] = Cx::new(xe.r + -xo.i, xe.i + xo.r);
                h[xi] = Cx::new(xe.r + xo.i, -xe.i + xo.r);
                i += 1;
                xi -= 1;
            }
            plan.exec(&mut h, T::ONE, false);
            for (k, v) in h.iter().enumerate() {
                c[2 * k] = v.r;
                c[2 * k + 1] = v.i;
            }
        }
        drop(z);
    }

    /// The transform in place (FFTPACK order: `r0, r1, i1, r2, i2, ...`), scaled by `fct`.
    pub fn exec(&self, c: &mut [T], fct: T, fwd: bool) {
        if self.complexify.is_some() {
            self.exec_complexify(c, fwd);
            if fct != T::ONE {
                for v in c.iter_mut() {
                    *v = *v * fct;
                }
            }
            return;
        }
        let mut a = c.to_vec();
        let mut b = vec![T::ZERO; self.n];
        let order: Vec<&RPass<T>> = if fwd { self.passes.iter().rev().collect() } else { self.passes.iter().collect() };
        for p in order {
            match (p.ip, fwd) {
                (2, true) => radf2(p.ido, p.l1, &a, &mut b, &p.wa),
                (3, true) => radf3(p.ido, p.l1, &a, &mut b, &p.wa),
                (4, true) => radf4(p.ido, p.l1, &a, &mut b, &p.wa),
                (5, true) => radf5(p.ido, p.l1, &a, &mut b, &p.wa),
                (2, false) => radb2(p.ido, p.l1, &a, &mut b, &p.wa),
                (3, false) => radb3(p.ido, p.l1, &a, &mut b, &p.wa),
                (4, false) => radb4(p.ido, p.l1, &a, &mut b, &p.wa),
                _ => radb5(p.ido, p.l1, &a, &mut b, &p.wa),
            }
            std::mem::swap(&mut a, &mut b);
        }
        if fct != T::ONE {
            for (d, v) in c.iter_mut().zip(&a) {
                *d = *v * fct;
            }
        } else {
            c.copy_from_slice(&a);
        }
    }
}

fn lit<T: Real>(x: f64) -> T {
    T::from_f64(x)
}

fn radf2<T: Real>(ido: usize, l1: usize, cc: &[T], ch: &mut [T], wa: &[T]) {
    let c = |a: usize, b: usize, k: usize| cc[a + ido * (b + l1 * k)];
    let h = |a: usize, b: usize, k: usize| a + ido * (b + 2 * k);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    for k in 0..l1 {
        (ch[h(0, 0, k)], ch[h(ido - 1, 1, k)]) = pmr(c(0, k, 0), c(0, k, 1));
    }
    if ido & 1 == 0 {
        for k in 0..l1 {
            ch[h(0, 1, k)] = -c(ido - 1, k, 1);
            ch[h(ido - 1, 0, k)] = c(ido - 1, k, 0);
        }
    }
    if ido <= 2 {
        return;
    }
    for k in 0..l1 {
        for i in (2..ido).step_by(2) {
            let ic = ido - i;
            let (tr2, ti2) = mulpm(w(0, i - 2), w(0, i - 1), c(i - 1, k, 1), c(i, k, 1));
            (ch[h(i - 1, 0, k)], ch[h(ic - 1, 1, k)]) = pmr(c(i - 1, k, 0), tr2);
            (ch[h(i, 0, k)], ch[h(ic, 1, k)]) = pmr(ti2, c(i, k, 0));
        }
    }
}

fn radb2<T: Real>(ido: usize, l1: usize, cc: &[T], ch: &mut [T], wa: &[T]) {
    let c = |a: usize, b: usize, k: usize| cc[a + ido * (b + 2 * k)];
    let h = |a: usize, b: usize, k: usize| a + ido * (b + l1 * k);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    let two = lit::<T>(2.0);
    for k in 0..l1 {
        (ch[h(0, k, 0)], ch[h(0, k, 1)]) = pmr(c(0, 0, k), c(ido - 1, 1, k));
    }
    if ido & 1 == 0 {
        for k in 0..l1 {
            ch[h(ido - 1, k, 0)] = two * c(ido - 1, 0, k);
            ch[h(ido - 1, k, 1)] = -two * c(0, 1, k);
        }
    }
    if ido <= 2 {
        return;
    }
    for k in 0..l1 {
        for i in (2..ido).step_by(2) {
            let ic = ido - i;
            let (a, tr2) = pmr(c(i - 1, 0, k), c(ic - 1, 1, k));
            ch[h(i - 1, k, 0)] = a;
            let (ti2, b) = pmr(c(i, 0, k), c(ic, 1, k));
            ch[h(i, k, 0)] = b;
            (ch[h(i, k, 1)], ch[h(i - 1, k, 1)]) = mulpm(w(0, i - 2), w(0, i - 1), ti2, tr2);
        }
    }
}

const TAUI: f64 = 0.866_025_403_784_438_646_763_723_170_752_936_2;

fn radf3<T: Real>(ido: usize, l1: usize, cc: &[T], ch: &mut [T], wa: &[T]) {
    let (taur, taui) = (lit::<T>(-0.5), lit::<T>(TAUI));
    let c = |a: usize, b: usize, k: usize| cc[a + ido * (b + l1 * k)];
    let h = |a: usize, b: usize, k: usize| a + ido * (b + 3 * k);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    for k in 0..l1 {
        let cr2 = c(0, k, 1) + c(0, k, 2);
        ch[h(0, 0, k)] = c(0, k, 0) + cr2;
        ch[h(0, 2, k)] = taui * (c(0, k, 2) - c(0, k, 1));
        ch[h(ido - 1, 1, k)] = c(0, k, 0) + taur * cr2;
    }
    if ido == 1 {
        return;
    }
    for k in 0..l1 {
        for i in (2..ido).step_by(2) {
            let ic = ido - i;
            let (dr2, di2) = mulpm(w(0, i - 2), w(0, i - 1), c(i - 1, k, 1), c(i, k, 1));
            let (dr3, di3) = mulpm(w(1, i - 2), w(1, i - 1), c(i - 1, k, 2), c(i, k, 2));
            let (dr2, di2, dr3, di3) = rearrange(dr2, di2, dr3, di3);
            ch[h(i - 1, 0, k)] = c(i - 1, k, 0) + dr2;
            ch[h(i, 0, k)] = c(i, k, 0) + di2;
            let tr2 = c(i - 1, k, 0) + taur * dr2;
            let ti2 = c(i, k, 0) + taur * di2;
            let tr3 = taui * dr3;
            let ti3 = taui * di3;
            (ch[h(i - 1, 2, k)], ch[h(ic - 1, 1, k)]) = pmr(tr2, tr3);
            (ch[h(i, 2, k)], ch[h(ic, 1, k)]) = pmr(ti3, ti2);
        }
    }
}

fn radb3<T: Real>(ido: usize, l1: usize, cc: &[T], ch: &mut [T], wa: &[T]) {
    let (taur, taui, two) = (lit::<T>(-0.5), lit::<T>(TAUI), lit::<T>(2.0));
    let c = |a: usize, b: usize, k: usize| cc[a + ido * (b + 3 * k)];
    let h = |a: usize, b: usize, k: usize| a + ido * (b + l1 * k);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    for k in 0..l1 {
        let tr2 = two * c(ido - 1, 1, k);
        let cr2 = c(0, 0, k) + taur * tr2;
        ch[h(0, k, 0)] = c(0, 0, k) + tr2;
        let ci3 = two * taui * c(0, 2, k);
        (ch[h(0, k, 2)], ch[h(0, k, 1)]) = pmr(cr2, ci3);
    }
    if ido == 1 {
        return;
    }
    for k in 0..l1 {
        for i in (2..ido).step_by(2) {
            let ic = ido - i;
            let tr2 = c(i - 1, 2, k) + c(ic - 1, 1, k);
            let ti2 = c(i, 2, k) - c(ic, 1, k);
            let cr2 = c(i - 1, 0, k) + taur * tr2;
            let ci2 = c(i, 0, k) + taur * ti2;
            ch[h(i - 1, k, 0)] = c(i - 1, 0, k) + tr2;
            ch[h(i, k, 0)] = c(i, 0, k) + ti2;
            let cr3 = taui * (c(i - 1, 2, k) - c(ic - 1, 1, k));
            let ci3 = taui * (c(i, 2, k) + c(ic, 1, k));
            let (dr3, dr2) = pmr(cr2, ci3);
            let (di2, di3) = pmr(ci2, cr3);
            (ch[h(i, k, 1)], ch[h(i - 1, k, 1)]) = mulpm(w(0, i - 2), w(0, i - 1), di2, dr2);
            (ch[h(i, k, 2)], ch[h(i - 1, k, 2)]) = mulpm(w(1, i - 2), w(1, i - 1), di3, dr3);
        }
    }
}

fn radf4<T: Real>(ido: usize, l1: usize, cc: &[T], ch: &mut [T], wa: &[T]) {
    let hsqt2 = lit::<T>(HSQT2);
    let c = |a: usize, b: usize, k: usize| cc[a + ido * (b + l1 * k)];
    let h = |a: usize, b: usize, k: usize| a + ido * (b + 4 * k);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    for k in 0..l1 {
        let (tr1, a) = pmr(c(0, k, 3), c(0, k, 1));
        ch[h(0, 2, k)] = a;
        let (tr2, b) = pmr(c(0, k, 0), c(0, k, 2));
        ch[h(ido - 1, 1, k)] = b;
        (ch[h(0, 0, k)], ch[h(ido - 1, 3, k)]) = pmr(tr2, tr1);
    }
    if ido & 1 == 0 {
        for k in 0..l1 {
            let ti1 = -hsqt2 * (c(ido - 1, k, 1) + c(ido - 1, k, 3));
            let tr1 = hsqt2 * (c(ido - 1, k, 1) - c(ido - 1, k, 3));
            (ch[h(ido - 1, 0, k)], ch[h(ido - 1, 2, k)]) = pmr(c(ido - 1, k, 0), tr1);
            (ch[h(0, 3, k)], ch[h(0, 1, k)]) = pmr(ti1, c(ido - 1, k, 2));
        }
    }
    if ido <= 2 {
        return;
    }
    for k in 0..l1 {
        for i in (2..ido).step_by(2) {
            let ic = ido - i;
            let (cr2, ci2) = mulpm(w(0, i - 2), w(0, i - 1), c(i - 1, k, 1), c(i, k, 1));
            let (cr3, ci3) = mulpm(w(1, i - 2), w(1, i - 1), c(i - 1, k, 2), c(i, k, 2));
            let (cr4, ci4) = mulpm(w(2, i - 2), w(2, i - 1), c(i - 1, k, 3), c(i, k, 3));
            let (tr1, tr4) = pmr(cr4, cr2);
            let (ti1, ti4) = pmr(ci2, ci4);
            let (tr2, tr3) = pmr(c(i - 1, k, 0), cr3);
            let (ti2, ti3) = pmr(c(i, k, 0), ci3);
            (ch[h(i - 1, 0, k)], ch[h(ic - 1, 3, k)]) = pmr(tr2, tr1);
            (ch[h(i, 0, k)], ch[h(ic, 3, k)]) = pmr(ti1, ti2);
            (ch[h(i - 1, 2, k)], ch[h(ic - 1, 1, k)]) = pmr(tr3, ti4);
            (ch[h(i, 2, k)], ch[h(ic, 1, k)]) = pmr(tr4, ti3);
        }
    }
}

fn radb4<T: Real>(ido: usize, l1: usize, cc: &[T], ch: &mut [T], wa: &[T]) {
    let (sqrt2, two) = (lit::<T>(std::f64::consts::SQRT_2), lit::<T>(2.0));
    let c = |a: usize, b: usize, k: usize| cc[a + ido * (b + 4 * k)];
    let h = |a: usize, b: usize, k: usize| a + ido * (b + l1 * k);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    for k in 0..l1 {
        let (tr2, tr1) = pmr(c(0, 0, k), c(ido - 1, 3, k));
        let tr3 = two * c(ido - 1, 1, k);
        let tr4 = two * c(0, 2, k);
        (ch[h(0, k, 0)], ch[h(0, k, 2)]) = pmr(tr2, tr3);
        (ch[h(0, k, 3)], ch[h(0, k, 1)]) = pmr(tr1, tr4);
    }
    if ido & 1 == 0 {
        for k in 0..l1 {
            let (ti1, ti2) = pmr(c(0, 3, k), c(0, 1, k));
            let (tr2, tr1) = pmr(c(ido - 1, 0, k), c(ido - 1, 2, k));
            ch[h(ido - 1, k, 0)] = tr2 + tr2;
            ch[h(ido - 1, k, 1)] = sqrt2 * (tr1 - ti1);
            ch[h(ido - 1, k, 2)] = ti2 + ti2;
            ch[h(ido - 1, k, 3)] = -sqrt2 * (tr1 + ti1);
        }
    }
    if ido <= 2 {
        return;
    }
    for k in 0..l1 {
        for i in (2..ido).step_by(2) {
            let ic = ido - i;
            let (tr2, tr1) = pmr(c(i - 1, 0, k), c(ic - 1, 3, k));
            let (ti1, ti2) = pmr(c(i, 0, k), c(ic, 3, k));
            let (tr4, ti3) = pmr(c(i, 2, k), c(ic, 1, k));
            let (tr3, ti4) = pmr(c(i - 1, 2, k), c(ic - 1, 1, k));
            let (a, cr3) = pmr(tr2, tr3);
            ch[h(i - 1, k, 0)] = a;
            let (b, ci3) = pmr(ti2, ti3);
            ch[h(i, k, 0)] = b;
            let (cr4, cr2) = pmr(tr1, tr4);
            let (ci2, ci4) = pmr(ti1, ti4);
            (ch[h(i, k, 1)], ch[h(i - 1, k, 1)]) = mulpm(w(0, i - 2), w(0, i - 1), ci2, cr2);
            (ch[h(i, k, 2)], ch[h(i - 1, k, 2)]) = mulpm(w(1, i - 2), w(1, i - 1), ci3, cr3);
            (ch[h(i, k, 3)], ch[h(i - 1, k, 3)]) = mulpm(w(2, i - 2), w(2, i - 1), ci4, cr4);
        }
    }
}

const TR11: f64 = 0.309_016_994_374_947_424_102_293_417_182_819_1;
const TI11: f64 = 0.951_056_516_295_153_572_116_439_333_379_382_1;
const TR12: f64 = -0.809_016_994_374_947_424_102_293_417_182_819_1;
const TI12: f64 = 0.587_785_252_292_473_129_168_705_954_639_072_8;

fn radf5<T: Real>(ido: usize, l1: usize, cc: &[T], ch: &mut [T], wa: &[T]) {
    let (tr11, ti11, tr12, ti12) = (lit::<T>(TR11), lit::<T>(TI11), lit::<T>(TR12), lit::<T>(TI12));
    let c = |a: usize, b: usize, k: usize| cc[a + ido * (b + l1 * k)];
    let h = |a: usize, b: usize, k: usize| a + ido * (b + 5 * k);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    for k in 0..l1 {
        let (cr2, ci5) = pmr(c(0, k, 4), c(0, k, 1));
        let (cr3, ci4) = pmr(c(0, k, 3), c(0, k, 2));
        ch[h(0, 0, k)] = c(0, k, 0) + cr2 + cr3;
        ch[h(ido - 1, 1, k)] = c(0, k, 0) + tr11 * cr2 + tr12 * cr3;
        ch[h(0, 2, k)] = ti11 * ci5 + ti12 * ci4;
        ch[h(ido - 1, 3, k)] = c(0, k, 0) + tr12 * cr2 + tr11 * cr3;
        ch[h(0, 4, k)] = ti12 * ci5 - ti11 * ci4;
    }
    if ido == 1 {
        return;
    }
    for k in 0..l1 {
        for i in (2..ido).step_by(2) {
            let ic = ido - i;
            let (dr2, di2) = mulpm(w(0, i - 2), w(0, i - 1), c(i - 1, k, 1), c(i, k, 1));
            let (dr3, di3) = mulpm(w(1, i - 2), w(1, i - 1), c(i - 1, k, 2), c(i, k, 2));
            let (dr4, di4) = mulpm(w(2, i - 2), w(2, i - 1), c(i - 1, k, 3), c(i, k, 3));
            let (dr5, di5) = mulpm(w(3, i - 2), w(3, i - 1), c(i - 1, k, 4), c(i, k, 4));
            let (dr2, di2, dr5, di5) = rearrange(dr2, di2, dr5, di5);
            let (dr3, di3, dr4, di4) = rearrange(dr3, di3, dr4, di4);
            ch[h(i - 1, 0, k)] = c(i - 1, k, 0) + dr2 + dr3;
            ch[h(i, 0, k)] = c(i, k, 0) + di2 + di3;
            let tr2 = c(i - 1, k, 0) + tr11 * dr2 + tr12 * dr3;
            let ti2 = c(i, k, 0) + tr11 * di2 + tr12 * di3;
            let tr3 = c(i - 1, k, 0) + tr12 * dr2 + tr11 * dr3;
            let ti3 = c(i, k, 0) + tr12 * di2 + tr11 * di3;
            let tr5 = ti11 * dr5 + ti12 * dr4;
            let ti5 = ti11 * di5 + ti12 * di4;
            let tr4 = ti12 * dr5 - ti11 * dr4;
            let ti4 = ti12 * di5 - ti11 * di4;
            (ch[h(i - 1, 2, k)], ch[h(ic - 1, 1, k)]) = pmr(tr2, tr5);
            (ch[h(i, 2, k)], ch[h(ic, 1, k)]) = pmr(ti5, ti2);
            (ch[h(i - 1, 4, k)], ch[h(ic - 1, 3, k)]) = pmr(tr3, tr4);
            (ch[h(i, 4, k)], ch[h(ic, 3, k)]) = pmr(ti4, ti3);
        }
    }
}

fn radb5<T: Real>(ido: usize, l1: usize, cc: &[T], ch: &mut [T], wa: &[T]) {
    let (tr11, ti11, tr12, ti12) = (lit::<T>(TR11), lit::<T>(TI11), lit::<T>(TR12), lit::<T>(TI12));
    let c = |a: usize, b: usize, k: usize| cc[a + ido * (b + 5 * k)];
    let h = |a: usize, b: usize, k: usize| a + ido * (b + l1 * k);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    for k in 0..l1 {
        let ti5 = c(0, 2, k) + c(0, 2, k);
        let ti4 = c(0, 4, k) + c(0, 4, k);
        let tr2 = c(ido - 1, 1, k) + c(ido - 1, 1, k);
        let tr3 = c(ido - 1, 3, k) + c(ido - 1, 3, k);
        ch[h(0, k, 0)] = c(0, 0, k) + tr2 + tr3;
        let cr2 = c(0, 0, k) + tr11 * tr2 + tr12 * tr3;
        let cr3 = c(0, 0, k) + tr12 * tr2 + tr11 * tr3;
        let (ci5, ci4) = mulpm(ti5, ti4, ti11, ti12);
        (ch[h(0, k, 4)], ch[h(0, k, 1)]) = pmr(cr2, ci5);
        (ch[h(0, k, 3)], ch[h(0, k, 2)]) = pmr(cr3, ci4);
    }
    if ido == 1 {
        return;
    }
    for k in 0..l1 {
        for i in (2..ido).step_by(2) {
            let ic = ido - i;
            let (tr2, tr5) = pmr(c(i - 1, 2, k), c(ic - 1, 1, k));
            let (ti5, ti2) = pmr(c(i, 2, k), c(ic, 1, k));
            let (tr3, tr4) = pmr(c(i - 1, 4, k), c(ic - 1, 3, k));
            let (ti4, ti3) = pmr(c(i, 4, k), c(ic, 3, k));
            ch[h(i - 1, k, 0)] = c(i - 1, 0, k) + tr2 + tr3;
            ch[h(i, k, 0)] = c(i, 0, k) + ti2 + ti3;
            let cr2 = c(i - 1, 0, k) + tr11 * tr2 + tr12 * tr3;
            let ci2 = c(i, 0, k) + tr11 * ti2 + tr12 * ti3;
            let cr3 = c(i - 1, 0, k) + tr12 * tr2 + tr11 * tr3;
            let ci3 = c(i, 0, k) + tr12 * ti2 + tr11 * ti3;
            let (cr5, cr4) = mulpm(tr5, tr4, ti11, ti12);
            let (ci5, ci4) = mulpm(ti5, ti4, ti11, ti12);
            let (dr4, dr3) = pmr(cr3, ci4);
            let (di3, di4) = pmr(ci3, cr4);
            let (dr5, dr2) = pmr(cr2, ci5);
            let (di2, di5) = pmr(ci2, cr5);
            (ch[h(i, k, 1)], ch[h(i - 1, k, 1)]) = mulpm(w(0, i - 2), w(0, i - 1), di2, dr2);
            (ch[h(i, k, 2)], ch[h(i - 1, k, 2)]) = mulpm(w(1, i - 2), w(1, i - 1), di3, dr3);
            (ch[h(i, k, 3)], ch[h(i - 1, k, 3)]) = mulpm(w(2, i - 2), w(2, i - 1), di4, dr4);
            (ch[h(i, k, 4)], ch[h(i - 1, k, 4)]) = mulpm(w(3, i - 2), w(3, i - 1), di5, dr5);
        }
    }
}

/// The SIMD width of the SciPy wheel: lines go through the transforms in groups of this many,
/// and the lines left over take the vectorised plan.
pub const DUCC_VLEN: usize = 4;

/// `c2c` of ducc0 along the columns of a plane of `h` rows of `w` complex samples: the plain
/// plan on the first columns, the vectorised plan on the `w % DUCC_VLEN` last ones.
fn ducc_columns(data: &mut [C32], w: usize, h: usize, fwd: bool) {
    let plain = CPlan::<f32>::new(h, false);
    let vec = CPlan::<f32>::new(h, h >= 300 && h % 4 == 0);
    let split = w - w % DUCC_VLEN;
    by_columns(data, w, h, |x, line| if x < split { plain.exec(line, 1.0, fwd) } else { vec.exec(line, 1.0, fwd) });
}

/// `1 / N` of pyduccfft for single precision: `float(1 / (long double)N)`.
pub fn ducc_inv_n(n: usize) -> f32 {
    // 1 / N rounded to the 64-bit mantissa, then to 24 bits
    let num = 1u128 << 127;
    let n = n as u128;
    let (q, r) = (num / n, num % n);
    let bits = 128 - q.leading_zeros();
    let mut shift = bits - 64;
    let mut keep = q >> shift;
    let rest = q & ((1u128 << shift) - 1);
    let half = 1u128 << (shift - 1);
    if rest > half || (rest == half && (r != 0 || keep & 1 == 1)) {
        keep += 1;
        if keep >> 64 != 0 {
            keep >>= 1;
            shift += 1;
        }
    }
    let mut k2 = keep >> 40;
    let rem = keep & ((1u128 << 40) - 1);
    let half = 1u128 << 39;
    if rem > half || (rem == half && k2 & 1 == 1) {
        k2 += 1;
    }
    (k2 as f64 * 2f64.powi(shift as i32 - 127 + 40)) as f32
}

/// `scipy.fft.next_fast_len(n, real=True)`: the smallest product of 2, 3 and 5 not below `n`.
pub fn next_fast_len_real(n: usize) -> usize {
    let smooth = |mut m: usize| {
        for p in [2, 3, 5] {
            while m % p == 0 {
                m /= p;
            }
        }
        m == 1
    };
    (n.max(1)..).find(|&m| smooth(m)).unwrap_or(n)
}

/// `np.multiply` of two complex64 arrays: the SIMD kernel of NumPy fuses the second product,
/// `re = fma(ar, br, -(ai bi))`, `im = fma(ar, bi, ai br)`.
#[inline]
pub fn np_cmul(a: C32, b: C32) -> C32 {
    use astrot_cv::fops::fma;
    C32::new(fma(a.r, b.r, -(a.i * b.i)), fma(a.r, b.i, a.i * b.r))
}

/// `scipy.signal.fftconvolve(x, k, mode="same")` of float32 planes, as `_fft_conv_window`
/// of the reference computes it: both operands zero-padded to the fast lengths of the full
/// convolution, `rfftn`, the product, `irfftn`, then the centred window of the size of `x`.
/// `None` when a length is outside what the transforms here reproduce.
pub fn scipy_fftconvolve_same(x: &[f32], w: usize, h: usize, k: &[f32], kw: usize, kh: usize) -> Option<Vec<f32>> {
    let (full_h, full_w) = (h + kh - 1, w + kw - 1);
    let (fh, fw) = (next_fast_len_real(full_h), next_fast_len_real(full_w));
    let lay = |src: &[f32], sw: usize, sh: usize| {
        let mut out = vec![0.0f32; fw * fh];
        for y in 0..sh {
            out[y * fw..y * fw + sw].copy_from_slice(&src[y * sw..(y + 1) * sw]);
        }
        out
    };
    // the two transforms are independent: both at once
    let (sp, ks) = rayon::join(|| scipy_rfft2(&lay(x, w, h), fw, fh), || scipy_rfft2(&lay(k, kw, kh), fw, fh));
    let (mut sp, ks) = (sp?, ks?);
    crate::parx::each_mut_zip(&mut sp[..], &ks[..], |a, b| *a = np_cmul(*a, *b));
    let ret = scipy_irfft2(&sp, fw, fh)?;
    let (y0, x0) = ((full_h - h) / 2, (full_w - w) / 2);
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
        row.copy_from_slice(&ret[(y0 + y) * fw + x0..(y0 + y) * fw + x0 + w]);
    });
    Some(out)
}

/// `scipy.fft.rfftn(x, (h, w))` of a float32 plane already laid out as `h` rows of `w`: the
/// real transform of the rows, then the complex transform of the `w / 2 + 1` columns.
/// `None` when a length is outside what [`Rfftp`] reproduces.
pub fn scipy_rfft2(x: &[f32], w: usize, h: usize) -> Option<Vec<C32>> {
    let rp = Rfftp::<f32>::new_ducc(w)?;
    if h > 10_000 {
        return None;
    }
    let wc = w / 2 + 1;
    let mut out = vec![C32::default(); wc * h];
    crate::parx::chunks_mut_enum(&mut out[..], wc, |y, o| {
        let mut r = x[y * w..(y + 1) * w].to_vec();
        rp.exec(&mut r, 1.0, true);
        o[0] = C32::new(r[0], 0.0);
        let (mut i, mut ii) = (1, 1);
        while i + 1 < w {
            o[ii] = C32::new(r[i], r[i + 1]);
            i += 2;
            ii += 1;
        }
        if i < w {
            o[ii] = C32::new(r[i], 0.0);
        }
    });
    ducc_columns(&mut out, wc, h, true);
    Some(out)
}

/// `scipy.fft.irfftn(spec, (h, w))`: the complex transform of the columns back, then the real
/// transform of the rows, scaled by `1 / (h w)`.
pub fn scipy_irfft2(spec: &[C32], w: usize, h: usize) -> Option<Vec<f32>> {
    let rp = Rfftp::<f32>::new_ducc(w)?;
    if h > 10_000 {
        return None;
    }
    let wc = w / 2 + 1;
    let mut tmp = spec.to_vec();
    ducc_columns(&mut tmp, wc, h, false);
    let fct = ducc_inv_n(w * h);
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut out[..], w, |y, o| {
        let s = &tmp[y * wc..(y + 1) * wc];
        o[0] = s[0].r;
        let (mut i, mut ii) = (1, 1);
        while i + 1 < w {
            o[i] = s[ii].r;
            o[i + 1] = s[ii].i;
            i += 2;
            ii += 1;
        }
        if i < w {
            o[i] = s[ii].r;
        }
        rp.exec(o, fct, false);
    });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The transform against the direct sum in double precision, for every kind of factor.
    #[test]
    fn matches_the_direct_sum() {
        for n in [1usize, 2, 3, 4, 5, 6, 7, 8, 11, 12, 13, 16, 30, 64, 77, 120, 121, 1024] {
            let x: Vec<C32> = (0..n).map(|k| C32::new(((k * 7 % 13) as f32) / 13.0, ((k * 5 % 11) as f32) / 11.0 - 0.5)).collect();
            for fwd in [true, false] {
                let mut y = x.clone();
                Cfftp::<f32>::new(n).exec(&mut y, 1.0, fwd);
                let s = if fwd { -1.0 } else { 1.0 };
                for (k, v) in y.iter().enumerate() {
                    let (mut re, mut im) = (0.0f64, 0.0f64);
                    for (j, a) in x.iter().enumerate() {
                        let ang = s * 2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64;
                        re += f64::from(a.r) * ang.cos() - f64::from(a.i) * ang.sin();
                        im += f64::from(a.r) * ang.sin() + f64::from(a.i) * ang.cos();
                    }
                    let tol = 1e-4 * n as f64;
                    assert!(
                        (f64::from(v.r) - re).abs() < tol && (f64::from(v.i) - im).abs() < tol,
                        "n {n} k {k} fwd {fwd}: {v:?} vs {re} {im}"
                    );
                }
            }
        }
    }
}
