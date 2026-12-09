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
    /// `T(1) / T(n)`, divided in this precision.
    fn recip(n: usize) -> Self;
}

impl Real for f32 {
    const ONE: Self = 1.0;
    const ZERO: Self = 0.0;
    #[inline]
    fn from_f64(x: f64) -> Self {
        x as f32
    }
    #[inline]
    fn recip(n: usize) -> Self {
        1.0 / n as f32
    }
}

impl Real for f64 {
    const ONE: Self = 1.0;
    const ZERO: Self = 0.0;
    #[inline]
    fn recip(n: usize) -> Self {
        1.0 / n as f64
    }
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

/// `sqrt(0.5)` of ducc0 (the same double as its literal `0.707106781186547524400844362104849`).
const HSQT2: f64 = std::f64::consts::FRAC_1_SQRT_2;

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
    /// A prime factor of 110 or more in a plan of ducc0 is a Bluestein pass (`cfftpblue`).
    blue: Option<Box<BluePass<T>>>,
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
            while len.is_multiple_of(d) {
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
    /// The two packets ducc0 splits a length past 10000 into (`cfft_multipass`).
    packets: Option<Box<Packets<T>>>,
}

impl<T: Real> Cfftp<T> {
    /// The plan of a length, with its factors and twiddles.
    pub fn new(length: usize) -> Self {
        assert!(length > 0, "zero-length FFT requested");
        let fct = cfft_factors(length);
        Self::with_roots(length, &SinCos::new(length), 1, fct, false)
    }

    /// The plan of SciPy's ducc0, with its roots.
    pub fn new_ducc(length: usize) -> Self {
        Self::with_roots_ducc(length, &SinCos::new_ducc(length), 1)
    }

    /// `cfftpass::make_pass(1, 1, length, roots)` of ducc0: the chain of the factors, or past
    /// 10000 samples the two packets of `cfft_multipass` (see [`ducc_cfft_supported`]).
    fn with_roots_ducc(length: usize, twiddle: &SinCos, rfct: usize) -> Self {
        if length > 10_000 && prime_factors(length).len() > 1 {
            return Self { length, fact: Vec::new(), packets: Some(Box::new(Packets::new(length, twiddle, rfct))) };
        }
        Self::with_roots(length, twiddle, rfct, cfft_factors(length), true)
    }

    /// The plan of a length on the roots of a multiple of it (`rfct` roots apart); `ducc` makes
    /// the prime factors of 110 or more Bluestein passes (pocketfft keeps its generic pass).
    fn with_roots(length: usize, twiddle: &SinCos, rfct: usize, fct: Vec<usize>, ducc: bool) -> Self {
        let mut l1 = 1;
        let fact = fct
            .into_iter()
            .map(|ip| {
                let ido = length / (l1 * ip);
                let f = make_fact(ip, l1, ido, twiddle, rfct, ducc);
                l1 *= ip;
                f
            })
            .collect();
        Self { length, fact, packets: None }
    }

