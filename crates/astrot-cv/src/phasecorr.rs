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
// This file reproduces the behaviour of OpenCV 4.12 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2025 Intel Corporation, NVIDIA Corporation,
// Itseez Inc., OpenCV Foundation and contributors.
// -----------------------------------------------------------------------------

//! `cv::dft` of single precision images and `cv::phaseCorrelate`, in the operation order of the
//! open source path of the library. Nothing here depends on the processor: the same bits come
//! out on every platform.

/// `cv::getOptimalDFTSize`: the smallest size at least `size` that factors into 2, 3 and 5.
pub fn optimal_dft_size(size: usize) -> usize {
    let mut n = size.max(1);
    loop {
        let mut m = n;
        for f in [2, 3, 5] {
            while m.is_multiple_of(f) {
                m /= f;
            }
        }
        if m == 1 {
            return n;
        }
        n += 1;
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct C {
    re: f32,
    im: f32,
}

#[allow(clippy::excessive_precision)]
const SIN_120: f32 = 0.86602540378443864676372317075294;
#[allow(clippy::excessive_precision)]
const FFT5_2: f32 = 0.559016994374947424102293417182819;
#[allow(clippy::excessive_precision)]
const FFT5_3: f32 = -0.951056516295153572116439333379382;
#[allow(clippy::excessive_precision)]
const FFT5_4: f32 = -1.538841768587626701285145288018455;
#[allow(clippy::excessive_precision)]
const FFT5_5: f32 = 0.363271264002680442947733378740309;

/// `DFTFactorize`.
fn factorize(mut n: usize) -> Vec<usize> {
    if n <= 5 {
        return vec![n];
    }
    let mut factors = Vec::new();
    let two = (((n - 1) ^ n) + 1) >> 1;
    if two > 1 {
        factors.push(two);
        n = if two == n { 1 } else { n / two };
    }
    let mut f = 3;
    while n > 1 {
        let d = n / f;
        if d * f == n {
            factors.push(f);
            n = d;
        } else {
            f += 2;
            if f * f > n {
                break;
            }
        }
    }
    if n > 1 {
        factors.push(n);
    }
    let nf = factors.len();
    let s = usize::from(factors[0] & 1 == 0);
    let mut i = s;
    while i < (nf + s) / 2 {
        factors.swap(i, nf - i - 1 + s);
        i += 1;
    }
    factors
}

fn bit_reversed(v: usize, bits: usize) -> usize {
    (0..bits).filter(|b| v & (1 << b) != 0).map(|b| 1 << (bits - 1 - b)).sum()
}

/// The permutation part of `DFTInit`.
fn permutation(n0: usize, factors: &[usize]) -> Vec<usize> {
    let mut itab = vec![0usize; n0];
    if n0 <= 5 {
        crate::parx::each_mut_enum(&mut (itab)[..], |i, t| {
            *t = i;
        });
        if n0 == 4 {
            itab[1] = 2;
            itab[2] = 1;
        }
        return itab;
    }
    let nf = factors.len();
    let mut radix = vec![0usize; nf + 2];
    let mut digits = vec![0usize; nf + 2];
    radix[nf] = 1;
    for i in 0..nf {
        radix[nf - i - 1] = radix[nf - i] * factors[nf - i - 1];
    }
    let n = factors[0];
    if n & 1 == 0 {
        let a = radix[1];
        let na2 = (n * a) >> 1;
        let na4 = na2 >> 1;
        if n <= 2 {
            itab[0] = 0;
            itab[1] = na2;
        } else {
            let m = n.trailing_zeros() as usize;
            let mut i = 0;
            while i + 4 <= n {
                let j = bit_reversed(i >> 2, m - 2) * a;
                itab[i] = j;
                itab[i + 1] = j + na2;
                itab[i + 2] = j + na4;
                itab[i + 3] = j + na2 + na4;
                i += 4;
            }
        }
        digits[1] += 1;
        if nf >= 2 {
            let mut i = n;
            let mut j = radix[2];
            while i < n0 {
                for k in 0..n {
                    itab[i + k] = itab[k] + j;
                }
                i += n;
                if i >= n0 {
                    break;
                }
                j += radix[2];
                let mut k = 1;
                loop {
                    digits[k] += 1;
                    if digits[k] < factors[k] {
                        break;
                    }
                    digits[k] = 0;
                    j = j + radix[k + 2] - radix[k];
                    k += 1;
                }
            }
        }
    } else {
        let mut i = 0;
        let mut j = 0;
        loop {
            itab[i] = j;
            i += 1;
            if i >= n0 {
                break;
            }
            j += radix[1];
            let mut k = 0;
            loop {
                digits[k] += 1;
                if digits[k] < factors[k] {
                    break;
                }
                digits[k] = 0;
                j = j + radix[k + 2] - radix[k];
                k += 1;
            }
        }
    }
    itab
}

/// `DFTTab`: cosine and sine of `2 pi / 2^m`, as the library writes them.
#[allow(clippy::excessive_precision, clippy::approx_constant)]
const DFT_TAB: [(f64, f64); 21] = [
    (1.00000000000000000, 0.00000000000000000),
    (-1.00000000000000000, 0.00000000000000000),
    (0.00000000000000000, 1.00000000000000000),
    (0.70710678118654757, 0.70710678118654746),
    (0.92387953251128674, 0.38268343236508978),
    (0.98078528040323043, 0.19509032201612825),
    (0.99518472667219693, 0.09801714032956060),
    (0.99879545620517241, 0.04906767432741802),
    (0.99969881869620425, 0.02454122852291229),
    (0.99992470183914450, 0.01227153828571993),
    (0.99998117528260111, 0.00613588464915448),
    (0.99999529380957619, 0.00306795676296598),
    (0.99999882345170188, 0.00153398018628477),
    (0.99999970586288223, 0.00076699031874270),
    (0.99999992646571789, 0.00038349518757140),
    (0.99999998161642933, 0.00019174759731070),
    (0.99999999540410733, 0.00009587379909598),
    (0.99999999885102686, 0.00004793689960307),
    (0.99999999971275666, 0.00002396844980842),
    (0.99999999992818922, 0.00001198422490507),
    (0.99999999998204725, 0.00000599211245264),
];

/// The twiddle part of `DFTInit`.
fn twiddles(n0: usize) -> Vec<C> {
    let mut wave = vec![C::default(); n0];
    let (mut wr, mut wi);
    if n0 & (n0 - 1) == 0 {
        let (c, s) = DFT_TAB[n0.trailing_zeros() as usize];
        wr = c;
        wi = -s;
    } else {
        let t = -std::f64::consts::PI * 2.0 / n0 as f64;
        wi = libm::sin(t);
        wr = (1.0 - wi * wi).sqrt();
    }
    let (w1r, w1i) = (wr, wi);
    let half = n0.div_ceil(2);
    wave[0] = C { re: 1.0, im: 0.0 };
    if n0 & 1 == 0 {
        wave[half] = C { re: -1.0, im: 0.0 };
    }
    for i in 1..half {
        wave[i] = C { re: wr as f32, im: wi as f32 };
        wave[n0 - i] = C { re: wr as f32, im: (-wi) as f32 };
        let t = wr * w1r - wi * w1i;
        wi = wr * w1i + wi * w1r;
        wr = t;
    }
    wave
}

/// The tables of one transform length, shared by all the rows and columns of an image.
#[derive(Debug)]
pub struct Plan {
    n: usize,
    factors: Vec<usize>,
    itab: Vec<usize>,
    wave: Vec<C>,
}

impl Plan {
    pub fn new(n: usize) -> Self {
        let factors = factorize(n);
        let itab = permutation(n, &factors);
        Plan { n, factors, itab, wave: twiddles(n) }
    }
}

/// What one call of `DFT` needs. `tab_size` and `wave` stay those of the full length when a real
/// transform asks for the complex one of half its length.
struct Sub<'a> {
    n: usize,
    factors: &'a [usize],
    first_factor: usize,
    tab_size: usize,
    itab: &'a [usize],
    wave: &'a [C],
    inverse: bool,
}

impl Plan {
    fn complex(&self, inverse: bool) -> Sub<'_> {
        Sub {
            n: self.n,
            factors: &self.factors,
            first_factor: self.factors[0],
            tab_size: self.n,
            itab: &self.itab,
            wave: &self.wave,
            inverse,
        }
    }

    /// The complex transform of half the length that a real transform of even length runs.
    fn halved(&self) -> Sub<'_> {
        let half = self.factors[0] >> 1;
        let (factors, first): (&[usize], usize) = if half == 1 { (&self.factors[1..], self.factors[1]) } else { (&self.factors, half) };
        Sub { n: self.n >> 1, factors, first_factor: first, tab_size: self.n, itab: &self.itab, wave: &self.wave, inverse: false }
    }
}

