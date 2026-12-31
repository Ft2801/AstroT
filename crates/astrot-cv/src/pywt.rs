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
// This file reproduces the behaviour of PyWavelets (hosted at
// https://github.com/PyWavelets/pywt), which is licensed under MIT.
// Original copyright (C) 2006-2012 Filip Wasilewski, 2012-2025 The PyWavelets Developers.
// -----------------------------------------------------------------------------

//! PyWavelets 1.8 `wavedecn` / `waverecn` of a float32 plane in the default `symmetric` mode, as
//! its C kernels compute them (`downsampling_convolution`, `upsampling_convolution_valid_sf`):
//! float32 filters, float32 sums in the order of the loops, axis 0 then axis 1 on the way down,
//! axis 1 then axis 0 on the way up.

/// The sample types PyWavelets transforms: float32 and float64, each with filters of its own
/// precision.
pub trait Real:
    Copy
    + Default
    + Send
    + Sync
    + std::ops::Add<Output = Self>
    + std::ops::Mul<Output = Self>
    + std::ops::AddAssign
    + std::ops::Neg<Output = Self>
{
    fn from_f64(v: f64) -> Self;
    /// A decimal literal of the C sources rounded straight to this precision.
    fn literal(s: &str) -> Self;
}

impl Real for f32 {
    fn from_f64(v: f64) -> Self {
        v as f32
    }

    fn literal(s: &str) -> Self {
        s.parse().unwrap_or(0.0)
    }
}

impl Real for f64 {
    fn from_f64(v: f64) -> Self {
        v
    }

    fn literal(s: &str) -> Self {
        s.parse().unwrap_or(0.0)
    }
}

/// The Coiflet filters as `wavelets.c` builds them: the template of `wavelets_coeffs.template.h`
/// times `sqrt(2)`, both in the precision of the filters.
fn coiflet<T: Real>(template: &[&str]) -> Wavelet<T> {
    let n = template.len();
    let c: Vec<T> = template.iter().map(|s| T::literal(s)).collect();
    let s2 = T::literal("1.4142135623730951454746218587388284504413604736328125");
    let sign = |odd: bool, v: T| if odd { -v } else { v };
    Wavelet {
        rec_lo: (0..n).map(|i| c[i] * s2).collect(),
        dec_lo: (0..n).map(|i| c[n - 1 - i] * s2).collect(),
        rec_hi: (0..n).map(|i| sign(i % 2 == 1, c[n - 1 - i]) * s2).collect(),
        dec_hi: (0..n).map(|i| sign((n - 1 - i) % 2 == 1, c[i]) * s2).collect(),
    }
}

/// The four filters of a wavelet in the precision of the samples, as PyWavelets keeps them.
#[derive(Debug, Clone)]
pub struct Wavelet<T> {
    pub dec_lo: Vec<T>,
    pub dec_hi: Vec<T>,
    pub rec_lo: Vec<T>,
    pub rec_hi: Vec<T>,
}

