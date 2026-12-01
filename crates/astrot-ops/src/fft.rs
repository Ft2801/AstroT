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

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Complex {
    /// The real part.
    pub re: f64,
    /// The imaginary part.
    pub im: f64,
}

impl Complex {
    /// The sample `re + i im`.
    pub fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// The same number turned the other way round the real axis.
    pub fn conj(self) -> Self {
        Self { re: self.re, im: -self.im }
    }

    /// The square of the distance of the sample from the origin: the modulus squared.
    pub fn norm_sq(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    /// The distance of the sample from the origin.
    pub fn norm(self) -> f64 {
        self.norm_sq().sqrt()
    }

    /// The angle of the sample, between minus and plus pi.
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    /// The sample of a modulus and an angle: `m (cos a + i sin a)`, the way `fft_to_freq` of
    /// the engine rebuilds a spectrum from the two images of a transform.
    pub fn from_polar(m: f64, a: f64) -> Self {
        Self { re: m * a.cos(), im: m * a.sin() }
    }
}

impl std::ops::Add for Complex {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self { re: self.re + rhs.re, im: self.im + rhs.im }
    }
}

impl std::ops::Sub for Complex {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self { re: self.re - rhs.re, im: self.im - rhs.im }
    }
}

impl std::ops::Mul for Complex {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        Self { re: self.re * rhs.re - self.im * rhs.im, im: self.re * rhs.im + self.im * rhs.re }
    }
}

impl std::ops::Mul<f64> for Complex {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self {
        Self { re: self.re * rhs, im: self.im * rhs }
    }
}

/// Whether a length is one the radix two transform walks on its own.
fn is_power_of_two(n: usize) -> bool {
    n > 0 && (n & (n - 1)) == 0
}

/// The Cooley and Tukey transform of a length that is a power of two, the samples being put
/// back in the order of the bit reversal first. `inverse` turns the twiddle factors the other
/// way, which is the only thing that changes; nothing is scaled, either way.
fn fft_radix2(x: &mut [Complex], inverse: bool) {
    let n = x.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            x.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let angle = 2.0 * std::f64::consts::PI / len as f64 * if inverse { 1.0 } else { -1.0 };
        let step = Complex::new(angle.cos(), angle.sin());
        let half = len / 2;
        let mut i = 0usize;
        while i < n {
            let mut w = Complex::new(1.0, 0.0);
            for k in 0..half {
                let (u, v) = (x[i + k], x[i + k + half] * w);
                x[i + k] = u + v;
                x[i + k + half] = u - v;
                w = w * step;
            }
            i += len;
        }
        len <<= 1;
    }
}

/// Precomputed chirp and transformed kernel for Bluestein's FFT of fixed length `n`, reused
/// across every row or column of the same size in 2-D transforms.
struct BluesteinPlan {
    n: usize,
    m: usize,
    chirp: Vec<Complex>,
    kernel_fft: Vec<Complex>,
    inv_m: f64,
}

impl BluesteinPlan {
    fn new(n: usize, inverse: bool) -> Self {
        let m = (2 * n - 1).next_power_of_two();
        let sign = if inverse { 1.0 } else { -1.0 };
        let mut chirp = Vec::with_capacity(n);
        let mut kernel_fft = vec![Complex::default(); m];
        for k in 0..n {
            let kf = k as f64;
            let angle = sign * std::f64::consts::PI * kf * kf / n as f64;
            let c = Complex::new(angle.cos(), angle.sin());
            chirp.push(c);
            // The chirp of the convolution is even, so the sample of `m - k` is the one of `k`.
            let cc = c.conj();
            kernel_fft[k] = cc;
            if k > 0 {
                kernel_fft[m - k] = cc;
            }
        }
        fft_radix2(&mut kernel_fft, false);
        Self { n, m, chirp, kernel_fft, inv_m: 1.0 / m as f64 }
    }