/// The last half of the four point butterfly of `DFT_VecR4<float>`.
#[inline(always)]
fn r4_tail(x0: C, x2w: C, x1w: C, x3w: C) -> (C, C, C, C) {
    let y0 = C { re: x0.re + x1w.re, im: x0.im + x1w.im };
    let y1 = C { re: x2w.re + x3w.re, im: x2w.im + x3w.im };
    let y2 = C { re: x0.re - x1w.re, im: x0.im - x1w.im };
    let y3 = C { re: x2w.re - x3w.re, im: x2w.im - x3w.im };
    let t = C { re: y3.im, im: -y3.re };
    (
        C { re: y0.re + y1.re, im: y0.im + y1.im },
        C { re: y2.re + t.re, im: y2.im + t.im },
        C { re: y0.re - y1.re, im: y0.im - y1.im },
        C { re: y2.re - t.re, im: y2.im - t.im },
    )
}

/// The shuffle at the start of `DFT`, out of place.
fn shuffle(c: &Sub<'_>, src: &[C], dst: &mut [C]) {
    let n = c.n;
    let tab_step = if c.tab_size == n {
        1
    } else if c.tab_size == n * 2 {
        2
    } else {
        c.tab_size / n
    };
    let conj = |v: C| if c.inverse { C { re: v.re, im: -v.im } } else { v };
    let mut i = 0;
    let mut t = 0;
    while i + 2 <= n {
        dst[i] = conj(src[c.itab[t]]);
        dst[i + 1] = conj(src[c.itab[t + tab_step]]);
        i += 2;
        t += 2 * tab_step;
    }
    if i < n {
        dst[n - 1] = conj(src[n - 1]);
    }
}