/// `pywt.Wavelet(name)` for the wavelets of the denoise dialog: db1, db2, db4, db8, sym4, sym8,
/// coif1 and bior1.3, with the coefficients of PyWavelets 1.8.
// The filter values are the literals of the PyWavelets C sources, kept digit for digit.
#[allow(clippy::approx_constant)]
pub fn wavelet<T: Real>(name: &str) -> Option<Wavelet<T>> {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let (dl, dh, rl, rh): (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) = match name {
        "db1" | "haar" => (vec![s, s], vec![-s, s], vec![s, s], vec![s, -s]),
        "db2" => (
            vec![-0.12940952255126037, 0.2241438680420134, 0.8365163037378079, 0.48296291314453416],
            vec![-0.48296291314453416, 0.8365163037378079, -0.2241438680420134, -0.12940952255126037],
            vec![0.48296291314453416, 0.8365163037378079, 0.2241438680420134, -0.12940952255126037],
            vec![-0.12940952255126037, -0.2241438680420134, 0.8365163037378079, -0.48296291314453416],
        ),
        "db4" => (
            vec![
                -0.010597401785069032,
                0.0328830116668852,
                0.030841381835560764,
                -0.18703481171909309,
                -0.027983769416859854,
                0.6308807679298589,
                0.7148465705529157,
                0.2303778133088965,
            ],
            vec![
                -0.2303778133088965,
                0.7148465705529157,
                -0.6308807679298589,
                -0.027983769416859854,
                0.18703481171909309,
                0.030841381835560764,
                -0.0328830116668852,
                -0.010597401785069032,
            ],
            vec![
                0.2303778133088965,
                0.7148465705529157,
                0.6308807679298589,
                -0.027983769416859854,
                -0.18703481171909309,
                0.030841381835560764,
                0.0328830116668852,
                -0.010597401785069032,
            ],
            vec![
                -0.010597401785069032,
                -0.0328830116668852,
                0.030841381835560764,
                0.18703481171909309,
                -0.027983769416859854,
                -0.6308807679298589,
                0.7148465705529157,
                -0.2303778133088965,
            ],
        ),
        "db8" => (
            vec![
                -0.00011747678412476953,
                0.0006754494064505693,
                -0.00039174037337694705,
                -0.004870352993451574,
                0.008746094047405777,
                0.013981027917398282,
                -0.044088253930794755,
                -0.017369301001807547,
                0.12874742662047847,
                0.0004724845739132828,
                -0.2840155429615469,
                -0.015829105256349306,
                0.5853546836542067,
                0.6756307362972898,
                0.31287159091429995,
                0.05441584224310401,
            ],
            vec![
                -0.05441584224310401,
                0.31287159091429995,
                -0.6756307362972898,
                0.5853546836542067,
                0.015829105256349306,
                -0.2840155429615469,
                -0.0004724845739132828,
                0.12874742662047847,
                0.017369301001807547,
                -0.044088253930794755,
                -0.013981027917398282,
                0.008746094047405777,
                0.004870352993451574,
                -0.00039174037337694705,
                -0.0006754494064505693,
                -0.00011747678412476953,
            ],
            vec![
                0.05441584224310401,
                0.31287159091429995,
                0.6756307362972898,
                0.5853546836542067,
                -0.015829105256349306,
                -0.2840155429615469,
                0.0004724845739132828,
                0.12874742662047847,
                -0.017369301001807547,
                -0.044088253930794755,
                0.013981027917398282,
                0.008746094047405777,
                -0.004870352993451574,
                -0.00039174037337694705,
                0.0006754494064505693,
                -0.00011747678412476953,
            ],
            vec![
                -0.00011747678412476953,
                -0.0006754494064505693,
                -0.00039174037337694705,
                0.004870352993451574,
                0.008746094047405777,
                -0.013981027917398282,
                -0.044088253930794755,
                0.017369301001807547,
                0.12874742662047847,
                -0.0004724845739132828,
                -0.2840155429615469,
                0.015829105256349306,
                0.5853546836542067,
                -0.6756307362972898,
                0.31287159091429995,
                -0.05441584224310401,
            ],
        ),
        "sym4" => (
            vec![
                -0.07576571478927333,
                -0.02963552764599851,
                0.49761866763201545,
                0.8037387518059161,
                0.29785779560527736,
                -0.09921954357684722,
                -0.012603967262037833,
                0.0322231006040427,
            ],
            vec![
                -0.0322231006040427,
                -0.012603967262037833,
                0.09921954357684722,
                0.29785779560527736,
                -0.8037387518059161,
                0.49761866763201545,
                0.02963552764599851,
                -0.07576571478927333,
            ],
            vec![
                0.0322231006040427,
                -0.012603967262037833,
                -0.09921954357684722,
                0.29785779560527736,
                0.8037387518059161,
                0.49761866763201545,
                -0.02963552764599851,
                -0.07576571478927333,
            ],
            vec![
                -0.07576571478927333,
                0.02963552764599851,
                0.49761866763201545,
                -0.8037387518059161,
                0.29785779560527736,
                0.09921954357684722,
                -0.012603967262037833,
                -0.0322231006040427,
            ],
        ),
        "sym8" => (
            vec![
                -0.0033824159510061256,
                -0.0005421323317911481,
                0.03169508781149298,
                0.007607487324917605,
                -0.1432942383508097,
                -0.061273359067658524,
                0.4813596512583722,
                0.7771857517005235,
                0.3644418948353314,
                -0.05194583810770904,
                -0.027219029917056003,
                0.049137179673607506,
                0.003808752013890615,
                -0.01495225833704823,
                -0.0003029205147213668,
                0.0018899503327594609,
            ],
            vec![
                -0.0018899503327594609,
                -0.0003029205147213668,
                0.01495225833704823,
                0.003808752013890615,
                -0.049137179673607506,
                -0.027219029917056003,
                0.05194583810770904,
                0.3644418948353314,
                -0.7771857517005235,
                0.4813596512583722,
                0.061273359067658524,
                -0.1432942383508097,
                -0.007607487324917605,
                0.03169508781149298,
                0.0005421323317911481,
                -0.0033824159510061256,
            ],
            vec![
                0.0018899503327594609,
                -0.0003029205147213668,
                -0.01495225833704823,
                0.003808752013890615,
                0.049137179673607506,
                -0.027219029917056003,
                -0.05194583810770904,
                0.3644418948353314,
                0.7771857517005235,
                0.4813596512583722,
                -0.061273359067658524,
                -0.1432942383508097,
                0.007607487324917605,
                0.03169508781149298,
                -0.0005421323317911481,
                -0.0033824159510061256,
            ],
            vec![
                -0.0033824159510061256,
                0.0005421323317911481,
                0.03169508781149298,
                -0.007607487324917605,
                -0.1432942383508097,
                0.061273359067658524,
                0.4813596512583722,
                -0.7771857517005235,
                0.3644418948353314,
                0.05194583810770904,
                -0.027219029917056003,
                -0.049137179673607506,
                0.003808752013890615,
                0.01495225833704823,
                -0.0003029205147213668,
                -0.0018899503327594609,
            ],
        ),
        "coif1" => {
            return Some(coiflet(&[
                "-5.142972847076845595317549230122688830344559947132656813651045e-02",
                "2.389297284707684559531754923012268883034455994713265681365104e-01",
                "6.028594569415369119063509846024537766068911989426531362730209e-01",
                "2.721405430584630880936490153975462233931088010573468637269790e-01",
                "-5.142972847076845595317549230122688830344559947132656813651045e-02",
                "-1.107027152923154404682450769877311169655440052867343186348954e-02",
            ]));
        }
        "bior1.3" => (
            vec![
                -0.08838834764831845,
                0.08838834764831845,
                0.7071067811865476,
                0.7071067811865476,
                0.08838834764831845,
                -0.08838834764831845,
            ],
            vec![-0.0, 0.0, -0.7071067811865476, 0.7071067811865476, -0.0, 0.0],
            vec![0.0, 0.0, 0.7071067811865476, 0.7071067811865476, 0.0, 0.0],
            vec![
                -0.08838834764831845,
                -0.08838834764831845,
                0.7071067811865476,
                -0.7071067811865476,
                0.08838834764831845,
                0.08838834764831845,
            ],
        ),
        _ => return None,
    };
    let f = |v: Vec<f64>| v.into_iter().map(T::from_f64).collect();
    Some(Wavelet { dec_lo: f(dl), dec_hi: f(dh), rec_lo: f(rl), rec_hi: f(rh) })
}