    /// `exec`: the transform in place, scaled by `fct`.
    pub fn exec(&self, c: &mut [Cx<T>], fct: T, fwd: bool) {
        if let Some(p) = &self.packets {
            if fwd {
                p.exec::<true>(c)
            } else {
                p.exec::<false>(c)
            }
            if fct != T::ONE {
                for a in c.iter_mut() {
                    *a = a.scale(fct);
                }
            }
            return;
        }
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
            if run_fact::<T, FWD>(f, ido, l1, src, dst) {
                in_c = !in_c;
            }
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

/// The twiddles of one pass of `ip` over `l1` blocks of `ido` samples, `rfct` roots apart.
fn make_fact<T: Real>(ip: usize, l1: usize, ido: usize, twiddle: &SinCos, rfct: usize, ducc: bool) -> Fact<T> {
    let mut tw = vec![Cx::default(); (ip - 1) * (ido - 1)];
    for j in 1..ip {
        for i in 1..ido {
            tw[(j - 1) * (ido - 1) + i - 1] = twiddle.at(rfct * j * l1 * i);
        }
    }
    // `cfftpass::make_pass`: a factor past 110 is not a pass of its own but a Bluestein pass
    if ducc && ip >= 110 {
        let blue = BluePass::new(ip, l1, ido, twiddle, rfct, tw);
        return Fact { fct: ip, tw: Vec::new(), tws: Vec::new(), blue: Some(Box::new(blue)) };
    }
    let tws = if ip > 11 { (0..ip).map(|j| twiddle.at(rfct * j * l1 * ido)).collect() } else { Vec::new() };
    Fact { fct: ip, tw, tws, blue: None }
}

/// One radix pass from `src` into `dst`; true when the result is in `dst` (the generic pass
/// leaves it in the source).
fn run_fact<T: Real, const FWD: bool>(f: &Fact<T>, ido: usize, l1: usize, src: &mut [Cx<T>], dst: &mut [Cx<T>]) -> bool {
    if let Some(b) = &f.blue {
        return b.exec::<FWD>(src, dst);
    }
    match f.fct {
        4 => pass4::<T, FWD>(ido, l1, src, dst, &f.tw),
        8 => pass8::<T, FWD>(ido, l1, src, dst, &f.tw),
        2 => pass2::<T, FWD>(ido, l1, src, dst, &f.tw),
        3 | 5 | 7 | 11 => pass_odd::<T, FWD>(ido, f.fct, l1, src, dst, &f.tw),
        _ => {
            passg::<T, FWD>(ido, f.fct, l1, src, dst, &f.tw, &f.tws);
            return false;
        }
    }
    true
}

/// `util1d::largest_prime_factor`.
fn largest_prime_factor(mut n: usize) -> usize {
    let mut res = 1;
    while n & 1 == 0 && n > 0 {
        res = 2;
        n >>= 1;
    }
    let mut x = 3;
    while x * x <= n {
        while n.is_multiple_of(x) {
            res = x;
            n /= x;
        }
        x += 2;
    }
    if n > 1 { n } else { res }
}

/// `util1d::cost_guess`: the operations of the chain of factors, the larger primes penalised.
fn cost_guess(mut n: usize) -> f64 {
    const LFP: f64 = 1.1;
    let ni = n;
    let mut result = 0.0;
    while n & 1 == 0 && n > 0 {
        result += 2.0;
        n >>= 1;
    }
    let mut x = 3;
    while x * x <= n {
        while n.is_multiple_of(x) {
            result += if x <= 5 { x as f64 } else { LFP * x as f64 };
            n /= x;
        }
        x += 2;
    }
    if n > 1 {
        result += if n <= 5 { n as f64 } else { LFP * n as f64 };
    }
    result * ni as f64
}

/// `util1d::good_size_cmplx`: the smallest product of 2, 3, 5, 7 and 11 not below `n`.
pub fn good_size_cmplx(n: usize) -> usize {
    if n <= 12 {
        return n;
    }
    let mut best = 2 * n;
    let mut f11 = 1;
    while f11 < best {
        let mut f117 = f11;
        while f117 < best {
            let mut f1175 = f117;
            while f1175 < best {
                let mut x = f1175;
                while x < n {
                    x *= 2;
                }
                loop {
                    if x < n {
                        x *= 3;
                    } else if x > n {
                        if x < best {
                            best = x;
                        }
                        if x & 1 == 1 {
                            break;
                        }
                        x >>= 1;
                    } else {
                        return n;
                    }
                }
                f1175 *= 5;
            }
            f117 *= 7;
        }
        f11 *= 11;
    }
    best
}

/// The chirp of Bluestein: `b_k = exp(i pi k^2 / n)` from the `2 n` roots (`coeff` runs over
/// `k^2 mod 2n`), and its zero-padded transform scaled by `1 / n2`.
fn chirp<T: Real>(n: usize, n2: usize, root: impl Fn(usize) -> Cx<T>, fft: impl Fn(&mut [Cx<T>])) -> (Vec<Cx<T>>, Vec<Cx<T>>) {
    let mut bk = vec![Cx::default(); n];
    bk[0] = Cx::new(T::ONE, T::ZERO);
    let mut coeff = 0usize;
    for (m, b) in bk.iter_mut().enumerate().skip(1) {
        coeff += 2 * m - 1;
        if coeff >= 2 * n {
            coeff -= 2 * n;
        }
        *b = root(coeff);
    }
    let xn2 = T::recip(n2);
    let mut tbkf = vec![Cx::default(); n2];
    tbkf[0] = bk[0].scale(xn2);
    for m in 1..n {
        let v = bk[m].scale(xn2);
        tbkf[m] = v;
        tbkf[n2 - m] = v;
    }
    fft(&mut tbkf);
    tbkf.truncate(n2 / 2 + 1);
    (bk, tbkf)
}

/// The convolution of Bluestein in the transformed domain: every sample by the transformed
/// chirp, the two halves sharing it.
fn chirp_convolve<T: Real, const FWD: bool>(akf: &mut [Cx<T>], bkf: &[Cx<T>]) {
    let n2 = akf.len();
    let m = |a: Cx<T>, b: Cx<T>| if FWD { smul::<T, false>(a, b) } else { smul::<T, true>(a, b) };
    akf[0] = m(akf[0], bkf[0]);
    for i in 1..n2.div_ceil(2) {
        akf[i] = m(akf[i], bkf[i]);
        akf[n2 - i] = m(akf[n2 - i], bkf[i]);
    }
    if n2 & 1 == 0 {
        akf[n2 / 2] = m(akf[n2 / 2], bkf[n2 / 2]);
    }
}

/// `fftblue` of pocketfft (NumPy): a length with a large prime factor as a convolution of
/// length `n2` (a product of 2, 3, 5, 7 and 11), on the roots of `2 n` and a plain plan of `n2`.
#[derive(Debug)]
pub struct BlueNp<T> {
    n: usize,
    n2: usize,
    plan: Cfftp<T>,
    bk: Vec<Cx<T>>,
    bkf: Vec<Cx<T>>,
}

impl<T: Real> BlueNp<T> {
    fn new(n: usize) -> Self {
        let n2 = good_size_cmplx(2 * n - 1);
        let plan = Cfftp::new(n2);
        let roots = SinCos::new(2 * n);
        let (bk, bkf) = chirp(n, n2, |k| roots.at(k), |v| plan.exec(v, T::ONE, true));
        Self { n, n2, plan, bk, bkf }
    }

    fn exec<const FWD: bool>(&self, c: &mut [Cx<T>], fct: T) {
        let mut akf = vec![Cx::<T>::default(); self.n2];
        for m in 0..self.n {
            akf[m] = smul::<T, FWD>(c[m], self.bk[m]);
        }
        self.plan.exec(&mut akf, T::ONE, true);
        chirp_convolve::<T, FWD>(&mut akf, &self.bkf);
        self.plan.exec(&mut akf, T::ONE, false);
        for m in 0..self.n {
            c[m] = smul::<T, FWD>(akf[m], self.bk[m]).scale(fct);
        }
    }
}

/// `pocketfft_c` of NumPy: the plan of the factors, or Bluestein when the largest prime factor is
/// large and the convolution costs less (with the fudge factor 1.5 of pocketfft).
#[derive(Debug)]
pub enum PocketC<T> {
    Pack(Cfftp<T>),
    Blue(Box<BlueNp<T>>),
}

impl<T: Real> PocketC<T> {
    pub fn new(length: usize) -> Self {
        assert!(length > 0, "zero-length FFT requested");
        let lpf = if length < 50 { 0 } else { largest_prime_factor(length) };
        if lpf * lpf <= length {
            return Self::Pack(Cfftp::new(length));
        }
        let comp1 = cost_guess(length);
        let comp2 = 2.0 * cost_guess(good_size_cmplx(2 * length - 1)) * 1.5;
        if comp2 < comp1 { Self::Blue(Box::new(BlueNp::new(length))) } else { Self::Pack(Cfftp::new(length)) }
    }

    pub fn exec(&self, c: &mut [Cx<T>], fct: T, fwd: bool) {
        match self {
            Self::Pack(p) => p.exec(c, fct, fwd),
            Self::Blue(b) => {
                if fwd {
                    b.exec::<true>(c, fct)
                } else {
                    b.exec::<false>(c, fct)
                }
            }
        }
    }
}

/// `cfftpblue` of ducc0: a prime factor of 110 or more as a pass over `l1` blocks of `ido`
/// samples, each line a Bluestein convolution on a ducc0 plan of `ip2`, with the twiddles of the
/// pass applied after it.
#[derive(Debug)]
struct BluePass<T> {
    l1: usize,
    ido: usize,
    ip: usize,
    ip2: usize,
    sub: Box<CPlan<T>>,
    wa: Vec<Cx<T>>,
    bk: Vec<Cx<T>>,
    bkf: Vec<Cx<T>>,
}

impl<T: Real> BluePass<T> {
    fn new(ip: usize, l1: usize, ido: usize, roots: &SinCos, rfct: usize, wa: Vec<Cx<T>>) -> Self {
        let ip2 = good_size_cmplx(2 * ip - 1);
        // `make_pass(ip2, vectorize)`: a plan of its own (the passes inside a chain do not
        // vectorise, and a prime length never takes the vectorised plan of four)
        let sub = Box::new(CPlan::new(ip2, false));
        // the roots of `2 ip`: those of the plan when its length is a multiple of it
        let size = roots.n;
        let own;
        let (roots2, rfct2) = if size.is_multiple_of(2 * ip) {
            (roots, size / (2 * ip))
        } else {
            own = SinCos::new_ducc(2 * ip);
            (&own, 1)
        };
        let _ = rfct;
        let (bk, bkf) = chirp(ip, ip2, |k| roots2.at(k * rfct2), |v| sub.exec(v, T::ONE, true));
        Self { l1, ido, ip, ip2, sub, wa, bk, bkf }
    }

    /// True when the result is in `dst` (`l1 > 1`), false when it is back in `src`.
    fn exec<const FWD: bool>(&self, cc: &mut [Cx<T>], ch: &mut [Cx<T>]) -> bool {
        let (l1, ido, ip, ip2) = (self.l1, self.ido, self.ip, self.ip2);
        let ccx = |a: usize, b: usize, c: usize| a + ido * (b + ip * c);
        let chx = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
        let mut akf = vec![Cx::<T>::default(); ip2];
        for k in 0..l1 {
            for i in 0..ido {
                for m in 0..ip {
                    akf[m] = smul::<T, FWD>(cc[ccx(i, m, k)], self.bk[m]);
                }
                for v in &mut akf[ip..] {
                    *v = Cx::default();
                }
                self.sub.exec(&mut akf, T::ONE, true);
                chirp_convolve::<T, FWD>(&mut akf, &self.bkf);
                self.sub.exec(&mut akf, T::ONE, false);
                // `res[m].special_mul<fwd>(bk[m] * WA(m-1, i))`
                let out = |m: usize| -> Cx<T> {
                    if i == 0 || m == 0 {
                        smul::<T, FWD>(akf[m], self.bk[m])
                    } else {
                        let (b, w) = (self.bk[m], self.wa[(m - 1) * (ido - 1) + i - 1]);
                        smul::<T, FWD>(akf[m], Cx::new(b.r * w.r - b.i * w.i, b.r * w.i + b.i * w.r))
                    }
                };
                for m in 0..ip {
                    if l1 > 1 {
                        ch[chx(i, k, m)] = out(m);
                    } else {
                        cc[ccx(i, m, 0)] = out(m);
                    }
                }
            }
        }
        l1 > 1
    }
}

/// `util1d::prime_factors` of ducc0: the twos, then the odd primes in increasing order.
fn prime_factors(mut n: usize) -> Vec<usize> {
    let mut f = Vec::new();
    while n.is_multiple_of(2) && n > 0 {
        n /= 2;
        f.push(2);
    }
    let mut d = 3;
    while d * d <= n {
        while n.is_multiple_of(d) {
            f.push(d);
            n /= d;
        }
        d += 2;
    }
    if n > 1 {
        f.push(n);
    }
    f
}

/// The two packets of `cfft_multipass` for a length past 10000: the prime factors from the
/// largest down, each one multiplied into the smaller packet.
fn packet_sizes(n: usize) -> (usize, usize) {
    let mut factors = prime_factors(n);
    factors.sort_unstable_by(|a, b| b.cmp(a));
    let (mut p0, mut p1) = (1usize, 1usize);
    for f in factors {
        if p0 > p1 {
            p1 *= f;
        } else {
            p0 *= f;
        }
    }
    (p0, p1)
}

/// One packet of [`Packets`]: a prime packet is one radix pass over the whole length; a
/// composite one gathers its samples, runs its own chain of factors on the roots of the whole
/// length, and puts them back.
#[derive(Debug)]
enum PacketPass<T> {
    Radix(Fact<T>),
    Gather(Cfftp<T>),
}

/// `cfft_multipass` of ducc0 past 10000 samples: `p0` (`l1 = 1`, `ido = p1`, then the twiddle
/// of the whole length) and `p1` (`l1 = p0`, `ido = 1`).
#[derive(Debug)]
struct Packets<T> {
    n: usize,
    p0: usize,
    p1: usize,
    first: PacketPass<T>,
    second: PacketPass<T>,
    /// `roots[rfct m i]` for `0 < m < p0`, `0 < i < p1` (the twiddle of the first packet).
    tw: Vec<Cx<T>>,
}

impl<T: Real> Packets<T> {
    fn new(n: usize, roots: &SinCos, rfct: usize) -> Self {
        let (p0, p1) = packet_sizes(n);
        let pass = |ip: usize, l1: usize, ido: usize| -> PacketPass<T> {
            // `make_pass`: one factor of `factorize` (a prime, 4 or 8) is a pass of its own
            if cfft_factors(ip).len() == 1 {
                PacketPass::Radix(make_fact(ip, l1, ido, roots, rfct, true))
            } else {
                // the inner passes see the roots of the whole length, `n / ip` apart
                PacketPass::Gather(Cfftp::with_roots(ip, roots, rfct * (n / ip), cfft_factors(ip), true))
            }
        };
        let mut tw = vec![Cx::default(); (p0 - 1) * (p1 - 1)];
        for m in 1..p0 {
            for i in 1..p1 {
                tw[(m - 1) * (p1 - 1) + i - 1] = roots.at(rfct * m * i);
            }
        }
        Self { n, p0, p1, first: pass(p0, 1, p1), second: pass(p1, p0, 1), tw }
    }

    fn exec<const FWD: bool>(&self, c: &mut [Cx<T>]) {
        let (n, p0, p1) = (self.n, self.p0, self.p1);
        let mut ch = vec![Cx::<T>::default(); n];
        // the first packet: l1 = 1, ido = p1
        let mut in_c = true;
        match &self.first {
            PacketPass::Radix(f) => {
                if run_fact::<T, FWD>(f, p1, 1, c, &mut ch) {
                    in_c = false;
                }
            }
            PacketPass::Gather(inner) => {
                let mut v = vec![Cx::<T>::default(); p0];
                for i in 0..p1 {
                    for (m, x) in v.iter_mut().enumerate() {
                        *x = c[i + p1 * m];
                    }
                    inner.pass_all::<FWD>(&mut v, T::ONE);
                    for (m, x) in v.iter().enumerate() {
                        c[i + p1 * m] = if i == 0 || m == 0 { *x } else { smul::<T, FWD>(*x, self.tw[(m - 1) * (p1 - 1) + i - 1]) };
                    }
                }
            }
        }
        let (src, dst): (&mut [Cx<T>], &mut [Cx<T>]) = if in_c { (&mut *c, &mut ch[..]) } else { (&mut ch[..], &mut *c) };
        // the second packet: l1 = p0, ido = 1, into the other buffer
        let out_in_dst = match &self.second {
            PacketPass::Radix(f) => run_fact::<T, FWD>(f, 1, p0, src, dst),
            PacketPass::Gather(inner) => {
                let mut v = vec![Cx::<T>::default(); p1];
                for k in 0..p0 {
                    v.copy_from_slice(&src[p1 * k..p1 * (k + 1)]);
                    inner.pass_all::<FWD>(&mut v, T::ONE);
                    for (m, x) in v.iter().enumerate() {
                        dst[k + p0 * m] = *x;
                    }
                }
                true
            }
        };
        // the result ends in `c`
        let result_in_c = in_c != out_in_dst;
        if !result_in_c {
            c.copy_from_slice(&ch);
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
    let row = PocketC::new(w);
    let fr = if fwd { T::ONE } else { T::from_f64(1.0 / w as f64) };
    crate::parx::chunks_mut_enum(data, w, |_, line| row.exec(line, fr, fwd));
    let col = PocketC::new(h);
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
        let row = PocketC::<f32>::new(w);
        let col = PocketC::<f32>::new(h);
        let (fr, fc) = (1.0f32 / w as f32, 1.0f32 / h as f32);
        crate::parx::chunks_mut_enum(data, w, |_, line| row.exec(line, fr, false));
        by_columns(data, w, h, |_, line| col.exec(line, fc, false));
        return;
    }
    let row = PocketC::<f64>::new(w);
    let col = PocketC::<f64>::new(h);
    let wide = |line: &mut [C32], plan: &PocketC<f64>| {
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
#[derive(Debug)]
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
        Self { ip, tw4, sub: Cfftp::with_roots_ducc(m, &roots, 4) }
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
#[derive(Debug)]
enum CPlan<T> {
    Plain(Cfftp<T>),
    Vec(VecPass<T>),
}

impl<T: Real> CPlan<T> {
    fn new(n: usize, vectorize: bool) -> Self {
        if vectorize && n > 300 && n <= 100_000 && n.is_multiple_of(4) {
            Self::Vec(VecPass::new(n))
        } else {
            Self::Plain(Cfftp::new_ducc(n))
        }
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
    /// `rfftpg` (an odd prime factor below 135): the cosines and sines of the factor.
    csarr: Vec<T>,
    /// `rfftpblue` (an odd prime factor from 135): the complex plan of the factor on the roots
    /// of the whole length, a Bluestein pass.
    blue: Option<Cfftp<T>>,
}

/// The real transform of ducc0 (`rfftp2` .. `rfftp5`, `rfftpg` and `rfftpblue` in a multipass,
/// or `rfftp_complexify`).
#[derive(Debug)]
pub struct Rfftp<T> {
    n: usize,
    passes: Vec<RPass<T>>,
    /// `rfftp_complexify`: the roots of the length and the complex plan of half of it.
    complexify: Option<(Vec<Cx<T>>, Cfftp<T>)>,
}

/// A complex length ducc0 runs with the passes here: the hard-coded factors, the generic pass
/// below 110, Bluestein above, the two packets past 10000 samples.
fn ducc_cfft_supported(n: usize) -> bool {
    // every factor has a pass here: the hard-coded ones, the generic one below 110 and Bluestein
    // above; past 10000 samples the two packets must stay within one pass of passes each
    if n <= 10_000 || prime_factors(n).len() < 2 {
        return n > 0;
    }
    let (p0, p1) = packet_sizes(n);
    p0 <= 10_000 && p1 <= 10_000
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
            while len.is_multiple_of(d) {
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
        if n > 1000 && n.is_multiple_of(2) && (n > 10_000 || fct.iter().any(|&f| f > 5)) {
            if !ducc_cfft_supported(n / 2) {
                return None;
            }
            let roots = SinCos::new_ducc(n);
            let w: Vec<Cx<T>> = (0..n / 2).map(|i| roots.at(i)).collect();
            return Some(Self { n, passes: Vec::new(), complexify: Some((w, Cfftp::new_ducc(n / 2))) });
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
                // `rfftpass::make_pass`: the generic pass below 135, Bluestein from there
                let mut csarr = Vec::new();
                let mut blue = None;
                if ip > 5 && ip < 135 {
                    csarr = vec![T::ZERO; 2 * ip];
                    csarr[0] = T::ONE;
                    let (mut i, mut ic) = (2, 2 * ip - 2);
                    while i <= ic {
                        let v: Cx<T> = roots.at(i / 2 * (n / ip));
                        csarr[i] = v.r;
                        csarr[i + 1] = v.i;
                        csarr[ic] = v.r;
                        csarr[ic + 1] = -v.i;
                        i += 2;
                        ic -= 2;
                    }
                } else if ip >= 135 {
                    // `cfftpass::make_pass(1, 1, ip, roots)` on the roots of the whole length
                    blue = Some(Cfftp::with_roots(ip, &roots, n / ip, vec![ip], true));
                }
                let p = RPass { ip, l1, ido, wa, csarr, blue };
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
        let mut z: Vec<Cx<T>> = c.as_chunks::<2>().0.iter().map(|p| Cx::new(p[0], p[1])).collect();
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
            if let Some(plan) = &p.blue {
                if fwd {
                    radf_blue(p.ido, p.l1, p.ip, &a, &mut b, &p.wa, plan);
                } else {
                    radb_blue(p.ido, p.l1, p.ip, &a, &mut b, &p.wa, plan);
                }
                std::mem::swap(&mut a, &mut b);
                continue;
            }
            if !p.csarr.is_empty() {
                if fwd {
                    // `rfftpg` forward leaves its result in the source
                    radfg(p.ido, p.ip, p.l1, &mut a, &mut b, &p.wa, &p.csarr);
                } else {
                    radbg(p.ido, p.ip, p.l1, &mut a, &mut b, &p.wa, &p.csarr);
                    std::mem::swap(&mut a, &mut b);
                }
                continue;
            }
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

/// `rfftpg::exec_<true>`: the generic real pass of an odd prime `ip` (below 135), in place in
/// `cc` with `ch` as the work area.
fn radfg<T: Real>(ido: usize, ip: usize, l1: usize, cc: &mut [T], ch: &mut [T], wa: &[T], csarr: &[T]) {
    let ipph = ip.div_ceil(2);
    let idl1 = ido * l1;
    let ccx = |a: usize, b: usize, c: usize| a + ido * (b + ip * c);
    let chx = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let c1 = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let c2 = |a: usize, b: usize| a + idl1 * b;
    if ido > 1 {
        for (j, jc) in (1..ipph).map(|j| (j, ip - j)) {
            let (is, is2) = ((j - 1) * (ido - 1), (jc - 1) * (ido - 1));
            for k in 0..l1 {
                let (mut idij, mut idij2) = (is, is2);
                let mut i = 1;
                while i + 2 <= ido {
                    let (t1, t2, t3, t4) = (cc[c1(i, k, j)], cc[c1(i + 1, k, j)], cc[c1(i, k, jc)], cc[c1(i + 1, k, jc)]);
                    let x1 = wa[idij] * t1 + wa[idij + 1] * t2;
                    let x2 = wa[idij] * t2 - wa[idij + 1] * t1;
                    let x3 = wa[idij2] * t3 + wa[idij2 + 1] * t4;
                    let x4 = wa[idij2] * t4 - wa[idij2 + 1] * t3;
                    cc[c1(i, k, j)] = x3 + x1;
                    cc[c1(i + 1, k, jc)] = x3 - x1;
                    cc[c1(i + 1, k, j)] = x2 + x4;
                    cc[c1(i, k, jc)] = x2 - x4;
                    idij += 2;
                    idij2 += 2;
                    i += 2;
                }
            }
        }
    }
    for (j, jc) in (1..ipph).map(|j| (j, ip - j)) {
        for k in 0..l1 {
            // MPINPLACE(a, b): a -= b, b += old a
            let (a, b) = (cc[c1(0, k, jc)], cc[c1(0, k, j)]);
            cc[c1(0, k, jc)] = a - b;
            cc[c1(0, k, j)] = a + b;
        }
    }
    for (l, lc) in (1..ipph).map(|l| (l, ip - l)) {
        for ik in 0..idl1 {
            ch[c2(ik, l)] = cc[c2(ik, 0)] + csarr[2 * l] * cc[c2(ik, 1)] + csarr[4 * l] * cc[c2(ik, 2)];
            ch[c2(ik, lc)] = csarr[2 * l + 1] * cc[c2(ik, ip - 1)] + csarr[4 * l + 1] * cc[c2(ik, ip - 2)];
        }
        let mut iang = 2 * l;
        let step = |iang: &mut usize| {
            *iang += l;
            if *iang >= ip {
                *iang -= ip;
            }
            (csarr[2 * *iang], csarr[2 * *iang + 1])
        };
        let (mut j, mut jc) = (3, ip - 3);
        while j + 3 < ipph {
            let (ar1, ai1) = step(&mut iang);
            let (ar2, ai2) = step(&mut iang);
            let (ar3, ai3) = step(&mut iang);
            let (ar4, ai4) = step(&mut iang);
            for ik in 0..idl1 {
                let s = ar1 * cc[c2(ik, j)] + ar2 * cc[c2(ik, j + 1)] + ar3 * cc[c2(ik, j + 2)] + ar4 * cc[c2(ik, j + 3)];
                ch[c2(ik, l)] += s;
                let t = ai1 * cc[c2(ik, jc)] + ai2 * cc[c2(ik, jc - 1)] + ai3 * cc[c2(ik, jc - 2)] + ai4 * cc[c2(ik, jc - 3)];
                ch[c2(ik, lc)] += t;
            }
            j += 4;
            jc -= 4;
        }
        while j + 1 < ipph {
            let (ar1, ai1) = step(&mut iang);
            let (ar2, ai2) = step(&mut iang);
            for ik in 0..idl1 {
                let s = ar1 * cc[c2(ik, j)] + ar2 * cc[c2(ik, j + 1)];
                ch[c2(ik, l)] += s;
                let t = ai1 * cc[c2(ik, jc)] + ai2 * cc[c2(ik, jc - 1)];
                ch[c2(ik, lc)] += t;
            }
            j += 2;
            jc -= 2;
        }
        while j < ipph {
            let (ar, ai) = step(&mut iang);
            for ik in 0..idl1 {
                let s = ar * cc[c2(ik, j)];
                ch[c2(ik, l)] += s;
                let t = ai * cc[c2(ik, jc)];
                ch[c2(ik, lc)] += t;
            }
            j += 1;
            jc -= 1;
        }
    }
    for ik in 0..idl1 {
        ch[c2(ik, 0)] = cc[c2(ik, 0)];
    }
    for j in 1..ipph {
        for ik in 0..idl1 {
            let v = cc[c2(ik, j)];
            ch[c2(ik, 0)] += v;
        }
    }
    for k in 0..l1 {
        for i in 0..ido {
            cc[ccx(i, 0, k)] = ch[chx(i, k, 0)];
        }
    }
    for (j, jc) in (1..ipph).map(|j| (j, ip - j)) {
        let j2 = 2 * j - 1;
        for k in 0..l1 {
            cc[ccx(ido - 1, j2, k)] = ch[chx(0, k, j)];
            cc[ccx(0, j2 + 1, k)] = ch[chx(0, k, jc)];
        }
    }
    if ido == 1 {
        return;
    }
    for (j, jc) in (1..ipph).map(|j| (j, ip - j)) {
        let j2 = 2 * j - 1;
        for k in 0..l1 {
            let mut i = 1;
            while i + 2 <= ido {
                let ic = ido - i - 2;
                cc[ccx(i, j2 + 1, k)] = ch[chx(i, k, j)] + ch[chx(i, k, jc)];
                cc[ccx(ic, j2, k)] = ch[chx(i, k, j)] - ch[chx(i, k, jc)];
                cc[ccx(i + 1, j2 + 1, k)] = ch[chx(i + 1, k, j)] + ch[chx(i + 1, k, jc)];
                cc[ccx(ic + 1, j2, k)] = ch[chx(i + 1, k, jc)] - ch[chx(i + 1, k, j)];
                i += 2;
            }
        }
    }
}

/// `rfftpg::exec_<false>`: the generic real pass back, from `cc` (also the work area) into `ch`.
fn radbg<T: Real>(ido: usize, ip: usize, l1: usize, cc: &mut [T], ch: &mut [T], wa: &[T], csarr: &[T]) {
    let ipph = ip.div_ceil(2);
    let idl1 = ido * l1;
    let two = T::ONE + T::ONE;
    let ccx = |a: usize, b: usize, c: usize| a + ido * (b + ip * c);
    let chx = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let c1 = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let c2 = |a: usize, b: usize| a + idl1 * b;
    for k in 0..l1 {
        for i in 0..ido {
            ch[chx(i, k, 0)] = cc[ccx(i, 0, k)];
        }
    }
    for (j, jc) in (1..ipph).map(|j| (j, ip - j)) {
        let j2 = 2 * j - 1;
        for k in 0..l1 {
            ch[chx(0, k, j)] = two * cc[ccx(ido - 1, j2, k)];
            ch[chx(0, k, jc)] = two * cc[ccx(0, j2 + 1, k)];
        }
    }
    if ido != 1 {
        for (j, jc) in (1..ipph).map(|j| (j, ip - j)) {
            let j2 = 2 * j - 1;
            for k in 0..l1 {
                let mut i = 1;
                while i + 2 <= ido {
                    let ic = ido - i - 2;
                    ch[chx(i, k, j)] = cc[ccx(i, j2 + 1, k)] + cc[ccx(ic, j2, k)];
                    ch[chx(i, k, jc)] = cc[ccx(i, j2 + 1, k)] - cc[ccx(ic, j2, k)];
                    ch[chx(i + 1, k, j)] = cc[ccx(i + 1, j2 + 1, k)] - cc[ccx(ic + 1, j2, k)];
                    ch[chx(i + 1, k, jc)] = cc[ccx(i + 1, j2 + 1, k)] + cc[ccx(ic + 1, j2, k)];
                    i += 2;
                }
            }
        }
    }
    for (l, lc) in (1..ipph).map(|l| (l, ip - l)) {
        for ik in 0..idl1 {
            cc[c2(ik, l)] = ch[c2(ik, 0)] + csarr[2 * l] * ch[c2(ik, 1)] + csarr[4 * l] * ch[c2(ik, 2)];
            cc[c2(ik, lc)] = csarr[2 * l + 1] * ch[c2(ik, ip - 1)] + csarr[4 * l + 1] * ch[c2(ik, ip - 2)];
        }
        let mut iang = 2 * l;
        // the backward pass of ducc0 wraps on `>` (the angle never reaches `ip` for a prime)
        let step = |iang: &mut usize| {
            *iang += l;
            if *iang > ip {
                *iang -= ip;
            }
            (csarr[2 * *iang], csarr[2 * *iang + 1])
        };
        let (mut j, mut jc) = (3, ip - 3);
        while j + 3 < ipph {
            let (ar1, ai1) = step(&mut iang);
            let (ar2, ai2) = step(&mut iang);
            let (ar3, ai3) = step(&mut iang);
            let (ar4, ai4) = step(&mut iang);
            for ik in 0..idl1 {
                let s = ar1 * ch[c2(ik, j)] + ar2 * ch[c2(ik, j + 1)] + ar3 * ch[c2(ik, j + 2)] + ar4 * ch[c2(ik, j + 3)];
                cc[c2(ik, l)] += s;
                let t = ai1 * ch[c2(ik, jc)] + ai2 * ch[c2(ik, jc - 1)] + ai3 * ch[c2(ik, jc - 2)] + ai4 * ch[c2(ik, jc - 3)];
                cc[c2(ik, lc)] += t;
            }
            j += 4;
            jc -= 4;
        }
        while j + 1 < ipph {
            let (ar1, ai1) = step(&mut iang);
            let (ar2, ai2) = step(&mut iang);
            for ik in 0..idl1 {
                let s = ar1 * ch[c2(ik, j)] + ar2 * ch[c2(ik, j + 1)];
                cc[c2(ik, l)] += s;
                let t = ai1 * ch[c2(ik, jc)] + ai2 * ch[c2(ik, jc - 1)];
                cc[c2(ik, lc)] += t;
            }
            j += 2;
            jc -= 2;
        }
        while j < ipph {
            let (war, wai) = step(&mut iang);
            for ik in 0..idl1 {
                let s = war * ch[c2(ik, j)];
                cc[c2(ik, l)] += s;
                let t = wai * ch[c2(ik, jc)];
                cc[c2(ik, lc)] += t;
            }
            j += 1;
            jc -= 1;
        }
    }
    for j in 1..ipph {
        for ik in 0..idl1 {
            let v = ch[c2(ik, j)];
            ch[c2(ik, 0)] += v;
        }
    }
    for (j, jc) in (1..ipph).map(|j| (j, ip - j)) {
        for k in 0..l1 {
            // PM(CH(0,k,jc), CH(0,k,j), C1(0,k,j), C1(0,k,jc))
            let (a, b) = (cc[c1(0, k, j)], cc[c1(0, k, jc)]);
            ch[chx(0, k, jc)] = a + b;
            ch[chx(0, k, j)] = a - b;
        }
    }
    if ido == 1 {
        return;
    }
    for (j, jc) in (1..ipph).map(|j| (j, ip - j)) {
        for k in 0..l1 {
            let mut i = 1;
            while i + 2 <= ido {
                ch[chx(i, k, j)] = cc[c1(i, k, j)] - cc[c1(i + 1, k, jc)];
                ch[chx(i, k, jc)] = cc[c1(i, k, j)] + cc[c1(i + 1, k, jc)];
                ch[chx(i + 1, k, j)] = cc[c1(i + 1, k, j)] + cc[c1(i, k, jc)];
                ch[chx(i + 1, k, jc)] = cc[c1(i + 1, k, j)] - cc[c1(i, k, jc)];
                i += 2;
            }
        }
    }
    for j in 1..ip {
        let is = (j - 1) * (ido - 1);
        for k in 0..l1 {
            let mut idij = is;
            let mut i = 1;
            while i + 2 <= ido {
                let (t1, t2) = (ch[chx(i, k, j)], ch[chx(i + 1, k, j)]);
                ch[chx(i, k, j)] = wa[idij] * t1 - wa[idij + 1] * t2;
                ch[chx(i + 1, k, j)] = wa[idij] * t2 + wa[idij + 1] * t1;
                idij += 2;
                i += 2;
            }
        }
    }
}

/// `rfftpblue::exec_<true>`: a real pass of an odd prime from 135 through the complex
/// transform (Bluestein) of the factor.
#[allow(clippy::too_many_arguments)]
fn radf_blue<T: Real>(ido: usize, l1: usize, ip: usize, cc: &[T], ch: &mut [T], wa: &[T], plan: &Cfftp<T>) {
    let ccx = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let chx = |a: usize, b: usize, c: usize| a + ido * (b + ip * c);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    let mut buf = vec![Cx::<T>::default(); ip];
    for k in 0..l1 {
        for (m, v) in buf.iter_mut().enumerate() {
            *v = Cx::new(cc[ccx(0, k, m)], T::ZERO);
        }
        plan.exec(&mut buf, T::ONE, true);
        ch[chx(0, 0, k)] = buf[0].r;
        for m in 1..=ip / 2 {
            ch[chx(ido - 1, 2 * m - 1, k)] = buf[m].r;
            ch[chx(0, 2 * m, k)] = buf[m].i;
        }
    }
    if ido == 1 {
        return;
    }
    let ipph = ip.div_ceil(2);
    for k in 0..l1 {
        let mut i = 2;
        while i < ido {
            let ic = ido - i;
            buf[0] = Cx::new(cc[ccx(i - 1, k, 0)], cc[ccx(i, k, 0)]);
            for m in 1..ipph {
                let (r, im) = mulpm(w(m - 1, i - 2), w(m - 1, i - 1), cc[ccx(i - 1, k, m)], cc[ccx(i, k, m)]);
                buf[m] = Cx::new(r, im);
                let (r, im) = mulpm(w(ip - m - 1, i - 2), w(ip - m - 1, i - 1), cc[ccx(i - 1, k, ip - m)], cc[ccx(i, k, ip - m)]);
                buf[ip - m] = Cx::new(r, im);
            }
            plan.exec(&mut buf, T::ONE, true);
            ch[chx(i - 1, 0, k)] = buf[0].r;
            ch[chx(i, 0, k)] = buf[0].i;
            for m in 1..ipph {
                ch[chx(i - 1, 2 * m, k)] = buf[m].r;
                ch[chx(ic - 1, 2 * m - 1, k)] = buf[ip - m].r;
                ch[chx(i, 2 * m, k)] = buf[m].i;
                ch[chx(ic, 2 * m - 1, k)] = -buf[ip - m].i;
            }
            i += 2;
        }
    }
}

/// `rfftpblue::exec_<false>`: the real pass of a large prime back, through Bluestein.
#[allow(clippy::too_many_arguments)]
fn radb_blue<T: Real>(ido: usize, l1: usize, ip: usize, cc: &[T], ch: &mut [T], wa: &[T], plan: &Cfftp<T>) {
    let ccx = |a: usize, b: usize, c: usize| a + ido * (b + ip * c);
    let chx = |a: usize, b: usize, c: usize| a + ido * (b + l1 * c);
    let w = |x: usize, i: usize| wa[i + x * (ido - 1)];
    let mut buf = vec![Cx::<T>::default(); ip];
    for k in 0..l1 {
        buf[0] = Cx::new(cc[ccx(0, 0, k)], T::ZERO);
        for m in 1..=ip / 2 {
            buf[m] = Cx::new(cc[ccx(ido - 1, 2 * m - 1, k)], cc[ccx(0, 2 * m, k)]);
            buf[ip - m] = Cx::new(cc[ccx(ido - 1, 2 * m - 1, k)], -cc[ccx(0, 2 * m, k)]);
        }
        plan.exec(&mut buf, T::ONE, false);
        for m in 0..ip {
            ch[chx(0, k, m)] = buf[m].r;
        }
    }
    if ido == 1 {
        return;
    }
    for k in 0..l1 {
        let mut i = 2;
        while i < ido {
            let ic = ido - i;
            buf[0] = Cx::new(cc[ccx(i - 1, 0, k)], cc[ccx(i, 0, k)]);
            for m in 1..=ip / 2 {
                buf[m] = Cx::new(cc[ccx(i - 1, 2 * m, k)], cc[ccx(i, 2 * m, k)]);
                buf[ip - m] = Cx::new(cc[ccx(ic - 1, 2 * m - 1, k)], -cc[ccx(ic, 2 * m - 1, k)]);
            }
            plan.exec(&mut buf, T::ONE, false);
            ch[chx(i - 1, k, 0)] = buf[0].r;
            ch[chx(i, k, 0)] = buf[0].i;
            for m in 1..ip {
                let (r, im) = mulpm(w(m - 1, i - 2), -w(m - 1, i - 1), buf[m].r, buf[m].i);
                ch[chx(i - 1, k, m)] = r;
                ch[chx(i, k, m)] = im;
            }
            i += 2;
        }
    }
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

/// The column heights [`ducc_columns`] reproduces: the plain plan of `h` and, for the columns of
/// the vectorised plan, the quarter of [`VecPass`].
fn ducc_columns_supported(h: usize) -> bool {
    ducc_cfft_supported(h) && (!(h > 300 && h <= 100_000 && h.is_multiple_of(4)) || ducc_cfft_supported(h / 4))
}

/// `pocketfft_c::bufsize` of the plain plan of a length (in complex samples): the copy of the
/// line, the guard of the lengths multiple of 1024 and, past 10000 samples, the bunch buffer of
/// each packet run as a pass of passes.
fn ducc_plain_bufsize(n: usize) -> usize {
    let fct = cfft_factors(n);
    // only a lone pass of eight (`l1 == 1`) or of one works in place
    let copy = if n == 1 || fct == [8] { 0 } else { n };
    let critbuf = if n.is_multiple_of(1024) { 16 } else { 0 };
    let packets = if n > 10_000 && prime_factors(n).len() > 1 {
        let (p0, p1) = packet_sizes(n);
        [p0, p1].iter().filter(|&&p| cfft_factors(p).len() > 1).map(|&p| 9 * p).max().unwrap_or(0)
    } else {
        0
    };
    copy + 2 * critbuf + packets
}

/// `general_nd` sees a "long" transform when one line and its buffer pass 512 KiB: it then runs
/// the lines one at a time, all with the vectorised plan.
fn ducc_long_line(n: usize) -> bool {
    std::mem::size_of::<C32>() * (2 * n + ducc_plain_bufsize(n)) > 2 * 262_144
}

/// `c2c` of ducc0 along the columns of a plane of `h` rows of `w` complex samples: the plain
/// plan on the first columns, the vectorised plan on the `w % DUCC_VLEN` last ones, or on all of
/// them for a long column.
fn ducc_columns(data: &mut [C32], w: usize, h: usize, fwd: bool) {
    let vec = CPlan::<f32>::new(h, h >= 300 && h.is_multiple_of(4));
    if ducc_long_line(h) {
        by_columns(data, w, h, |_, line| vec.exec(line, 1.0, fwd));
        return;
    }
    let plain = CPlan::<f32>::new(h, false);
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
            while m.is_multiple_of(p) {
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
    if !ducc_columns_supported(h) {
        return None;
    }
    let wc = w / 2 + 1;
    let mut out = vec![C32::default(); wc * h];
    // one row buffer per worker instead of one per row
    crate::parx::chunks_mut_enum_init(&mut out[..], wc, Vec::new, |y, o, r: &mut Vec<f32>| {
        r.clear();
        r.extend_from_slice(&x[y * w..(y + 1) * w]);
        rp.exec(r, 1.0, true);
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
    if !ducc_columns_supported(h) {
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

    /// Bluestein (NumPy's choice by cost, the passes of ducc0 for primes from 110, the real
    /// passes of ducc0 for primes from 135) gives the transform of the plain chain of factors.
    #[test]
    fn bluestein_matches_the_chain() {
        assert_eq!(good_size_cmplx(2017), 2025);
        assert!(matches!(PocketC::<f64>::new(1009), PocketC::Blue(_)));
        assert!(matches!(PocketC::<f64>::new(1024), PocketC::Pack(_)));
        for n in [113usize, 226, 1009, 2036, 10_007] {
            let x: Vec<C64> = (0..n).map(|k| C64::new(((k * 7 % 13) as f64) / 13.0, ((k * 5 % 11) as f64) / 11.0 - 0.5)).collect();
            for fwd in [true, false] {
                let mut want = x.clone();
                Cfftp::<f64>::new(n).exec(&mut want, 1.0, fwd);
                let mut a = x.clone();
                PocketC::<f64>::new(n).exec(&mut a, 1.0, fwd);
                let mut b = x.clone();
                CPlan::<f64>::new(n, n % 4 == 0).exec(&mut b, 1.0, fwd);
                for (k, w) in want.iter().enumerate() {
                    for g in [a[k], b[k]] {
                        assert!((g.r - w.r).abs() < 1e-8 && (g.i - w.i).abs() < 1e-8, "n {n} k {k} fwd {fwd}: {g:?} vs {w:?}");
                    }
                }
            }
        }
        // the real passes: generic (7, 113) and Bluestein (137, 1009) against the complex chain
        for n in [7usize, 113, 137, 274, 1009, 19_043] {
            let plan = Rfftp::<f64>::new_ducc(n).expect("every length has a real plan");
            let x: Vec<f64> = (0..n).map(|k| ((k * 7 % 13) as f64) / 13.0 - 0.3).collect();
            let mut r = x.clone();
            plan.exec(&mut r, 1.0, true);
            let mut z: Vec<C64> = x.iter().map(|&v| C64::new(v, 0.0)).collect();
            Cfftp::<f64>::new(n).exec(&mut z, 1.0, true);
            assert!((r[0] - z[0].r).abs() < 1e-8, "n {n}");
            for k in 1..n.div_ceil(2) {
                assert!((r[2 * k - 1] - z[k].r).abs() < 1e-8 && (r[2 * k] - z[k].i).abs() < 1e-8, "n {n} k {k}");
            }
            let mut back = r.clone();
            plan.exec(&mut back, 1.0 / n as f64, false);
            for (a, b) in back.iter().zip(&x) {
                assert!((a - b).abs() < 1e-10, "n {n} round trip");
            }
        }
    }

    /// The packets of ducc0 past 10000 samples (gathered chains, prime packets, the quarter of
    /// the vectorised plan) give the transform of the plain chain of factors.
    #[test]
    fn packets_match_the_chain() {
        assert_eq!(packet_sizes(12_000), (100, 120));
        assert_eq!(packet_sizes(40_000), (200, 200));
        assert_eq!(packet_sizes(10_403), (103, 101));
        for n in [10_403usize, 12_000, 15_015, 40_000, 44_100] {
            assert!(ducc_cfft_supported(n), "{n}");
            let x: Vec<C64> = (0..n).map(|k| C64::new(((k * 7 % 13) as f64) / 13.0, ((k * 5 % 11) as f64) / 11.0 - 0.5)).collect();
            let plans = [CPlan::<f64>::new(n, false), CPlan::<f64>::new(n, true)];
            for fwd in [true, false] {
                let mut want = x.clone();
                Cfftp::<f64>::new(n).exec(&mut want, 1.0, fwd);
                for plan in &plans {
                    let mut got = x.clone();
                    plan.exec(&mut got, 1.0, fwd);
                    for (k, (a, b)) in got.iter().zip(&want).enumerate() {
                        assert!((a.r - b.r).abs() < 1e-8 && (a.i - b.i).abs() < 1e-8, "n {n} k {k} fwd {fwd}: {a:?} vs {b:?}");
                    }
                }
            }
        }
        // a prime past 110 is a Bluestein pass, past 10000 too
        assert!(ducc_cfft_supported(10_007) && ducc_cfft_supported(1_009));
        assert!(ducc_long_line(40_000) && !ducc_long_line(20_000));
    }
}