/// The butterflies of `DFT`, on data already shuffled.
fn butterflies(c: &Sub<'_>, dst: &mut [C]) {
    let n = c.n;
    let wave = c.wave;
    let mut size = 1usize;
    let mut dw0 = c.tab_size;
    let f0 = c.first_factor;
    if f0 & 1 == 0 {
        while size * 4 <= f0 {
            let nx = size;
            size *= 4;
            dw0 /= 4;
            let mut i = 0;
            while i < n {
                let (a, b, cc, d) = (i, i + nx, i + 2 * nx, i + 3 * nx);
                let (p0, p1, p2, p3) = r4_tail(dst[a], dst[cc], dst[b], dst[d]);
                dst[a] = p0;
                dst[b] = p1;
                dst[cc] = p2;
                dst[d] = p3;
                let mut dw = dw0;
                for j in 1..nx {
                    let (a, b, cc, d) = (i + j, i + j + nx, i + j + 2 * nx, i + j + 3 * nx);
                    let (x1, x2, x3) = (dst[b], dst[cc], dst[d]);
                    let (w1, w2, w3) = (wave[dw], wave[dw * 2], wave[dw * 3]);
                    let x1w = C { re: x1.re * w2.re - x1.im * w2.im, im: x1.re * w2.im + x1.im * w2.re };
                    let x3w = C { re: x3.re * w3.re - x3.im * w3.im, im: x3.re * w3.im + x3.im * w3.re };
                    let x2w = C { re: x2.re * w1.re - x2.im * w1.im, im: x2.re * w1.im + x2.im * w1.re };
                    let (p0, p1, p2, p3) = r4_tail(dst[a], x2w, x1w, x3w);
                    dst[a] = p0;
                    dst[b] = p1;
                    dst[cc] = p2;
                    dst[d] = p3;
                    dw += dw0;
                }
                i += size;
            }
        }
        while size < f0 {
            size *= 2;
            dw0 /= 2;
            let nx = size / 2;
            let mut i = 0;
            while i < n {
                let (a, b) = (dst[i], dst[i + nx]);
                dst[i] = C { re: a.re + b.re, im: a.im + b.im };
                dst[i + nx] = C { re: a.re - b.re, im: a.im - b.im };
                let mut dw = dw0;
                for j in 1..nx {
                    let (v0, v1) = (dst[i + j], dst[i + j + nx]);
                    let w = wave[dw];
                    let r1 = v1.re * w.re - v1.im * w.im;
                    let i1 = v1.im * w.re + v1.re * w.im;
                    dst[i + j] = C { re: v0.re + r1, im: v0.im + i1 };
                    dst[i + j + nx] = C { re: v0.re - r1, im: v0.im - i1 };
                    dw += dw0;
                }
                i += size;
            }
        }
    }
    let start = usize::from(f0 & 1 == 0);
    for &factor in c.factors.iter().skip(start) {
        size *= factor;
        dw0 /= factor;
        if factor == 3 {
            radix3(dst, n, size, dw0, wave);
        } else {
            radix5(dst, n, size, dw0, wave);
        }
    }
    if c.inverse {
        for v in dst.iter_mut().take(n) {
            v.im = -v.im;
        }
    }
}

fn dft(c: &Sub<'_>, src: &[C], dst: &mut [C]) {
    shuffle(c, src, dst);
    butterflies(c, dst);
}

fn radix3(dst: &mut [C], c_n: usize, n: usize, dw0: usize, wave: &[C]) {
    let nx = n / 3;
    let mut i = 0;
    while i < c_n {
        {
            let (v0, v1, v2) = (dst[i], dst[i + nx], dst[i + nx * 2]);
            let r1 = v1.re + v2.re;
            let i1 = v1.im + v2.im;
            let mut r0 = v0.re;
            let mut i0 = v0.im;
            let r2 = SIN_120 * (v1.im - v2.im);
            let i2 = SIN_120 * (v2.re - v1.re);
            dst[i] = C { re: r0 + r1, im: i0 + i1 };
            r0 -= 0.5 * r1;
            i0 -= 0.5 * i1;
            dst[i + nx] = C { re: r0 + r2, im: i0 + i2 };
            dst[i + nx * 2] = C { re: r0 - r2, im: i0 - i2 };
        }
        let mut dw = dw0;
        for j in 1..nx {
            let k = i + j;
            let (v0, v1, v2) = (dst[k], dst[k + nx], dst[k + nx * 2]);
            let (w1, w2) = (wave[dw], wave[dw * 2]);
            let r0 = v1.re * w1.re - v1.im * w1.im;
            let i0 = v1.re * w1.im + v1.im * w1.re;
            let i2 = v2.re * w2.re - v2.im * w2.im;
            let r2 = v2.re * w2.im + v2.im * w2.re;
            let r1 = r0 + i2;
            let i1 = i0 + r2;
            let r2b = SIN_120 * (i0 - r2);
            let i2b = SIN_120 * (i2 - r0);
            let mut r0b = v0.re;
            let mut i0b = v0.im;
            dst[k] = C { re: r0b + r1, im: i0b + i1 };
            r0b -= 0.5 * r1;
            i0b -= 0.5 * i1;
            dst[k + nx] = C { re: r0b + r2b, im: i0b + i2b };
            dst[k + nx * 2] = C { re: r0b - r2b, im: i0b - i2b };
            dw += dw0;
        }
        i += n;
    }
}