/// `dwt_max_level`: `floor(log2(len / (filter_len - 1)))`, zero for a too short signal.
pub fn dwt_max_level(len: usize, filter_len: usize) -> usize {
    if filter_len <= 1 || len < filter_len - 1 {
        return 0;
    }
    let q = len / (filter_len - 1);
    (usize::BITS - 1 - q.leading_zeros()) as usize
}

/// The symmetric tail of a sum: `x[0], x[1], ...` then `x[n-1], x[n-2], ...` against the filter
/// from tap `j` on, repeated while taps are left.
fn sym_tail<T: Real>(sum: &mut T, x: &[T], f: &[T], j: &mut usize) {
    let (n, nf) = (x.len(), f.len());
    while *j < nf {
        let mut k = 0;
        while k < n && *j < nf {
            *sum += f[*j] * x[k];
            *j += 1;
            k += 1;
        }
        k = 0;
        while k < n && *j < nf {
            *sum += f[*j] * x[n - 1 - k];
            k += 1;
            *j += 1;
        }
    }
}

/// The symmetric head of a sum past the right end: the taps `i - n - j` downwards against
/// `x[n-1], x[n-2], ...` then `x[0], x[1], ...`, while `i - j >= n`.
fn sym_head<T: Real>(sum: &mut T, x: &[T], f: &[T], i: usize, j: &mut usize) {
    let n = x.len();
    while i - *j >= n {
        let mut k = 0;
        while k < n && i - *j >= n {
            *sum += f[i - n - *j] * x[n - 1 - k];
            *j += 1;
            k += 1;
        }
        k = 0;
        while k < n && i - *j >= n {
            *sum += f[i - n - *j] * x[k];
            *j += 1;
            k += 1;
        }
    }
}