    fn exec(&self, x: &mut [Complex], a: &mut [Complex]) {
        let a = &mut a[..self.m];
        a.fill(Complex::default());
        for k in 0..self.n {
            a[k] = x[k] * self.chirp[k];
        }
        fft_radix2(a, false);
        for (ai, &ki) in a.iter_mut().zip(&self.kernel_fft) {
            *ai = *ai * ki;
        }
        fft_radix2(a, true);
        for (k, xk) in x.iter_mut().enumerate() {
            // The transform of the convolution is not the one that divides, so it is divided here.
            *xk = self.chirp[k] * a[k] * self.inv_m;
        }
    }
}

/// The Bluestein transform of a length that is not a power of two: the transform is rewritten
/// as a convolution with a chirp, `jk` being half of `j^2 + k^2 - (j - k)^2`, and the
/// convolution is run on the next power of two above twice the length, where the radix two
/// transform walks.
fn fft_bluestein(x: &mut [Complex], inverse: bool) {
    let plan = BluesteinPlan::new(x.len(), inverse);
    let mut a = vec![Complex::default(); plan.m];
    plan.exec(x, &mut a);
}

#[inline]
fn fft_line(x: &mut [Complex], plan: Option<&BluesteinPlan>, scratch: &mut Vec<Complex>, inverse: bool) {
    let n = x.len();
    if n < 2 {
        return;
    }
    if let Some(p) = plan {
        if scratch.len() < p.m {
            scratch.resize(p.m, Complex::default());
        }
        p.exec(x, scratch);
    } else {
        fft_radix2(x, inverse);
    }
    if inverse {
        let nf = n as f64;
        for v in x.iter_mut() {
            v.re /= nf;
            v.im /= nf;
        }
    }
}

/// The transform of one row of samples, `X_k` being the sum of every `x_j` turned by
/// `2 pi j k / n` backwards. Nothing is scaled.
pub fn fft(x: &mut [Complex]) {
    let n = x.len();
    if n < 2 {
        return;
    }
    if is_power_of_two(n) { fft_radix2(x, false) } else { fft_bluestein(x, false) }
}

/// The transform that comes back, `x_j` being the sum of every `X_k` turned by
/// `2 pi j k / n` forwards and divided by the number of samples.
pub fn ifft(x: &mut [Complex]) {
    let n = x.len();
    if n < 2 {
        return;
    }
    if is_power_of_two(n) {
        fft_radix2(x, true)
    } else {
        fft_bluestein(x, true)
    }
    let n = n as f64;
    for v in x.iter_mut() {
        v.re /= n;
        v.im /= n;
    }
}

/// The transform of a whole plane, `data[y * width + x]`: every row first, then every column,
/// as `fftwf_plan_dft_2d` walks them, reusing `cols` as the transposed column scratch buffer.
fn along_with_scratch(data: &mut [Complex], width: usize, height: usize, inverse: bool, cols: &mut Vec<Complex>) {
    // Every row is its own transform, and so is every column: the rows run on every core, the
    // columns too once the plane is turned on its side, each transform the same as alone.
    use rayon::prelude::*;
    if width == 0 || height == 0 {
        return;
    }
    let row_plan = (width >= 2 && !is_power_of_two(width)).then(|| BluesteinPlan::new(width, inverse));
    data.par_chunks_mut(width).for_each_init(Vec::new, |scratch, line| {
        fft_line(line, row_plan.as_ref(), scratch, inverse);
    });
    let col_plan = (height >= 2 && !is_power_of_two(height)).then(|| BluesteinPlan::new(height, inverse));
    cols.resize(width * height, Complex::default());
    let cols_slice = &mut cols[..width * height];
    cols_slice.par_chunks_mut(height).enumerate().for_each_init(Vec::new, |scratch, (x, col)| {
        for (y, v) in col.iter_mut().enumerate() {
            *v = data[y * width + x];
        }
        fft_line(col, col_plan.as_ref(), scratch, inverse);
    });
    crate::parx::chunks_mut_enum(&mut data[..], width, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            *v = cols_slice[x * height + y];
        }
    });
}