fn radix5(dst: &mut [C], c_n: usize, n: usize, dw0: usize, wave: &[C]) {
    let nx = n / 5;
    let mul = |v: C, w: C| (v.re * w.re - v.im * w.im, v.re * w.im + v.im * w.re);
    let mut i = 0;
    while i < c_n {
        let mut dw = 0;
        for j in 0..nx {
            let k0 = i + j;
            let k1 = k0 + nx * 2;
            let k2 = k1 + nx * 2;
            let (mut r3, mut i3) = mul(dst[k0 + nx], wave[dw]);
            let (r2a, i2a) = mul(dst[k2], wave[dw * 4]);
            let mut r1 = r3 + r2a;
            let mut i1 = i3 + i2a;
            r3 -= r2a;
            i3 -= i2a;
            let (mut r4, mut i4) = mul(dst[k1 + nx], wave[dw * 3]);
            let (r0a, i0a) = mul(dst[k1], wave[dw * 2]);
            let mut r2 = r4 + r0a;
            let mut i2 = i4 + i0a;
            r4 -= r0a;
            i4 -= i0a;
            let mut r0 = dst[k0].re;
            let mut i0 = dst[k0].im;
            let r5 = r1 + r2;
            let i5 = i1 + i2;
            dst[k0] = C { re: r0 + r5, im: i0 + i5 };
            r0 -= 0.25 * r5;
            i0 -= 0.25 * i5;
            r1 = FFT5_2 * (r1 - r2);
            i1 = FFT5_2 * (i1 - i2);
            r2 = -FFT5_3 * (i3 + i4);
            i2 = FFT5_3 * (r3 + r4);
            i3 *= -FFT5_5;
            r3 *= FFT5_5;
            i4 *= -FFT5_4;
            r4 *= FFT5_4;
            let r5b = r2 + i3;
            let i5b = i2 + r3;
            r2 -= i4;
            i2 -= r4;
            r3 = r0 + r1;
            i3 = i0 + i1;
            r0 -= r1;
            i0 -= i1;
            dst[k0 + nx] = C { re: r3 + r2, im: i3 + i2 };
            dst[k2] = C { re: r3 - r2, im: i3 - i2 };
            dst[k1] = C { re: r0 + r5b, im: i0 + i5b };
            dst[k1 + nx] = C { re: r0 - r5b, im: i0 - i5b };
            dw += dw0;
        }
        i += n;
    }
}

fn as_complex(v: &[f32]) -> Vec<C> {
    v.as_chunks::<2>().0.iter().map(|p| C { re: p[0], im: p[1] }).collect()
}

/// `RealDFT`: packed output, `re0 re1 im1 re2 im2 ... [re(n/2)]`.
fn real_dft(p: &Plan, src: &[f32], dst: &mut [f32]) {
    let n = p.n;
    if n == 1 {
        dst[0] = src[0];
        return;
    }
    if n == 2 {
        dst[1] = src[0] - src[1];
        dst[0] = src[0] + src[1];
        return;
    }
    if n & 1 == 1 {
        let mut z = vec![C::default(); n];
        z[0].re = src[0];
        let mut j = 1;
        while j < n {
            z[j].re = src[p.itab[j]];
            z[j + 1].re = src[p.itab[j + 1]];
            j += 2;
        }
        butterflies(&p.complex(false), &mut z);
        dst[0] = z[0].re;
        for (j, c) in z.iter().enumerate().take(n.div_ceil(2)).skip(1) {
            dst[j * 2 - 1] = c.re;
            dst[j * 2] = c.im;
        }
        return;
    }
    let n2 = n >> 1;
    let z = as_complex(&src[..n]);
    let mut out = vec![C::default(); n2];
    dft(&p.halved(), &z, &mut out);
    for (k, c) in out.iter().enumerate() {
        dst[k * 2] = c.re;
        dst[k * 2 + 1] = c.im;
    }
    let scale2 = 0.5f32;
    let mut t = dst[0] - dst[1];
    dst[0] += dst[1];
    dst[1] = t;
    let t0 = dst[n2];
    t = dst[n - 1];
    dst[n - 1] = dst[1];
    let mut j = 2;
    let mut w = 1;
    while j < n2 {
        let mut h2_re = scale2 * (dst[j + 1] + t);
        let mut h2_im = scale2 * (dst[n - j] - dst[j]);
        let h1_re = scale2 * (dst[j] + dst[n - j]);
        let h1_im = scale2 * (dst[j + 1] - t);
        let wv = p.wave[w];
        t = h2_re * wv.re - h2_im * wv.im;
        h2_im = h2_re * wv.im + h2_im * wv.re;
        h2_re = t;
        t = dst[n - j - 1];
        dst[j - 1] = h1_re + h2_re;
        dst[n - j - 1] = h1_re - h2_re;
        dst[j] = h1_im + h2_im;
        dst[n - j] = h2_im - h1_im;
        j += 2;
        w += 1;
    }
    if j <= n2 {
        dst[n2 - 1] = t0;
        dst[n2] = -t;
    }
}