/// `downsampling_convolution(input, filter, step=2, MODE_SYMMETRIC)`.
fn down_sym<T: Real>(x: &[T], f: &[T]) -> Vec<T> {
    let (n, nf) = (x.len(), f.len());
    let mut out = Vec::with_capacity((n + nf - 1) / 2);
    let mut i = 1usize;
    // left boundary overhang
    while i < nf && i < n {
        let mut sum = T::default();
        let mut j = 0usize;
        while j <= i {
            sum += f[j] * x[i - j];
            j += 1;
        }
        sym_tail(&mut sum, x, f, &mut j);
        out.push(sum);
        i += 2;
    }
    // centre, the signal at least as long as the filter
    while i < n {
        let mut sum = T::default();
        for j in 0..nf {
            sum += x[i - j] * f[j];
        }
        out.push(sum);
        i += 2;
    }
    // centre, the filter longer than the signal
    while i < nf {
        let mut sum = T::default();
        let mut j = 0usize;
        sym_head(&mut sum, x, f, i, &mut j);
        while j <= i {
            sum += f[j] * x[i - j];
            j += 1;
        }
        sym_tail(&mut sum, x, f, &mut j);
        out.push(sum);
        i += 2;
    }
    // right boundary overhang
    while i < n + nf - 1 {
        let mut sum = T::default();
        let mut j = 0usize;
        sym_head(&mut sum, x, f, i, &mut j);
        while j < nf {
            sum += f[j] * x[i - j];
            j += 1;
        }
        out.push(sum);
        i += 2;
    }
    out
}

/// `upsampling_convolution_valid_sf`: adds the reconstruction of `a` into `out`.
fn up_valid_sf<T: Real>(a: &[T], f: &[T], out: &mut [T]) {
    let half = f.len() / 2;
    let mut o = 0;
    for i in half - 1..a.len() {
        let (mut even, mut odd) = (T::default(), T::default());
        for j in 0..half {
            even += f[j * 2] * a[i - j];
            odd += f[j * 2 + 1] * a[i - j];
        }
        out[o] += even;
        out[o + 1] += odd;
        o += 2;
    }
}

/// `downsampling_convolution_periodization` of the C core with a step of two.
fn down_per<T: Real>(x: &[T], f: &[T]) -> Vec<T> {
    let (n, nf) = (x.len(), f.len());
    let padding = n % 2;
    let mut out = Vec::with_capacity(n.div_ceil(2));
    // the taps before the first sample: the last sample `padding` times, then the signal backwards
    let left = |sum: &mut T, j: &mut usize| {
        while *j < nf {
            let mut k = 0;
            while k < padding && *j < nf {
                *sum += f[*j] * x[n - 1];
                k += 1;
                *j += 1;
            }
            k = 0;
            while k < n && *j < nf {
                *sum += f[*j] * x[n - 1 - k];
                k += 1;
                *j += 1;
            }
        }
    };
    // the taps past the last sample
    let right = |sum: &mut T, i: usize, j: &mut usize| {
        while i - *j >= n {
            let mut k = 0;
            while k < padding && i - *j >= n {
                *sum += f[i - n - *j] * x[n - 1];
                k += 1;
                *j += 1;
            }
            k = 0;
            while k < n && i - *j >= n {
                *sum += f[i - n - *j] * x[k];
                k += 1;
                *j += 1;
            }
        }
    };
    let mut i = nf / 2;
    while i < nf && i < n {
        let mut sum = T::default();
        let mut j = 0;
        while j <= i {
            sum += f[j] * x[i - j];
            j += 1;
        }
        left(&mut sum, &mut j);
        out.push(sum);
        i += 2;
    }
    while i < n {
        let mut sum = T::default();
        for j in 0..nf {
            sum += x[i - j] * f[j];
        }
        out.push(sum);
        i += 2;
    }
    while i < nf && i < n + nf / 2 {
        let mut sum = T::default();
        let mut j = 0;
        right(&mut sum, i, &mut j);
        while j <= i {
            sum += f[j] * x[i - j];
            j += 1;
        }
        left(&mut sum, &mut j);
        out.push(sum);
        i += 2;
    }
    while i < n + nf / 2 {
        let mut sum = T::default();
        let mut j = 0;
        right(&mut sum, i, &mut j);
        while j < nf {
            sum += f[j] * x[i - j];
            j += 1;
        }
        out.push(sum);
        i += 2;
    }
    out
}