/// `fftwf_plan_dft_2d(height, width, ..., FFTW_FORWARD, ...)`: the rows and then the columns of
/// a plane of `width` x `height` samples.
pub fn fft2(data: &mut [Complex], width: usize, height: usize) {
    let mut cols = Vec::new();
    along_with_scratch(data, width, height, false, &mut cols);
}

/// Like [`fft2`], reusing `scratch` across repeated transforms of the same size.
pub fn fft2_with_scratch(data: &mut [Complex], width: usize, height: usize, scratch: &mut Vec<Complex>) {
    along_with_scratch(data, width, height, false, scratch);
}

/// The same plan walked the other way, `FFTW_BACKWARD`, with the number of samples divided out.
pub fn ifft2(data: &mut [Complex], width: usize, height: usize) {
    let mut cols = Vec::new();
    along_with_scratch(data, width, height, true, &mut cols);
}

/// Like [`ifft2`], reusing `scratch` across repeated transforms of the same size.
pub fn ifft2_with_scratch(data: &mut [Complex], width: usize, height: usize, scratch: &mut Vec<Complex>) {
    along_with_scratch(data, width, height, true, scratch);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of `n` samples, the value of the k-th being `sin(k) + 0.5 cos(3 k)`, which holds
    /// energy in more than one bin.
    fn row(n: usize) -> Vec<Complex> {
        (0..n).map(|k| Complex::new((k as f64).sin() + 0.5 * (3.0 * k as f64).cos(), 0.0)).collect()
    }

    #[test]
    fn a_constant_has_energy_in_the_first_sample_alone() {
        let mut x = vec![Complex::new(2.0, 0.0); 16];
        fft(&mut x);
        assert!((x[0].re - 32.0).abs() < 1e-9, "{:?}", x[0]);
        assert!(x[1..].iter().all(|v| v.norm() < 1e-9), "{x:?}");
    }

    #[test]
    fn a_row_comes_back_as_it_was() {
        for n in [1usize, 2, 6, 16, 64, 100, 128] {
            let mut x = row(n);
            let was = x.clone();
            fft(&mut x);
            ifft(&mut x);
            for (a, b) in x.iter().zip(was.iter()) {
                assert!((a.re - b.re).abs() < 1e-9 && a.im.abs() < 1e-9, "n {n}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_plane_comes_back_as_it_was() {
        for (w, h) in [(8usize, 8usize), (16, 4), (7, 5), (13, 11)] {
            let mut data: Vec<Complex> = (0..w * h).map(|i| Complex::new((i as f64 * 0.37).sin(), 0.0)).collect();
            let was = data.clone();
            fft2(&mut data, w, h);
            ifft2(&mut data, w, h);
            for (a, b) in data.iter().zip(was.iter()) {
                assert!((a.re - b.re).abs() < 1e-9 && a.im.abs() < 1e-9, "{w}x{h}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn parseval_holds() {
        let n = 64usize;
        let x = row(n);
        let mut f = x.clone();
        fft(&mut f);
        let spatial: f64 = x.iter().map(|v| v.norm_sq()).sum();
        let spectral: f64 = f.iter().map(|v| v.norm_sq()).sum();
        assert!((spectral / n as f64 - spatial).abs() < 1e-9, "{spatial} {spectral}");
    }

    #[test]
    fn the_first_sample_of_a_transform_is_the_sum() {
        // A plane whose samples add up to a known number keeps it in the corner of the
        // spectrum, wherever the low frequencies are put.
        let (w, h) = (6usize, 5usize);
        let mut data = vec![Complex::new(0.1, 0.0); w * h];
        fft2(&mut data, w, h);
        assert!((data[0].re - 3.0).abs() < 1e-9, "{:?}", data[0]);
        assert!(data[0].im.abs() < 1e-9);
        assert_eq!(Complex::from_polar(2.0, 0.0), Complex::new(2.0, 0.0));
        assert!((Complex::from_polar(2.0, std::f64::consts::FRAC_PI_2).im - 2.0).abs() < 1e-12);
        assert!((Complex::new(3.0, 4.0).norm() - 5.0).abs() < 1e-12);
        assert!((Complex::new(1.0, 1.0).arg() - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
    }
}