/// `CCSIDFT`: the row stage of the inverse of a real image, on the row itself.
fn ccs_idft(p: &Plan, data: &mut [f32]) {
    let n = p.n;
    if n == 1 {
        return;
    }
    if n == 2 {
        let t = data[0] + data[1];
        data[1] = data[0] - data[1];
        data[0] = t;
        return;
    }
    if n & 1 == 1 {
        let mut z = vec![C::default(); n];
        // the row stage of an inverse holds the inverted permutation in `DFTInit`
        let mut inverse = vec![0usize; n];
        for (i, &k) in p.itab.iter().enumerate() {
            inverse[k] = i;
        }
        z[0].re = data[0];
        let n2 = n.div_ceil(2);
        for j in 1..n2 {
            let (k0, k1) = (inverse[j], inverse[n - j]);
            let (t0, t1) = (data[j * 2 - 1], data[j * 2]);
            z[k0] = C { re: t0, im: -t1 };
            z[k1] = C { re: t0, im: t1 };
        }
        butterflies(&p.complex(false), &mut z);
        data[0] = z[0].re;
        for j in (1..n).step_by(2) {
            data[j] = z[j].re;
            data[j + 1] = z[j + 1].re;
        }
        return;
    }
    let mut t = data[1];
    let (t0, t1) = (data[0] + data[n - 1], data[n - 1] - data[0]);
    data[0] = t0;
    data[1] = t1;
    let n2 = n.div_ceil(2);
    let mut j = 2;
    let mut w = 1;
    while j < n2 {
        let h1_re = t + data[n - j - 1];
        let h1_im = data[j] - data[n - j];
        let mut h2_re = t - data[n - j - 1];
        let mut h2_im = data[j] + data[n - j];
        let wv = p.wave[w];
        t = h2_re * wv.re + h2_im * wv.im;
        h2_im = h2_im * wv.re - h2_re * wv.im;
        h2_re = t;
        t = data[j + 1];
        let (a0, a1, a2, a3) = (h1_re - h2_im, -h1_im - h2_re, h1_re + h2_im, h1_im - h2_re);
        data[j] = a0;
        data[j + 1] = a1;
        data[n - j] = a2;
        data[n - j + 1] = a3;
        j += 2;
        w += 1;
    }
    if j <= n2 {
        let a0 = t * 2.0;
        let a1 = data[n2] * 2.0;
        data[n2] = a0;
        data[n2 + 1] = a1;
    }
    let z = as_complex(&data[..n]);
    let mut out = vec![C::default(); n2];
    dft(&p.halved(), &z, &mut out);
    for (k, c) in out.iter().enumerate() {
        data[k * 2] = c.re;
        data[k * 2 + 1] = -c.im;
    }
}

/// The transform of the complex columns of a packed plane, those between the first one and the last
/// one of an even width, each held by two columns of samples.
fn complex_columns(data: &mut [f32], w: usize, h: usize, sub: &Sub<'_>) {
    /// The columns gathered in one walk down the plane.
    const TOGETHER: usize = 8;
    let count = w.saturating_sub(1) / 2;
    if count == 0 || h == 0 {
        return;
    }
    let mut columns = vec![C::default(); count * h];
    let plane = &*data;
    crate::parx::chunks_mut_enum_init(
        &mut columns[..],
        TOGETHER * h,
        || vec![C::default(); TOGETHER * h],
        |i, part, gathered| {
            let n = part.len() / h;
            for (y, line) in plane.chunks_exact(w).take(h).enumerate() {
                for k in 0..n {
                    let x = 1 + 2 * (i * TOGETHER + k);
                    gathered[k * h + y] = C { re: line[x], im: line[x + 1] };
                }
            }
            part.chunks_exact_mut(h).zip(gathered.chunks_exact(h)).for_each(|(to, from)| dft(sub, from, to));
        },
    );
    crate::parx::chunks_mut_enum(&mut data[..w * h], w, |y, line| {
        for (k, pair) in line[1..].as_chunks_mut::<2>().0.iter_mut().take(count).enumerate() {
            let v = columns[k * h + y];
            (pair[0], pair[1]) = (v.re, v.im);
        }
    });
}

/// `cv::dft(src, dst, DFT_REAL_OUTPUT)`: rows then columns, in the packed layout of the library.
pub fn dft_real_2d(src: &[f32], w: usize, h: usize, dst: &mut [f32], row: &Plan, col: &Plan) {
    crate::parx::chunks_mut_enum(&mut dst[..w * h], w.max(1), |y, line| real_dft(row, &src[y * w..(y + 1) * w], line));
    let sub = col.complex(false);
    let even = w & 1 == 0;
    let mut b0 = vec![C::default(); h];
    let mut d0 = vec![C::default(); h];
    // Column stage: the first column, and the last one of an even width, are real.
    let pack = |d: &[C], x: usize, out: &mut [f32]| {
        out[x] = d[0].re;
        let mut y = 1;
        let mut k = 1;
        while y < h {
            out[y * w + x] = d[k].re;
            if y + 1 < h {
                out[(y + 1) * w + x] = d[k].im;
            }
            y += 2;
            k += 1;
        }
    };
    if even {
        crate::parx::each_mut_enum(&mut (b0)[..], |y, v| {
            *v = C { re: dst[y * w + w - 1], im: 0.0 };
        });
        dft(&sub, &b0, &mut d0);
        pack(&d0, w - 1, dst);
    }
    crate::parx::each_mut_enum(&mut (b0)[..], |y, v| {
        *v = C { re: dst[y * w], im: 0.0 };
    });
    dft(&sub, &b0, &mut d0);
    pack(&d0, 0, dst);
    complex_columns(dst, w, h, &sub);
}