/// `upsampling_convolution_valid_sf_periodization`: adds the reconstruction of `a` into `out`
/// (twice as long).
fn up_per<T: Real>(a: &[T], f: &[T], out: &mut [T]) {
    let (n, nf) = (a.len(), f.len());
    let half = nf / 2;
    let start = nf / 4;
    let end = n + start - usize::from(half % 2 == 0);
    let mut o = 0;
    if half % 2 == 0 {
        let mut j = 0;
        while j < start {
            let mut k = 0;
            while k < n && j < start {
                out[2 * n - 1] += f[2 * (start - 1 - j)] * a[k];
                out[0] += f[2 * (start - 1 - j) + 1] * a[k];
                k += 1;
                j += 1;
            }
        }
        while j < n + start && j < half {
            out[2 * n - 1] += f[2 * j] * a[n + start - 1 - j];
            out[0] += f[2 * j + 1] * a[n + start - 1 - j];
            j += 1;
        }
        while j < half {
            let mut k = 0;
            while k < n && j < half {
                out[2 * n - 1] += f[2 * j] * a[n - 1 - k];
                out[0] += f[2 * j + 1] * a[n - 1 - k];
                k += 1;
                j += 1;
            }
        }
        o += 1;
    }
    let wrap = |out: &mut [T], o: usize, j: &mut usize| {
        while *j < half {
            let mut k = 0;
            while k < n && *j < half {
                out[o] += f[2 * *j] * a[n - 1 - k];
                out[o + 1] += f[2 * *j + 1] * a[n - 1 - k];
                k += 1;
                *j += 1;
            }
        }
    };
    let head = |out: &mut [T], o: usize, i: usize, j: &mut usize| {
        while i - *j >= n {
            let mut k = 0;
            while k < n && i - *j >= n {
                out[o] += f[2 * (i - n - *j)] * a[k];
                out[o + 1] += f[2 * (i - n - *j) + 1] * a[k];
                k += 1;
                *j += 1;
            }
        }
        while *j <= i && *j < half {
            out[o] += f[2 * *j] * a[i - *j];
            out[o + 1] += f[2 * *j + 1] * a[i - *j];
            *j += 1;
        }
    };
    let mut i = start;
    while i < half && i < n {
        let mut j = 0;
        while j <= i {
            out[o] += f[2 * j] * a[i - j];
            out[o + 1] += f[2 * j + 1] * a[i - j];
            j += 1;
        }
        wrap(out, o, &mut j);
        i += 1;
        o += 2;
    }
    while i < n {
        for j in 0..half {
            out[o] += f[2 * j] * a[i - j];
            out[o + 1] += f[2 * j + 1] * a[i - j];
        }
        i += 1;
        o += 2;
    }
    while i < end {
        let mut j = 0;
        head(out, o, i, &mut j);
        if i < half {
            wrap(out, o, &mut j);
        }
        i += 1;
        o += 2;
    }
}

/// How the signal goes on past its borders (the `mode` of PyWavelets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Symmetric,
    Periodization,
}

/// A plane of `w x h` samples, row major.
#[derive(Debug, Clone, PartialEq)]
pub struct Plane<T> {
    pub w: usize,
    pub h: usize,
    pub data: Vec<T>,
}

impl<T: Real> Plane<T> {
    fn line(&self, axis: usize, l: usize) -> Vec<T> {
        if axis == 0 { (0..self.h).map(|y| self.data[y * self.w + l]).collect() } else { self.data[l * self.w..(l + 1) * self.w].to_vec() }
    }

    fn from_lines(lines: Vec<Vec<T>>, axis: usize) -> Plane<T> {
        let (nl, len) = (lines.len(), lines.first().map_or(0, Vec::len));
        let (w, h) = if axis == 0 { (nl, len) } else { (len, nl) };
        let mut data = vec![T::default(); w * h];
        crate::parx::chunks_mut_enum(&mut data, w.max(1), |y, row| {
            if axis == 0 {
                for (v, line) in row.iter_mut().zip(&lines) {
                    *v = line[y];
                }
            } else {
                row.copy_from_slice(&lines[y]);
            }
        });
        Plane { w, h, data }
    }