/// `cv::idft(data, data)` of a packed spectrum, without scaling: columns then rows.
pub fn idft_ccs_2d(data: &mut [f32], w: usize, h: usize, row: &Plan, col: &Plan) {
    let sub = col.complex(true);
    let even = w & 1 == 0;
    let mut b = vec![C::default(); h];
    let mut d = vec![C::default(); h];
    // `ExpandCCS` of a real column.
    let expand = |x: usize, b: &mut [C], data: &[f32]| {
        b[0] = C { re: data[x], im: 0.0 };
        for i in 1..h.div_ceil(2) {
            let (re, im) = (data[(2 * i - 1) * w + x], data[2 * i * w + x]);
            b[i] = C { re, im };
            b[h - i] = C { re, im: -im };
        }
        if h & 1 == 0 {
            b[h / 2] = C { re: data[(h - 1) * w + x], im: 0.0 };
        }
    };
    if even {
        expand(w - 1, &mut b, data);
        dft(&sub, &b, &mut d);
        crate::parx::chunks_mut_enum(&mut (data)[..], w, |y, row_out| {
            if y >= h {
                return;
            }
            row_out[w - 1] = d[y].re;
        });
    }
    expand(0, &mut b, data);
    dft(&sub, &b, &mut d);
    crate::parx::chunks_mut_enum(&mut (data)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        row_out[0] = d[y].re;
    });
    complex_columns(data, w, h, &sub);
    crate::parx::chunks_mut(&mut data[..w * h], w.max(1), |line| ccs_idft(row, line));
}

/// A packed spectrum of width `w` and height `h` made slot by slot on every core: `real(o)` for the
/// slots that hold a real number, `pair(o0, o1)` for those of a complex one.
fn slots(w: usize, h: usize, real: impl Fn(usize) -> f32, pair: impl Fn(usize, usize) -> (f32, f32) + Sync + Send) -> Vec<f32> {
    let mut c = vec![0f32; w * h];
    // the pairs of a row lie side by side
    let last = w - usize::from(w & 1 == 0);
    crate::parx::chunks_mut_enum(&mut c, w.max(1), |y, line| {
        for x in (1..last).step_by(2) {
            (line[x], line[x + 1]) = pair(y * w + x, y * w + x + 1);
        }
    });
    // those of the first column, and of the last of an even width, one below the other
    for x in if w & 1 == 1 { vec![0] } else { vec![0, w - 1] } {
        c[x] = real(x);
        if h & 1 == 0 {
            c[(h - 1) * w + x] = real((h - 1) * w + x);
        }
        for y in (1..h.saturating_sub(1)).step_by(2) {
            (c[y * w + x], c[(y + 1) * w + x]) = pair(y * w + x, (y + 1) * w + x);
        }
    }
    c
}

/// The product of a packed spectrum and the conjugate of another.
fn product(fa: &[f32], fb: &[f32], w: usize, h: usize) -> Vec<f32> {
    slots(
        w,
        h,
        |o| fa[o] * fb[o],
        |o0, o1| {
            let (ar, ai, br, bi) = (f64::from(fa[o0]), f64::from(fa[o1]), f64::from(fb[o0]), f64::from(fb[o1]));
            ((ar * br + ai * bi) as f32, (ai * br - ar * bi) as f32)
        },
    )
}

/// A `w` by `h` plane in the corner of one of `n` by `m` zeros.
fn padded(src: &[f32], (w, h): (usize, usize), (n, m): (usize, usize)) -> Vec<f32> {
    let mut out = vec![0f32; m * n];
    crate::parx::chunks_mut_enum(&mut out[..h * n], n.max(1), |y, row| row[..w].copy_from_slice(&src[y * w..(y + 1) * w]));
    out
}

/// `cv::phaseCorrelate(a, b, window, &response)`: returns `(dx, dy, response)`.
pub fn phase_correlate(a: &[f32], b: &[f32], w: usize, h: usize, window: Option<&[f32]>) -> (f64, f64, f64) {
    phase_correlate_each(a, &[b], w, h, window)[0]
}

/// [`phase_correlate`] of `a` with each of `others`: the spectrum of `a` is worked out once.
pub fn phase_correlate_each(a: &[f32], others: &[&[f32]], w: usize, h: usize, window: Option<&[f32]>) -> Vec<(f64, f64, f64)> {
    let m = optimal_dft_size(h);
    let n = optimal_dft_size(w);
    let pad = |src: &[f32]| padded(src, (w, h), (n, m));
    let window = window.map(pad);
    let (row, col) = (Plan::new(n), Plan::new(m));
    let spectrum = |src: &[f32]| -> Vec<f32> {
        let mut plane = pad(src);
        if let Some(window) = &window {
            crate::parx::each_mut_zip(&mut plane[..], &window[..], |x, z| *x *= *z);
        }
        let mut out = vec![0f32; m * n];
        dft_real_2d(&plane, n, m, &mut out, &row, &col);
        out
    };
    let f1 = spectrum(a);
    others.iter().map(|b| peak_of(&f1, &spectrum(b), (n, m), &row, &col)).collect()
}

/// The peak of the phase correlation of two spectra of `(n, m)` samples.
fn peak_of(f1: &[f32], f2: &[f32], (n, m): (usize, usize), row: &Plan, col: &Plan) -> (f64, f64, f64) {
    // mulSpectrums(FFT1, FFT2, P, 0, conjB = true)
    let real = |o: usize| {
        // the magnitude of a real slot is its absolute value
        let v = f1[o] * f2[o];
        v / (v.abs() + f32::EPSILON)
    };
    let pair = |o0: usize, o1: usize| {
        let (ar, ai, br, bi) = (f64::from(f1[o0]), f64::from(f1[o1]), f64::from(f2[o0]), f64::from(f2[o1]));
        // the product goes through single precision before it is used again
        let pr = f64::from((ar * br + ai * bi) as f32);
        let pi = f64::from((ai * br - ar * bi) as f32);
        // magSpectrums keeps the magnitude in the first slot of the pair and zero in the other
        let mag = f64::from((pr * pr + pi * pi).sqrt() as f32);
        let denom = mag * mag + f64::from(f32::EPSILON);
        ((pr * mag / denom) as f32, (pi * mag / denom) as f32)
    };
    let mut c = slots(n, m, real, pair);
    idft_ccs_2d(&mut c, n, m, row, col);
    // fftShift
    let (xm, ym) = (n >> 1, m >> 1);
    let mut shifted = vec![0f32; m * n];
    if n > 0 && m > 0 {
        crate::parx::chunks_exact_mut_enum(&mut shifted, n, |y, row| {
            let sy = (y + m - ym) % m;
            let srow = &c[sy * n..(sy + 1) * n];
            for (x, slot) in row.iter_mut().enumerate() {
                *slot = srow[(x + n - xm) % n];
            }
        });
    }
    // the first of the greatest samples
    let highest = |found: Option<usize>, i: usize| match found {
        Some(at) if shifted[i] <= shifted[at] || shifted[i].is_nan() => found,
        _ => Some(i),
    };
    let peak = if shifted.first().is_none_or(|v| v.is_nan()) {
        0
    } else {
        crate::parx::blocks(&shifted, |first, part| (first..first + part.len()).filter(|i| !shifted[*i].is_nan()).fold(None, highest))
            .into_iter()
            .flatten()
            .fold(None, highest)
            .unwrap_or(0)
    };
    let (py, px) = ((peak / n) as i64, (peak % n) as i64);
    let (minr, maxr) = ((py - 2).max(0), (py + 2).min(m as i64 - 1));
    let (minc, maxc) = ((px - 2).max(0), (px + 2).min(n as i64 - 1));
    let (mut cx, mut cy, mut sum) = (0f64, 0f64, 0f64);
    for y in minr..=maxr {
        for x in minc..=maxc {
            let v = f64::from(shifted[y as usize * n + x as usize]);
            cx += x as f64 * v;
            cy += y as f64 * v;
            sum += v;
        }
    }
    let response = sum / (m * n) as f64;
    let s = sum + f64::EPSILON;
    (n as f64 / 2.0 - cx / s, m as f64 / 2.0 - cy / s, response)
}

fn dft_cross_corr(img: &[f32], w: usize, h: usize, tpl: &[f32], tw: usize, th: usize) -> (Vec<f32>, usize, usize) {
    let m = optimal_dft_size(h);
    let n = optimal_dft_size(w);
    let (row, col) = (Plan::new(n), Plan::new(m));
    let (mut fa, mut fb) = (vec![0f32; m * n], vec![0f32; m * n]);
    dft_real_2d(&padded(img, (w, h), (n, m)), n, m, &mut fa, &row, &col);
    dft_real_2d(&padded(tpl, (tw, th), (n, m)), n, m, &mut fb, &row, &col);
    let mut c = product(&fa, &fb, n, m);
    idft_ccs_2d(&mut c, n, m, &row, &col);
    (c, m, n)
}

/// The sums `a(x + d) b(x)` of planes padded with zeros to one common size, for every shift `d`:
/// the transforms are made once for each plane and used with as many others as needed.
#[derive(Debug)]
pub struct Correlator {
    /// The padded size.
    pub width: usize,
    pub height: usize,
    row: Plan,
    col: Plan,
}

impl Correlator {
    /// For planes whose widths add up to `width` at most, and their heights to `height`: no shift
    /// wraps onto another one.
    pub fn new(width: usize, height: usize) -> Self {
        let (width, height) = (optimal_dft_size(width), optimal_dft_size(height));
        Self { width, height, row: Plan::new(width), col: Plan::new(height) }
    }

    /// The transform of a `w` by `h` plane.
    pub fn forward(&self, src: &[f32], w: usize, h: usize) -> Vec<f32> {
        let (n, m) = (self.width, self.height);
        let pad = padded(src, (w, h), (n, m));
        let mut out = vec![0f32; m * n];
        dft_real_2d(&pad, n, m, &mut out, &self.row, &self.col);
        out
    }

    /// The sums for two transforms: a negative shift is counted from the far edge.
    pub fn correlate(&self, fa: &[f32], fb: &[f32]) -> Vec<f32> {
        let (n, m) = (self.width, self.height);
        let mut c = product(fa, fb, n, m);
        idft_ccs_2d(&mut c, n, m, &self.row, &self.col);
        let k = 1.0 / (n * m) as f32;
        crate::parx::each_mut(&mut c, |v| *v *= k);
        c
    }
}

fn summed_areas_f64(img: &[f32], w: usize, h: usize, need_sum: bool) -> (Vec<f64>, Vec<f64>) {
    let mut sum = if need_sum { vec![0f64; (w + 1) * (h + 1)] } else { Vec::new() };
    let mut sq = vec![0f64; (w + 1) * (h + 1)];
    // The sums along each row, then down the columns.
    let areas = |table: &mut [f64], of: &(dyn Fn(f64) -> f64 + Sync)| {
        crate::parx::chunks_mut_enum(&mut table[w + 1..], w + 1, |y, row| {
            let mut sum = 0f64;
            for (slot, v) in row[1..].iter_mut().zip(&img[y * w..][..w]) {
                sum += of(f64::from(*v));
                *slot = sum;
            }
        });
        crate::parx::taps::columns(table, w + 1, |_, rows| {
            for y in 2..rows.len() {
                let (above, below) = rows.split_at_mut(y);
                below[0].iter_mut().zip(&*above[y - 1]).for_each(|(v, up)| *v += up);
            }
        });
    };
    if need_sum {
        areas(&mut sum, &|v| v);
    }
    areas(&mut sq, &|v| v * v);
    (sum, sq)
}