    /// The first `w x h` samples (`a[:h, :w]`).
    pub fn crop(&self, w: usize, h: usize) -> Plane<T> {
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        let data = crate::parx::gather_rows(h, w, |y, out| out.extend_from_slice(&self.data[y * self.w..y * self.w + w]));
        Plane { w, h, data }
    }

    /// `astype(float64)`.
    pub fn to_f64(&self) -> Plane<f64>
    where
        T: Into<f64>,
    {
        Plane { w: self.w, h: self.h, data: crate::parx::map_collect(&self.data, |v| (*v).into()) }
    }
}

fn dwt_axis<T: Real>(p: &Plane<T>, f: &[T], axis: usize, mode: Mode) -> Plane<T> {
    let lines = if axis == 0 { p.w } else { p.h };
    let run = |l: usize| match mode {
        Mode::Symmetric => down_sym(&p.line(axis, l), f),
        Mode::Periodization => down_per(&p.line(axis, l), f),
    };
    Plane::from_lines(crate::parx::task_range(lines, run), axis)
}

fn idwt_axis<T: Real>(a: &Plane<T>, d: &Plane<T>, wv: &Wavelet<T>, axis: usize, mode: Mode) -> Plane<T> {
    let lines = if axis == 0 { a.w } else { a.h };
    let n = if axis == 0 { a.h } else { a.w };
    let out_len = if mode == Mode::Periodization { 2 * n } else { 2 * n + 2 - wv.rec_lo.len() };
    let up = if mode == Mode::Periodization { up_per::<T> } else { up_valid_sf::<T> };
    Plane::from_lines(
        crate::parx::task_range(lines, |l| {
            let mut out = vec![T::default(); out_len];
            up(&a.line(axis, l), &wv.rec_lo, &mut out);
            up(&d.line(axis, l), &wv.rec_hi, &mut out);
            out
        }),
        axis,
    )
}

/// The detail bands of one level: `ad`, `da`, `dd` (the first letter is axis 0).
#[derive(Debug, Clone)]
pub struct Details<T> {
    pub ad: Plane<T>,
    pub da: Plane<T>,
    pub dd: Plane<T>,
}

/// `pywt.wavedecn(plane, wavelet, level=level)`: the approximation and the details from the
/// coarsest level to the finest.
pub fn wavedec2<T: Real>(plane: &Plane<T>, wv: &Wavelet<T>, level: usize) -> (Plane<T>, Vec<Details<T>>) {
    wavedec2_mode(plane, wv, level, Mode::Symmetric)
}

/// `wavedec2` with the border mode.
pub fn wavedec2_mode<T: Real>(plane: &Plane<T>, wv: &Wavelet<T>, level: usize, mode: Mode) -> (Plane<T>, Vec<Details<T>>) {
    let mut a = plane.clone();
    let mut details = Vec::with_capacity(level);
    for _ in 0..level {
        let (lo0, hi0) = (dwt_axis(&a, &wv.dec_lo, 0, mode), dwt_axis(&a, &wv.dec_hi, 0, mode));
        let aa = dwt_axis(&lo0, &wv.dec_lo, 1, mode);
        let ad = dwt_axis(&lo0, &wv.dec_hi, 1, mode);
        let da = dwt_axis(&hi0, &wv.dec_lo, 1, mode);
        let dd = dwt_axis(&hi0, &wv.dec_hi, 1, mode);
        details.push(Details { ad, da, dd });
        a = aa;
    }
    details.reverse();
    (a, details)
}

/// `pywt.waverecn([approx, *details], wavelet)`: the approximation of each level cut to the
/// size of the details it joins.
pub fn waverec2<T: Real>(approx: &Plane<T>, details: &[Details<T>], wv: &Wavelet<T>) -> Plane<T> {
    waverec2_mode(approx, details, wv, Mode::Symmetric)
}

/// `waverec2` with the border mode.
pub fn waverec2_mode<T: Real>(approx: &Plane<T>, details: &[Details<T>], wv: &Wavelet<T>, mode: Mode) -> Plane<T> {
    let mut a = approx.clone();
    for (idx, d) in details.iter().enumerate() {
        if idx > 0 {
            a = a.crop(d.dd.w, d.dd.h);
        }
        let lo = idwt_axis(&a, &d.ad, wv, 1, mode);
        let hi = idwt_axis(&d.da, &d.dd, wv, 1, mode);
        a = idwt_axis(&lo, &hi, wv, 0, mode);
    }
    a
}