/// OpenCV `TM_CCOEFF_NORMED` computed via 2D FFT cross-correlation + summed-area tables.
pub fn match_template_ccoeff_normed(img: &[f32], w: usize, h: usize, tpl: &[f32], tw: usize, th: usize) -> (Vec<f32>, usize, usize) {
    let (rw, rh) = (w + 1 - tw, h + 1 - th);
    let tmean = tpl.iter().map(|v| f64::from(*v)).sum::<f64>() / tpl.len() as f64;
    let zero: Vec<f32> = crate::parx::map_collect(tpl, |v| (f64::from(*v) - tmean) as f32);
    let tnorm: f64 = tpl.iter().map(|v| (f64::from(*v) - tmean).powi(2)).sum();
    let (c, m, n) = dft_cross_corr(img, w, h, &zero, tw, th);
    let scale = 1.0 / (m * n) as f64;
    let (sum, sq) = summed_areas_f64(img, w, h, true);
    let area = (tw * th) as f64;
    let mut out = vec![0f32; rw * rh];
    crate::parx::chunks_mut_enum(&mut (out)[..], rw, |y, row_out| {
        if y >= rh {
            return;
        }
        for x in 0..rw {
            let box_of =
                |t: &[f64]| t[(y + th) * (w + 1) + x + tw] - t[y * (w + 1) + x + tw] - t[(y + th) * (w + 1) + x] + t[y * (w + 1) + x];
            let s = box_of(&sum);
            let var = (box_of(&sq) - s * s / area).max(0.0);
            let denom = (var * tnorm).sqrt();
            let num = f64::from(c[y * n + x]) * scale;
            row_out[x] = if num.abs() < denom {
                (num / denom) as f32
            } else if num.abs() < denom * 1.125 {
                if num > 0.0 { 1.0 } else { -1.0 }
            } else {
                0.0
            };
        }
    });
    (out, rw, rh)
}

/// OpenCV `TM_CCORR_NORMED` computed via 2D FFT cross-correlation + summed-area table.
pub fn match_template_ccorr_normed(img: &[f32], w: usize, h: usize, tpl: &[f32], tw: usize, th: usize) -> Vec<f32> {
    let (rw, rh) = (w + 1 - tw, h + 1 - th);
    let tnorm: f64 = tpl.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
    let (c, m, n) = dft_cross_corr(img, w, h, tpl, tw, th);
    let scale = 1.0 / (m * n) as f64;
    let (_, sq) = summed_areas_f64(img, w, h, false);
    let mut out = vec![0f32; rw * rh];
    crate::parx::chunks_mut_enum(&mut (out)[..], rw, |y, row_out| {
        if y >= rh {
            return;
        }
        for x in 0..rw {
            let isq =
                (sq[(y + th) * (w + 1) + x + tw] - sq[y * (w + 1) + x + tw] - sq[(y + th) * (w + 1) + x] + sq[y * (w + 1) + x]).max(0.0);
            let denom = (isq * tnorm).sqrt();
            let num = f64::from(c[y * n + x]) * scale;
            let mut r = if denom > 0.0 { (num / denom) as f32 } else { 0.0 };
            if !r.is_finite() {
                r = 0.0;
            }
            row_out[x] = r.clamp(-1.0, 1.0);
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optimal_sizes_factor_into_small_primes() {
        assert_eq!(optimal_dft_size(64), 64);
        assert_eq!(optimal_dft_size(56), 60);
        assert_eq!(optimal_dft_size(97), 100);
    }

    /// The values come from OpenCV 4.12 without IPP on the same numbers.
    #[test]
    fn phase_correlation_follows_the_reference() {
        let a: Vec<f32> = (0..256).map(|i| ((i * i * 7 + 3 * i) % 1009) as f32 / 1009.0).collect();
        let mut b = vec![0f32; 256];
        for y in 0..16 {
            for x in 0..16 {
                b[((y + 2) % 16) * 16 + (x + 13) % 16] = a[y * 16 + x];
            }
        }
        let (dx, dy, resp) = phase_correlate(&a, &b, 16, 16, None);
        assert_eq!(dx, -3.0000000176657817);
        assert_eq!(dy, 2.00000008860886);
        assert_eq!(resp, 1.0000010061283322);
    }

    /// Lengths with odd factors go through the other butterflies: a real transform and its inverse
    /// give the image back, multiplied by the number of samples.
    #[test]
    fn inverse_undoes_the_transform_at_every_kind_of_size() {
        for (w, h) in [(16usize, 16usize), (15, 16), (16, 15), (75, 45), (90, 48), (96, 60)] {
            let src: Vec<f32> = (0..w * h).map(|i| ((i * 37 % 101) as f32) / 101.0).collect();
            let (row, col) = (Plan::new(w), Plan::new(h));
            let mut f = vec![0f32; w * h];
            dft_real_2d(&src, w, h, &mut f, &row, &col);
            idft_ccs_2d(&mut f, w, h, &row, &col);
            let n = (w * h) as f32;
            for (got, want) in f.iter().zip(&src) {
                assert!((got / n - want).abs() < 2e-4, "{w}x{h}: {} against {want}", got / n);
            }
        }
    }
}
