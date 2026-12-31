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
// The Split Bregman solver is the IPOL algorithm "Efficient Blind Deblurring
// under High Noise Levels" by Jeremy Anger, Mauricio Delbracio and Gabriele
// Facciolo, as distributed with the engine under the GNU Affero General Public
// License version 3.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};

use crate::fftwf::{AlignedBuf, C32, RealPlane};
use crate::parx::taps;

/// Which regularisation the iterative deconvolution uses (`regtype_t` of the engine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RegType {
    /// Total variation weight, additive gradient descent form (`REG_TV_GRAD`, the default).
    #[default]
    TvGrad,
    /// Frobenius norm of the Hessian weight, additive gradient descent (`REG_FH_GRAD`).
    FhGrad,
    /// No regularisation, additive gradient descent (`REG_NONE_GRAD`).
    NoneGrad,
    /// Total variation, multiplicative form (`REG_TV_MULT`).
    TvMult,
    /// Frobenius norm of the Hessian, multiplicative (`REG_FH_MULT`).
    FhMult,
    /// No regularisation, multiplicative Richardson-Lucy (`REG_NONE_MULT`).
    NoneMult,
}

impl RegType {
    /// The multiplicative variant of this regularisation, as `-mul` selects it.
    pub fn multiplicative(self) -> Self {
        match self {
            Self::TvGrad | Self::TvMult => Self::TvMult,
            Self::FhGrad | Self::FhMult => Self::FhMult,
            Self::NoneGrad | Self::NoneMult => Self::NoneMult,
        }
    }

    fn uses_tv(self) -> bool {
        matches!(self, Self::TvGrad | Self::TvMult)
    }

    fn uses_fh(self) -> bool {
        matches!(self, Self::FhGrad | Self::FhMult)
    }
}

/// Parameters of the engine's `rl` and `sb`, with the defaults of `reset_conv_args`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IterativeOptions {
    /// The `-alpha=` value as typed by the user (the engine default 3000).
    pub alpha: f64,
    /// The `-iters=` value (default 10).
    pub max_iter: usize,
    /// Regularisation after `-tv`, `-fh` and `-mul` (`REG_NONE_GRAD` when nothing is given, as
    /// `parse_deconvolve` sets it).
    pub regtype: RegType,
    /// The `-gdstep=` value, used by the additive forms only (default 0.0003).
    pub stepsize: f64,
    /// The `-stop=` value, when given: the solver halts early once the mean relative change
    /// of the estimate falls below it.
    pub stop: Option<f64>,
    /// Kernel size from which the Fourier form is used (`fftw_conv_fft_cutoff`, 15).
    pub fft_cutoff: usize,
    /// `/core/max_slice_size`, the largest slice the reference will plan (default 32769, which
    /// disables the clamp because the largest good size is 8192).
    pub max_slice_size: usize,
}

impl Default for IterativeOptions {
    fn default() -> Self {
        Self {
            alpha: 3000.0,
            max_iter: 10,
            regtype: RegType::NoneGrad,
            stepsize: 0.0003,
            stop: None,
            fft_cutoff: 15,
            max_slice_size: 32769,
        }
    }
}

// -----------------------------------------------------------------------------
// Single precision arithmetic of the reference
// -----------------------------------------------------------------------------

/// `std::complex<float>` product as GCC expands it: four single precision products, the
/// difference and the sum, and `__mulsc3` only when both parts come out NaN.
#[inline]
pub(crate) fn cmul(a: C32, b: C32) -> C32 {
    let (ac, bd, ad, bc) = (a.re * b.re, a.im * b.im, a.re * b.im, a.im * b.re);
    let (re, im) = (ac - bd, ad + bc);
    if re.is_nan() && im.is_nan() { mulsc3(a, b) } else { C32::new(re, im) }
}

/// `__mulsc3` of libgcc: the infinite operands of C99 Annex G recovered from a NaN product.
#[cold]
fn mulsc3(x: C32, y: C32) -> C32 {
    let (mut a, mut b, mut c, mut d) = (x.re, x.im, y.re, y.im);
    let (ac, bd, ad, bc) = (a * c, b * d, a * d, b * c);
    let one_if_inf = |v: f32| if v.is_infinite() { 1.0f32 } else { 0.0 };
    let zero_if_nan = |v: f32| if v.is_nan() { 0.0f32.copysign(v) } else { v };
    let mut recalc = false;
    if a.is_infinite() || b.is_infinite() {
        a = one_if_inf(a).copysign(a);
        b = one_if_inf(b).copysign(b);
        c = zero_if_nan(c);
        d = zero_if_nan(d);
        recalc = true;
    }
    if c.is_infinite() || d.is_infinite() {
        c = one_if_inf(c).copysign(c);
        d = one_if_inf(d).copysign(d);
        a = zero_if_nan(a);
        b = zero_if_nan(b);
        recalc = true;
    }
    if !recalc && (ac.is_infinite() || bd.is_infinite() || ad.is_infinite() || bc.is_infinite()) {
        a = zero_if_nan(a);
        b = zero_if_nan(b);
        c = zero_if_nan(c);
        d = zero_if_nan(d);
        recalc = true;
    }
    if recalc { C32::new(f32::INFINITY * (a * c - b * d), f32::INFINITY * (a * d + b * c)) } else { C32::new(ac - bd, ad + bc) }
}

/// `std::conj`.
#[inline]
pub(crate) fn conj(x: C32) -> C32 {
    C32::new(x.re, -x.im)
}

/// `hypotf` of the reference's C runtime: the double `_hypot` of the two values, rounded.
#[inline]
fn hypotf(x: f32, y: f32) -> f32 {
    f64::from(x).hypot(f64::from(y)) as f32
}

/// `std::abs` of a `std::complex<float>`: `cabsf`, the double `hypot` of the parts, rounded.
#[inline]
fn cabsf(x: C32) -> f32 {
    f64::from(x.re).hypot(f64::from(x.im)) as f32
}

/// `powf` of the C runtime; the exponent goes through `black_box` so the compiler keeps the
/// call (the reference calls `powf` with the exponent as a run time value).
#[inline]
fn powf(x: f32, y: f32) -> f32 {
    x.powf(std::hint::black_box(y))
}

/// `std::max_noref(a, b)`: `a > b ? a : b`.
#[inline]
fn max_noref(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// `img_t::sum`: `std::accumulate` from zero, in the order of the samples.
fn sum(v: &[f32]) -> f32 {
    v.iter().fold(0.0f32, |acc, &x| acc + x)
}

/// `img_t::max`: the fold of `a > b ? a : b` from zero.
fn max_fold(v: &[f32]) -> f32 {
    last_best(v, |a, b| a > b)
}

/// The fold of `if wins(kept, sample) { kept } else { sample }` from zero over the samples in their
/// order: a sample that is not a number takes the place of the one kept, and so does the one after
/// it. Every block is folded by itself; one that holds such a sample forgets the blocks before it.
pub(crate) fn last_best(v: &[f32], wins: impl Fn(f32, f32) -> bool + Sync + Send) -> f32 {
    crate::parx::blocks(v, |_, part| {
        let kept = part.iter().fold(part[0], |a, &b| if wins(a, b) { a } else { b });
        (kept, part.iter().any(|x| x.is_nan()))
    })
    .into_iter()
    .fold(0.0f32, |a, (b, forgets)| if !forgets && wins(a, b) { a } else { b })
}

/// `img_t::sanitize` of a real plane: NaN and zero become `1e-9`.
fn sanitize(values: &mut [f32]) {
    let tiny = 1.0e-9f64 as f32;
    crate::parx::each_mut(values, |v| {
        if v.is_nan() || *v == 0.0 {
            *v = tiny;
        }
    });
}

// -----------------------------------------------------------------------------
// Transforms of `img_t`
// -----------------------------------------------------------------------------

/// The transfer function of the deconvolutions: the kernel over its sum, its centre on
/// the origin, in the Fourier domain.
fn otf(plane: &RealPlane, k: &[f32], ks: usize) -> AlignedBuf {
    let s = sum(k);
    let over: Vec<f32> = k.iter().map(|v| v / s).collect();
    plane.kernel_spectrum(&over, ks)
}

/// The samples of a column times those of a transfer function.
fn times(column: &mut [C32], by: &[C32]) {
    for (v, k) in column.iter_mut().zip(by) {
        *v = C32::new(v.re * k.re - v.im * k.im, v.re * k.im + v.im * k.re);
    }
}

/// The squared modulus.
fn norm(v: C32) -> f32 {
    v.re * v.re + v.im * v.im
}

/// A sample of a denominator, neither zero nor missing.
fn sane(v: f32) -> f32 {
    if v.is_nan() || v == 0.0 { 1.0e-9f64 as f32 } else { v }
}

/// `img_t::flip()` of the kernel in place: `(x, y)` swapped with `(w-1-x, h-1-y)` for
/// `x < w / 2`, so the middle column of an odd kernel keeps its order.
fn flip_in_place(k: &mut [f32], ks: usize) {
    for y in 0..ks {
        for x in 0..ks / 2 {
            k.swap(x + y * ks, (ks - 1 - x) + (ks - 1 - y) * ks);
        }
    }
}

/// `img_t::flip(o)`: the kernel turned by half a turn.
fn flipped(k: &[f32], ks: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; ks * ks];
    for y in 0..ks {
        for x in 0..ks {
            out[x + y * ks] = k[(ks - x - 1) + (ks - y - 1) * ks];
        }
    }
    out
}

// -----------------------------------------------------------------------------
// Geometry of `utils.hpp` and `edgetaper.hpp`
// -----------------------------------------------------------------------------

/// `utils::add_padding`: the frame in the middle of a plane larger by `hw` columns and `hh`
/// rows on each side, the borders mirrored without repeating the edge sample (the rows first,
/// then the columns, over the whole height).
fn add_padding(f: &[f32], w: usize, h: usize, hw: usize, hh: usize) -> (Vec<f32>, usize, usize) {
    let (pw, ph) = (w + 2 * hw, h + 2 * hh);
    let mut p = vec![0.0f32; pw * ph];
    if pw > 0 && h > 0 {
        crate::parx::chunks_mut_enum(&mut p[hh * pw..(hh + h) * pw], pw, |y, row| {
            row[hw..hw + w].copy_from_slice(&f[y * w..(y + 1) * w]);
        });
    }
    for y in 0..hh {
        p.copy_within((2 * hh - y) * pw..(2 * hh - y + 1) * pw, y * pw);
        let from = ph - 1 - 2 * hh + y;
        p.copy_within(from * pw..(from + 1) * pw, (ph - 1 - y) * pw);
    }
    if pw > 0 && hw > 0 {
        crate::parx::chunks_mut_enum(&mut p, pw, |_y, row| {
            for x in 0..hw {
                row[x] = row[2 * hw - x];
                row[pw - 1 - x] = row[pw - 1 - 2 * hw + x];
            }
        });
    }
    (p, pw, ph)
}

/// Where the samples of a side of `n` come from once it is brought to `size`: beyond its end the
/// side goes on from its start, as a Fourier transform sees it, and comes to its own start from its
/// end, both for at least `reach` samples; in between one passes into the other.
fn beyond(n: usize, size: usize, reach: usize) -> Vec<(usize, usize, f32)> {
    let more = size - n;
    let between = (more + 1 - 2 * reach) as f32;
    let place = |i: usize| {
        let t = ((i + 1).saturating_sub(reach) as f32 / between).min(1.0);
        (i, n - more + i, t * t * (3.0 - 2.0 * t))
    };
    (0..more).map(place).collect()
}

/// The next size a Fourier transform is fast at, with room for `reach` samples of each end: a side
/// of a sensor and its border often has a large prime factor, which costs several times as much.
fn fast_side(n: usize, reach: usize) -> usize {
    if crate::pocketfft::good_size_cmplx(n) == n {
        return n;
    }
    let size = crate::pocketfft::good_size_cmplx(n + 2 * reach);
    if size - n <= n { size } else { n }
}

/// The samples beyond the `w` by `h` ones in the corner of a plane of `pw` columns.
fn go_on(plane: &mut [f32], (w, h): (usize, usize), pw: usize, reach: usize) {
    let ph = plane.len() / pw;
    if pw > w {
        let across = beyond(w, pw, reach);
        crate::parx::chunks_mut_enum(&mut plane[..h * pw], pw, |_y, row| {
            for (x, &(a, b, t)) in across.iter().enumerate() {
                row[w + x] = row[a] + (row[b] - row[a]) * t;
            }
        });
    }
    if ph > h {
        let (own, more) = plane.split_at_mut(h * pw);
        for (row, (a, b, t)) in more.chunks_mut(pw).zip(beyond(h, ph, reach)) {
            for ((o, &a), &b) in row.iter_mut().zip(&own[a * pw..]).zip(&own[b * pw..]) {
                *o = a + (b - a) * t;
            }
        }
    }
}

/// `run` on the plane brought to a size the transforms are fast at. What is added lies outside the
/// border, and next to it are the samples the transform would have found there anyway.
/// Twice the kernel is as far as a solver carries a difference into the frame.
fn on_a_fast_plane<R>(plane: &mut [f32], w: usize, h: usize, reach: usize, run: impl FnOnce(&mut [f32], usize, usize) -> R) -> R {
    let (pw, ph) = (fast_side(w, reach), fast_side(h, reach));
    if (pw, ph) == (w, h) {
        return run(plane, w, h);
    }
    let mut larger = vec![0.0f32; pw * ph];
    crate::parx::chunks_mut_enum(&mut larger[..h * pw], pw, |y, row| row[..w].copy_from_slice(&plane[y * w..(y + 1) * w]));
    go_on(&mut larger, (w, h), pw, reach);
    let out = run(&mut larger, pw, ph);
    crate::parx::chunks_mut_enum(&mut plane[..w * h], w, |y, row| row.copy_from_slice(&larger[y * pw..y * pw + w]));
    out
}

/// `edgetaper(out, in, K, iterations)`: the plane blended with its circular convolution by
/// the kernel under a squared sine window as wide as the kernel, the window worked out in double.
pub(crate) fn edgetaper(img: &mut [f32], w: usize, h: usize, k: &[f32], ks: usize, iterations: usize) {
    let period = |n: usize| (n * 2) as f64 - 1.0;
    let axis = |i: usize, n: usize| -> f32 {
        let (ii, nn, kk) = (i as isize, n as isize, ks as isize);
        if ii < kk {
            let s = (i as f64 * std::f64::consts::PI / period(ks)).sin();
            (s * s) as f32
        } else if ii > nn - kk {
            let s = ((n - 1 - i) as f64 * std::f64::consts::PI / period(ks)).sin();
            (s * s) as f32
        } else {
            1.0
        }
    };
    let wx: Vec<f32> = (0..w).map(|x| axis(x, w)).collect();
    let wy: Vec<f32> = (0..h).map(|y| axis(y, h)).collect();
    let mut weights = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut weights[..], w, |y, row| {
        let wy_y = wy[y];
        for (o, &wx_x) in row.iter_mut().zip(&wx) {
            *o = wx_x * wy_y;
        }
    });
    let reach = ks / 2;
    on_a_fast_plane(img, w, h, reach, |img, pw, ph| {
        let plane = RealPlane::new(pw, ph);
        let kernel_ft = plane.kernel_spectrum(k, ks);
        let mut work = plane.work();
        let mut blurred = vec![0.0f32; pw * ph];
        for _ in 0..iterations {
            plane.filter(img, &mut blurred, &mut work, |x, column| times(column, plane.column(&kernel_ft, x)));
            // `w * out(x, y) + (1. - w) * blurred(x, y)`: the first product in float, the second
            // and the sum in double
            crate::parx::chunks_mut_enum(&mut img[..h * pw], pw, |y, row| {
                let (weights, blurred) = (&weights[y * w..(y + 1) * w], &blurred[y * pw..]);
                for ((v, &wt), &b) in row.iter_mut().zip(weights).zip(blurred) {
                    *v = (f64::from(wt * *v) + (1.0 - f64::from(wt)) * f64::from(b)) as f32;
                }
            });
            go_on(img, (w, h), pw, reach);
        }
    });
}

// -----------------------------------------------------------------------------
// Differences of `image.hpp` and `image_expr.hpp`
// -----------------------------------------------------------------------------

/// `gradientx` (the method and the expression agree): the forward difference along the row,
/// zero on the last column.
fn gradient_x_into(u: &[f32], w: usize, h: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        let src = &u[y * w..y * w + w];
        for x in 0..w - 1 {
            row[x] = src[x + 1] - src[x];
        }
        row[w - 1] = 0.0;
    });
}

/// `gradienty`: the forward difference down the column, zero on the last row.
fn gradient_y_into(u: &[f32], w: usize, h: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        if y + 1 < h {
            let cur = &u[y * w..y * w + w];
            let nxt = &u[(y + 1) * w..(y + 1) * w + w];
            for ((o, &a), &b) in row.iter_mut().zip(cur).zip(nxt) {
                *o = b - a;
            }
        } else {
            row.fill(0.0);
        }
    });
}

/// `img_t::gradientxx`: `u(x+1) + u(x-1) - 2 u(x)`, zero on the first and last columns.
fn gradient_xx_member_into(u: &[f32], w: usize, h: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        let src = &u[y * w..y * w + w];
        row[0] = 0.0;
        if w > 1 {
            for x in 1..w - 1 {
                row[x] = src[x + 1] + src[x - 1] - 2.0 * src[x];
            }
            row[w - 1] = 0.0;
        }
    });
}

/// `img_t::gradientyy`.
fn gradient_yy_member_into(u: &[f32], w: usize, h: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        if y >= 1 && y + 1 < h {
            let prev = &u[(y - 1) * w..y * w];
            let cur = &u[y * w..(y + 1) * w];
            let next = &u[(y + 1) * w..(y + 2) * w];
            for (((o, &p), &c), &n) in row.iter_mut().zip(prev).zip(cur).zip(next) {
                *o = n + p - 2.0 * c;
            }
        } else {
            row.fill(0.0);
        }
    });
}

/// `gradientxx_img_expr_t`: `e(x+1) - 2 e(x) + e(x-1)`.
fn gradient_xx_expr_into(u: &[f32], w: usize, h: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        let src = &u[y * w..y * w + w];
        row[0] = 0.0;
        if w > 1 {
            for x in 1..w - 1 {
                row[x] = src[x + 1] - 2.0 * src[x] + src[x - 1];
            }
            row[w - 1] = 0.0;
        }
    });
}

/// `gradientyy_img_expr_t`.
fn gradient_yy_expr_into(u: &[f32], w: usize, h: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        if y == 0 || y + 1 == h {
            row.fill(0.0);
        } else {
            let prev = &u[(y - 1) * w..y * w];
            let cur = &u[y * w..(y + 1) * w];
            let next = &u[(y + 1) * w..(y + 2) * w];
            for (((o, &p), &c), &n) in row.iter_mut().zip(prev).zip(cur).zip(next) {
                *o = n - 2.0 * c + p;
            }
        }
    });
}

/// `gradientxy` at one sample (the method and the expression agree).
#[inline]
fn gradient_xy_at(u: &[f32], w: usize, h: usize, i: usize) -> f32 {
    let (x, y) = (i % w, i / w);
    if x + 1 < w && y + 1 < h { u[i + w + 1] - u[i + 1] - u[i + w] + u[i] } else { 0.0 }
}

fn gradient_xy_into(u: &[f32], w: usize, h: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        if y + 1 < h {
            let cur = &u[y * w..(y + 1) * w];
            let nxt = &u[(y + 1) * w..(y + 2) * w];
            for x in 0..w - 1 {
                row[x] = nxt[x + 1] - cur[x + 1] - nxt[x] + cur[x];
            }
            row[w - 1] = 0.0;
        } else {
            row.fill(0.0);
        }
    });
}

/// `img_t::divergence(gx, gy)` (and the one of a plane of `vec2`): the backward differences,
/// the borders closed.
fn divergence_member_into(gx: &[f32], gy: &[f32], w: usize, h: usize, out: &mut [f32]) {
    if w < 2 || h < 2 {
        out[..w * h].fill(0.0);
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let i = y * w + x;
            *o = if x == 0 && y == 0 {
                gx[0] + gy[0]
            } else if x == w - 1 && y == 0 {
                -gx[w - 2] + gy[w - 1]
            } else if x == 0 && y == h - 1 {
                gx[i] - gy[i - w]
            } else if x == w - 1 && y == h - 1 {
                -gx[i - 1] - gy[i - w]
            } else if x == 0 {
                gx[i] + gy[i] - gy[i - w]
            } else if y == 0 {
                gx[i] - gx[i - 1] + gy[i]
            } else if x == w - 1 {
                -gx[i - 1] + gy[i] - gy[i - w]
            } else if y == h - 1 {
                gx[i] - gx[i - 1] - gy[i - w]
            } else {
                gx[i] - gx[i - 1] + gy[i] - gy[i - w]
            };
        }
    });
}

/// `divergence_img_expr_t`, whose bottom-left corner reads the samples `h - 1` and `h - 2` of
/// the first row (as written in the reference).
fn divergence_expr_into(gx: &(impl Fn(usize) -> f32 + Sync), gy: &(impl Fn(usize) -> f32 + Sync), w: usize, h: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        let base = y * w;
        for (x, o) in row.iter_mut().enumerate() {
            let i = base + x;
            *o = if x == 0 && y == 0 {
                gx(0) + gy(0)
            } else if x == w - 1 && y == 0 {
                -gx(w - 2) + gy(w - 1)
            } else if x == 0 && y == h - 1 {
                gx(h - 1) - gy(h - 2)
            } else if x == w - 1 && y == h - 1 {
                -gx(w - 2 + w * (h - 1)) - gy(w - 1 + w * (h - 2))
            } else if x == 0 {
                gx(i) + gy(i) - gy(i - w)
            } else if y == 0 {
                gx(i) - gx(i - 1) + gy(i)
            } else if x == w - 1 {
                -gx(w - 2 + w * y) + gy(i) - gy(i - w)
            } else if y == h - 1 {
                gx(i) - gx(i - 1) - gy(x + w * (h - 2))
            } else {
                gx(i) - gx(i - 1) + gy(i) - gy(i - w)
            };
        }
    });
}

/// `img_t::conv2`: the correlation with the kernel, zero outside the frame, summed in the
/// order of the reference (kernel columns outside, rows inside) and added to zero.
fn conv2_into(x: &[f32], w: usize, h: usize, k: &[f32], ks: usize, out: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    let ix = (ks as isize - 1) / 2;
    let side = -ix..=ix;
    let taps: Vec<taps::Tap<f32>> = side
        .clone()
        .flat_map(|m| side.clone().map(move |n| (m, n)))
        .map(|(m, n)| (k[((n + ix) * ks as isize + m + ix) as usize], m, n))
        .collect();
    let edge = |x0: usize, y0: usize| {
        let mut val = 0.0f32;
        for &(kk, m, n) in &taps {
            let (sx, sy) = (x0.wrapping_add_signed(m), y0.wrapping_add_signed(n));
            if sx < w && sy < h {
                val += x[sy * w + sx] * kk;
            }
        }
        val
    };
    taps::plane(&x[..w * h], &mut out[..w * h], w, &taps, |v| 0.0 + v * taps[0].0, |a, kk, v| a + v * kk, |a| a, edge);
}

// -----------------------------------------------------------------------------
// Slices of `image.hpp`
// -----------------------------------------------------------------------------

const GOOD_SIZES: [usize; 24] = [
    256, 320, 384, 400, 512, 640, 768, 800, 1024, 1280, 1536, 1600, 1920, 2048, 2560, 3072, 3200, 3840, 4096, 5120, 6144, 6400, 7680, 8192,
];

/// `img_t::calculate_slice_memory`: `copies` float planes of a slice padded by `overlap` on
/// every side.
fn slice_memory_bytes(width: usize, height: usize, overlap: usize, copies: u64) -> u64 {
    let padded = width.saturating_add(2 * overlap).saturating_mul(height.saturating_add(2 * overlap));
    (padded as u64).saturating_mul(copies).saturating_mul(std::mem::size_of::<f32>() as u64)
}

/// `img_t::smallest_number_of_slices`.
fn smallest_slice(mut width: usize, mut height: usize, overlap: usize, copies: u64, memory: u64) -> (usize, usize) {
    while slice_memory_bytes(width, height, overlap, copies) > memory && (width > 1 || height > 1) {
        if width > height {
            width = width.div_ceil(2);
        } else {
            height = height.div_ceil(2);
        }
    }
    (width, height)
}

/// `img_t::optimum_fftw3_speed`.
fn fastest_slice(width: usize, height: usize, overlap: usize, copies: u64, memory: u64) -> (usize, usize) {
    let mut best = (0, 0);
    let mut best_area = 0u64;
    for w in GOOD_SIZES {
        for h in GOOD_SIZES {
            if slice_memory_bytes(w, h, overlap, copies) <= memory {
                let area = (w as u64) * (h as u64);
                if area > best_area {
                    best = (w, h);
                    best_area = area;
                }
            }
        }
    }
    if best.0 == 0 { smallest_slice(width, height, overlap, copies, memory) } else { best }
}

fn next_good_size(size: usize) -> usize {
    GOOD_SIZES.into_iter().find(|&candidate| candidate >= size).unwrap_or(8192)
}

/// `img_t::best_compromise`, reduced to the non-overlapping core each axis.
///
/// `max_slice_size` is the `core/max_slice_size` preference of the reference (default 32769): when it
/// is inside the permitted 512..=32768 range the chosen slice is clamped to it before the image
/// bounds are applied, which is where the engine applies it.
fn slice_cores(width: usize, height: usize, overlap: usize, copies: u64, memory: u64, max_slice_size: usize) -> (usize, usize) {
    let smallest = smallest_slice(width, height, overlap, copies, memory);
    let fastest = fastest_slice(width, height, overlap, copies, memory);
    let smallest_area = (smallest.0 as f64) * (smallest.1 as f64);
    let fastest_area = (fastest.0 as f64) * (fastest.1 as f64);
    let mut best = if fastest_area < 0.8 * smallest_area {
        let mut candidate = smallest;
        let mut best_score = 0.0;
        for w in GOOD_SIZES {
            for h in GOOD_SIZES {
                if slice_memory_bytes(w, h, overlap, copies) <= memory {
                    let score = ((w * h) as f64 / smallest_area).min(1.0);
                    if score > best_score {
                        candidate = (w, h);
                        best_score = score;
                    }
                }
            }
        }
        candidate
    } else {
        fastest
    };
    if max_slice_size > 511 && max_slice_size < 32769 {
        best.0 = best.0.min(max_slice_size);
        best.1 = best.1.min(max_slice_size);
    }
    if best.0 > width || best.1 > height {
        let next = (next_good_size(width), next_good_size(height));
        best.0 = if next.0 as f32 / (width as f32) < 1.1 { next.0 } else { width };
        best.1 = if next.1 as f32 / (height as f32) < 1.1 { next.1 } else { height };
    }
    (best.0.saturating_sub(2 * overlap).max(1), best.1.saturating_sub(2 * overlap).max(1))
}

/// The memory the slices are planned for. It is the same on every computer and does not follow the
/// memory left free, because the slices show in the result: a plane that fits is taken whole.
const SLICE_MEMORY: u64 = 3 << 30;

/// The memory [`slice_cores`] plans with for a padded plane.
fn planned_memory(width: usize, height: usize, overlap: usize, copies: u64) -> u64 {
    if slice_memory_bytes(width, height, overlap, copies) <= SLICE_MEMORY { u64::MAX } else { SLICE_MEMORY }
}

// -----------------------------------------------------------------------------
// Wiener filter
// -----------------------------------------------------------------------------

/// `deconvolve::wiener_deconvolve` on one slice.
fn wiener_tile(f: &mut [f32], w: usize, h: usize, k: &[f32], ks: usize, sigma: f32) {
    let plane = RealPlane::new(w, h);
    let hh = otf(&plane, k, ks);
    let observed = f.to_vec();
    plane.filter(&observed, f, &mut plane.work(), |x, column| {
        for (v, k) in column.iter_mut().zip(plane.column(&hh, x)) {
            let d = sane(norm(*k) + sigma);
            *v = C32::new((v.re * k.re + v.im * k.im) / d, (v.im * k.re - v.re * k.im) / d);
        }
    });
}

// -----------------------------------------------------------------------------
// Richardson-Lucy
// -----------------------------------------------------------------------------

/// The regularisation weight of `rl_deconvolve_fft` from the estimate, reusing caller-owned scratch
/// planes `wt`, `buf_a`, `buf_b`.
#[allow(clippy::too_many_arguments)]
fn weight_fft_into(est: &[f32], w: usize, h: usize, regtype: RegType, wt: &mut [f32], buf_a: &mut [f32], buf_b: &mut [f32]) {
    if regtype.uses_tv() {
        gradient_x_into(est, w, h, buf_a);
        gradient_y_into(est, w, h, buf_b);
        let eps = f32::EPSILON;
        crate::parx::each_mut_enum2(buf_a, buf_b, |_, dx, dy| {
            let m = hypotf(*dx, *dy) + eps;
            *dx /= m;
            *dy /= m;
        });
        let (dx, dy): (&[f32], &[f32]) = (buf_a, buf_b);
        divergence_expr_into(&|i| dx[i], &|i| dy[i], w, h, wt);
    } else if regtype.uses_fh() {
        gradient_xx_expr_into(est, w, h, buf_a);
        gradient_yy_expr_into(est, w, h, buf_b);
        let two = 2.0f32;
        crate::parx::each_mut_zip(buf_a, buf_b, |a, &b| *a = powf(*a, two) + powf(b, two));
        let square = &*buf_a;
        crate::parx::each_mut_enum(wt, |i, wt| *wt = two.mul_add(powf(gradient_xy_at(est, w, h, i), two), square[i]).sqrt());
        sanitize(wt);
    }
}

/// The stopping measure of the reference: `sum(|a - b| / |b|) / size`, the sum in the order of
/// the samples.
fn stopping_value(a: &[f32], b: &[f32]) -> f32 {
    let mut s = 0.0f32;
    for (&x, &r) in a.iter().zip(b) {
        s += (x - r).abs() / r.abs();
    }
    s / (a.len() as i32 as f32)
}

/// `deconvolve::rl_deconvolve_fft` on one slice; `k` is the shared kernel, which the reference
/// flips in place on every call.
#[allow(clippy::too_many_arguments)]
fn rl_fft_tile(f: &mut [f32], w: usize, h: usize, k: &mut [f32], ks: usize, lambda: f32, o: &Iter32) -> Option<usize> {
    let plane = RealPlane::new(w, h);
    let k_otf = otf(&plane, k, ks);
    flip_in_place(k, ks);
    let kflip_otf = otf(&plane, k, ks);
    let mut work = plane.work();
    let mut est = f.to_vec();
    let mut ratio = vec![0.0f32; w * h];
    let mut blurred = vec![0.0f32; w * h];
    let needs_wt = o.regtype.uses_tv() || o.regtype.uses_fh();
    let mut wt = if needs_wt { vec![0.0f32; w * h] } else { Vec::new() };
    let mut scratch = if needs_wt { vec![0.0f32; w * h] } else { Vec::new() };
    let mut before = if o.stop.is_some() { vec![0.0f32; w * h] } else { Vec::new() };
    let reallambda = 1.0f32 / lambda;
    let mut halted = None;
    let mut iter = 0usize;
    while iter < o.maxiter {
        if needs_wt {
            weight_fft_into(&est, w, h, o.regtype, &mut wt, &mut scratch, &mut blurred);
        }
        plane.filter(&est, &mut blurred, &mut work, |x, column| times(column, plane.column(&k_otf, x)));
        crate::parx::each_mut_zip(&mut blurred[..], &*f, |r, &fv| *r = fv / sane(*r));
        plane.filter(&blurred, &mut ratio, &mut work, |x, column| times(column, plane.column(&kflip_otf, x)));
        if o.stop.is_some() {
            before.copy_from_slice(&est);
        }
        let dt = o.stepsize;
        crate::parx::each_mut_enum(&mut est[..], |i, e| {
            let r = ratio[i];
            *e = match o.regtype {
                RegType::NoneMult => r * *e,
                RegType::FhMult | RegType::TvMult => r * *e * (1.0f32 / (1.0f32 - reallambda * wt[i])),
                RegType::NoneGrad => *e + dt * (-1.0f32 + r),
                RegType::FhGrad | RegType::TvGrad => *e + dt * ((-1.0f32 + reallambda * wt[i]) + r),
            };
        });
        if let Some(stop) = o.stop
            && stopping_value(&est, &before) < stop
        {
            halted = Some(iter + 1);
            iter = o.maxiter;
        }
        iter += 1;
    }
    f.copy_from_slice(&est);
    halted
}

/// `deconvolve::rl_deconvolve_naive` on one slice. The reference passes the slice as both
/// the observation and the estimate, so `f / (x * K)` reads the running estimate.
fn rl_naive_tile(x: &mut [f32], w: usize, h: usize, k: &[f32], ks: usize, lambda: f32, o: &Iter32) -> Option<usize> {
    let reallambda = 1.0f32 / lambda;
    let kf = flipped(k, ks);
    let tiny = 1.0e-9f32;
    let mut gxy = vec![0.0f32; w * h];
    let needs_wt = o.regtype.uses_tv() || o.regtype.uses_fh();
    let mut wt = if needs_wt { vec![0.0f32; w * h] } else { Vec::new() };
    let mut buf1 = vec![0.0f32; w * h];
    let mut buf2 = vec![0.0f32; w * h];
    let mut halted = None;
    let mut iter = 0usize;
    while iter < o.maxiter {
        if o.regtype.uses_tv() {
            gradient_x_into(x, w, h, &mut buf1);
            sanitize(&mut buf1);
            gradient_y_into(x, w, h, &mut buf2);
            sanitize(&mut buf2);
            crate::parx::each_mut_enum2(&mut buf1[..], &mut buf2[..], |_, gx, gy| {
                let m = hypotf(*gx, *gy);
                *gx /= m;
                *gy /= m;
            });
            divergence_member_into(&buf1, &buf2, w, h, &mut wt);
        } else if o.regtype.uses_fh() {
            let two = 2.0f32;
            gradient_xx_member_into(x, w, h, &mut buf1);
            gradient_xy_into(x, w, h, &mut gxy);
            gradient_yy_member_into(x, w, h, &mut buf2);
            crate::parx::each_mut_enum(&mut wt[..], |i, o| {
                let sxx = powf(max_noref(tiny, buf1[i]), two);
                let sxy = two * powf(max_noref(tiny, gxy[i]), two);
                let syy = powf(max_noref(tiny, buf2[i]), two);
                *o = powf(sxx + (sxy + syy), 0.5);
            });
        }
        conv2_into(x, w, h, k, ks, &mut buf1);
        crate::parx::each_mut_zip(&mut buf1[..], &*x, |r, &xv| *r = max_noref(tiny, xv / *r));
        conv2_into(&buf1, w, h, &kf, ks, &mut buf2);
        let dt = o.stepsize;
        crate::parx::each_mut_enum(x, |i, v| {
            let r = buf2[i];
            *v = match o.regtype {
                RegType::NoneMult => r * *v,
                RegType::FhMult | RegType::TvMult => r * *v * (1.0f32 / (1.0f32 - reallambda * wt[i])),
                RegType::NoneGrad => *v + dt * (-1.0f32 + r),
                RegType::FhGrad | RegType::TvGrad => *v + dt * ((-1.0f32 + reallambda * wt[i]) + r),
            };
        });
        if let Some(stop) = o.stop {
            crate::parx::each_mut_zip(&mut gxy[..], &*x, |g, &xv| *g = (xv - *g).abs() / g.abs());
            let s = sum(&gxy) / (gxy.len() as i32 as f32);
            if s < stop {
                halted = Some(iter + 1);
                iter = o.maxiter;
            }
        }
        iter += 1;
    }
    halted
}

// -----------------------------------------------------------------------------
// Split Bregman
// -----------------------------------------------------------------------------

/// `deconvolve::sb_deconvolve(x, f, K, lambda, 1, 2 sqrt 2, 256, iters)` on one slice.
fn sb_tile(x: &mut [f32], w: usize, h: usize, k: &[f32], ks: usize, lambda: f32, iters: usize) {
    sb_deconvolve(x, w, h, k, ks, lambda, 1.0, 2.0f32 * 2.0f32.sqrt(), 256.0, iters);
}

/// `deconvolve::sb_deconvolve(x, f, K, lambda, b_0, b_factor, max_beta, iters)` on a plane that
/// is both the observation and the estimate (`x = f` on entry).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sb_deconvolve(
    x: &mut [f32],
    w: usize,
    h: usize,
    k: &[f32],
    ks: usize,
    lambda: f32,
    b_0: f32,
    b_factor: f32,
    max_beta: f32,
    iters: usize,
) {
    let plane = RealPlane::new(w, h);
    let step = |at: usize| {
        let mut k = [0.0f32; 9];
        k[4] = -1.0;
        k[at] = 1.0;
        plane.kernel_spectrum(&k, 3)
    };
    let two = 2.0f32;
    let (dx_otf, dy_otf) = (step(5), step(7));
    let n = dx_otf.len();
    let dxdysq: Vec<f32> = crate::parx::collect_range(n, |i| powf(cabsf(dx_otf[i]), two) + powf(cabsf(dy_otf[i]), two));
    drop((dx_otf, dy_otf));
    let k_otf = otf(&plane, k, ks);
    let ksq: Vec<f32> = crate::parx::map_collect(&k_otf[..], |c| powf(cabsf(*c), two));
    let mut kf = plane.spectrum(x);
    crate::parx::each_mut_zip(&mut kf[..], &k_otf[..], |v, k| {
        *v = C32::new(v.re * k.re + v.im * k.im, v.im * k.re - v.re * k.im);
    });
    drop(k_otf);
    let mut work = plane.work();
    let mut beta = b_0;
    let mut adjoint = vec![0.0f32; w * h];
    let (mut wx, mut wy) = (vec![0.0f32; w * h], vec![0.0f32; w * h]);
    while beta < max_beta {
        let gamma = beta / lambda;
        for _ in 0..iters {
            // gradient.direct fused with shrinkage: forward differences, zero on the last column / row
            crate::parx::chunks_mut_enum2(&mut wx[..], &mut wy[..], w, |y, row_x, row_y| {
                let base = y * w;
                let has_next_y = y + 1 < h;
                for xi in 0..w {
                    let i = base + xi;
                    let v = x[i];
                    let gx = if xi + 1 < w { x[i + 1] - v } else { 0.0 };
                    let gy = if has_next_y { x[i + w] - v } else { 0.0 };
                    let s = 1.0f32 - 1.0f32 / max_noref(1.0f32, beta * hypotf(gx, gy));
                    row_x[xi] = gx * s;
                    row_y[xi] = gy * s;
                }
            });
            // gradient.adjoint: minus the divergence
            if w < 2 || h < 2 {
                adjoint.fill(0.0);
            } else {
                crate::parx::chunks_mut_enum(&mut adjoint[..], w, |y, row| {
                    for (xi, c) in row.iter_mut().enumerate() {
                        let i = y * w + xi;
                        let d = if xi == 0 && y == 0 {
                            wx[0] + wy[0]
                        } else if xi == w - 1 && y == 0 {
                            -wx[w - 2] + wy[w - 1]
                        } else if xi == 0 && y == h - 1 {
                            wx[i] - wy[i - w]
                        } else if xi == w - 1 && y == h - 1 {
                            -wx[i - 1] - wy[i - w]
                        } else if xi == 0 {
                            wx[i] + wy[i] - wy[i - w]
                        } else if y == 0 {
                            wx[i] - wx[i - 1] + wy[i]
                        } else if xi == w - 1 {
                            -wx[i - 1] + wy[i] - wy[i - w]
                        } else if y == h - 1 {
                            wx[i] - wx[i - 1] - wy[i - w]
                        } else {
                            wx[i] - wx[i - 1] + wy[i] - wy[i - w]
                        };
                        *c = -d;
                    }
                });
            }
            plane.filter(&adjoint, x, &mut work, |at, column| {
                let of = (plane.column(&kf, at), plane.column(&ksq, at), plane.column(&dxdysq, at));
                for (((v, kf), ksq), dxdysq) in column.iter_mut().zip(of.0).zip(of.1).zip(of.2) {
                    let den = ksq + gamma * dxdysq;
                    *v = C32::new((kf.re + gamma * v.re) / den, (kf.im + gamma * v.im) / den);
                }
            });
        }
        beta *= b_factor;
    }
}

// -----------------------------------------------------------------------------
// Driver of `deconvolve.cpp` and `image.hpp`
// -----------------------------------------------------------------------------

/// The single precision parameters of the iterative solvers.
#[derive(Debug, Clone, Copy)]
struct Iter32 {
    maxiter: usize,
    regtype: RegType,
    stepsize: f32,
    stop: Option<f32>,
}

/// `img_t::process_in_slices`: split a padded plane into tiles of the given core, extend each
/// tile by `overlap` samples taken from the neighbouring image content, run `process`, and
/// keep the core of each result.
fn process_in_slices(
    image: &[f32],
    width: usize,
    height: usize,
    overlap: usize,
    core: (usize, usize),
    mut process: impl FnMut(&mut Vec<f32>, usize, usize),
) -> Vec<f32> {
    let (core_width, core_height) = (core.0.max(1), core.1.max(1));
    let mut output = vec![0.0f32; width * height];
    let mut tile: Vec<f32> = Vec::new();
    // the border sample: a single reflection step, without repeating the edge
    let mirror = |index: isize, length: usize| -> usize {
        if index < 0 {
            (-index) as usize
        } else if index >= length as isize {
            (2 * length as isize - index - 2) as usize
        } else {
            index as usize
        }
    };
    let mut start_y = 0;
    while start_y < height {
        let end_y = (start_y + core_height).min(height);
        let actual_height = end_y - start_y;
        let pad_top = overlap.min(start_y);
        let pad_bottom = overlap.min(height - end_y);
        let mut start_x = 0;
        while start_x < width {
            let end_x = (start_x + core_width).min(width);
            let actual_width = end_x - start_x;
            let pad_left = overlap.min(start_x);
            let pad_right = overlap.min(width - end_x);
            let tile_width = actual_width + pad_left + pad_right;
            let tile_height = actual_height + pad_top + pad_bottom;
            tile.clear();
            tile.resize(tile_width * tile_height, 0.0);
            crate::parx::chunks_mut_enum(&mut tile[..], tile_width, |y, row_out| {
                let source_y = mirror((start_y + y) as isize - pad_top as isize, height);
                for (x, o) in row_out.iter_mut().enumerate() {
                    let source_x = mirror((start_x + x) as isize - pad_left as isize, width);
                    *o = image[source_y * width + source_x];
                }
            });
            process(&mut tile, tile_width, tile_height);
            for y in 0..actual_height {
                let source = (y + pad_top) * tile_width + pad_left;
                let target = (start_y + y) * width + start_x;
                output[target..target + actual_width].copy_from_slice(&tile[source..source + actual_width]);
            }
            start_x = end_x;
        }
        start_y = end_y;
    }
    output
}

fn check_dimensions(image: &[f32], width: usize, height: usize, kernel: &[f32], kernel_size: usize) -> Result<()> {
    if width == 0 || height == 0 || image.len() != width * height {
        return Err(Error::param("image", "image dimensions do not match its plane"));
    }
    if kernel_size == 0 || kernel_size.is_multiple_of(2) || kernel_size * kernel_size != kernel.len() {
        return Err(Error::param("PSF", "kernel must be a non-empty odd square"));
    }
    if crate::parx::any(image, |v| !v.is_finite()) {
        return Err(Error::param("image", "the image plane contains non-finite samples"));
    }
    if kernel.iter().any(|v| !v.is_finite()) {
        return Err(Error::param("PSF", "the kernel must be finite"));
    }
    let s = sum(kernel);
    if !s.is_finite() || s == 0.0 {
        return Err(Error::param("PSF", "kernel sum must be finite and non-zero"));
    }
    Ok(())
}

/// The driver of `wienerdec`, `fft_richardson_lucy`, `naive_richardson_lucy` and
/// `split_bregman` for one channel: the kernel normalised, the plane divided by its maximum,
/// padded by `pad`, processed slice by slice (the kernel is handed to every slice, which may
/// change it), cropped and multiplied back.
#[allow(clippy::too_many_arguments)]
fn driver(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    pad: usize,
    copies: u64,
    max_slice_size: usize,
    scale_zero: bool,
    mut solve: impl FnMut(&mut [f32], usize, usize, &mut Vec<f32>) -> Option<usize>,
) -> Result<(Vec<f32>, Option<usize>)> {
    check_dimensions(image, width, height, kernel, kernel_size)?;
    let ks = sum(kernel);
    let mut k: Vec<f32> = kernel.iter().map(|&v| v / ks).collect();
    let max = max_fold(image);
    // a black plane has no maximum to be scaled by, and nothing to restore
    if scale_zero && max == 0.0 && !crate::parx::any(image, |v| *v != 0.0) {
        return Ok((image.to_vec(), None));
    }
    // wiener divides only by a maximum other than 0 and 1, the iterative ones by any but 1
    let divide = max != 1.0 && (scale_zero || max != 0.0);
    let source: Vec<f32> = if divide { crate::parx::map_collect(image, |&v| v / max) } else { image.to_vec() };
    let (padded, pw, ph) = add_padding(&source, width, height, pad, pad);
    let overlap = kernel_size / 2;
    let core = slice_cores(pw, ph, overlap, copies, planned_memory(pw, ph, overlap, copies), max_slice_size);
    let mut halted: Option<usize> = None;
    let processed = process_in_slices(&padded, pw, ph, overlap, core, |tile, tw, th| {
        if let Some(iteration) = solve(tile, tw, th, &mut k) {
            halted.get_or_insert(iteration);
        }
    });
    let mut output = vec![0.0f32; width * height];
    crate::parx::chunks_mut_enum(&mut output[..], width, |y, row| {
        let src = &processed[(y + pad) * pw + pad..(y + pad) * pw + pad + width];
        for (o, &v) in row.iter_mut().zip(src) {
            *o = if max != 1.0 { v * max } else { v };
        }
    });
    Ok((output, halted))
}

/// the engine `wiener`: the Fourier-domain Wiener filter of one float plane with an explicit PSF.
///
/// `sigma` is the noise power in `|H|^2 + sigma`, which the command sets to `1 / alpha` in
/// single precision (`-alpha=`, default 500); an infinite `sigma` (`-alpha=0`) gives a zero plane.
pub fn wiener_plane(image: &[f32], width: usize, height: usize, kernel: &[f32], kernel_size: usize, sigma: f32) -> Result<Vec<f32>> {
    if sigma.is_nan() || sigma < 0.0 {
        return Err(Error::param("alpha", "the noise parameter must be non-negative"));
    }
    if sigma.is_infinite() {
        check_dimensions(image, width, height, kernel, kernel_size)?;
        return Ok(vec![0.0; width * height]);
    }
    let pad = kernel_size / 2;
    driver(image, width, height, kernel, kernel_size, pad, 8, 32769, false, |tile, tw, th, k| {
        edgetaper(tile, tw, th, k, kernel_size, 3);
        on_a_fast_plane(tile, tw, th, 2 * kernel_size, |tile, tw, th| wiener_tile(tile, tw, th, k, kernel_size, sigma));
        None
    })
    .map(|(plane, _)| plane)
}

/// The convolution of a tile with the nearest sample reflected at its edge: the iteration of Van
/// Cittert reads the estimate beyond the frame, and a zero there pulls the border up every pass.
fn convolve_reflected_into(image: &[f64], width: usize, height: usize, taps: &[taps::Tap<f64>], out: &mut [f64]) {
    let mirror = |i: isize, n: isize| -> usize {
        let i = if i < 0 { -i } else { i };
        let i = if i >= n { 2 * (n - 1) - i } else { i };
        i.clamp(0, n - 1) as usize
    };
    let edge = |x: usize, y: usize| {
        let mut acc = 0.0f64;
        for &(k, dx, dy) in taps {
            acc += k * image[mirror(y as isize + dy, height as isize) * width + mirror(x as isize + dx, width as isize)];
        }
        acc
    };
    let (image, out) = (&image[..width * height], &mut out[..width * height]);
    taps::plane(image, out, width, taps, |v| 0.0 + taps[0].0 * v, |a, k, v| a + k * v, |a| a, edge);
}

/// The samples a kernel takes: all of them in one pass or, when the kernel is the product of a row
/// and a column to the precision its numbers have, those of the row and then those of the column.
fn passes_of(kernel: &[f64], size: usize) -> Vec<Vec<taps::Tap<f64>>> {
    let half = size as isize / 2;
    let place = |i: usize| (i as isize % size as isize - half, i as isize / size as isize - half);
    let peak = (0..size * size).max_by(|a, b| kernel[*a].abs().total_cmp(&kernel[*b].abs())).unwrap_or(0);
    let row: Vec<f64> = (0..size).map(|x| kernel[peak / size * size + x]).collect();
    let column: Vec<f64> = (0..size).map(|y| kernel[y * size + peak % size] / kernel[peak]).collect();
    let product = |i: usize| row[i % size] * column[i / size];
    if size > 3 && (0..size * size).all(|i| (product(i) - kernel[i]).abs() <= 3e-7 * kernel[peak].abs()) {
        let along = |values: &[f64], down: bool| {
            let tap = |(i, k): (usize, &f64)| if down { (*k, 0, i as isize - half) } else { (*k, i as isize - half, 0) };
            values.iter().enumerate().map(tap).collect()
        };
        return vec![along(&row, false), along(&column, true)];
    }
    vec![(0..size * size).map(|i| (kernel[i], place(i).0, place(i).1)).collect()]
}

/// One Van Cittert run over a tile: `f <- f + relaxation * (g - K * f)`, in double precision,
/// with the kernel the caller gave.
fn vancittert_tile(tile: &mut [f32], width: usize, height: usize, kernel: &[f32], kernel_size: usize, iterations: usize, relaxation: f64) {
    let image: Vec<f64> = crate::parx::map_collect(tile, |&v| f64::from(v));
    let kernel: Vec<f64> = kernel.iter().map(|&v| f64::from(v)).collect();
    let passes = passes_of(&kernel, kernel_size);
    let mut estimate = image.clone();
    let mut blurred = vec![0.0f64; width * height];
    let mut rows = vec![0.0f64; if passes.len() > 1 { width * height } else { 0 }];
    for _ in 0..iterations {
        match &passes[..] {
            [along, down] => {
                convolve_reflected_into(&estimate, width, height, along, &mut rows);
                convolve_reflected_into(&rows, width, height, down, &mut blurred);
            }
            whole => whole.iter().for_each(|taps| convolve_reflected_into(&estimate, width, height, taps, &mut blurred)),
        }
        crate::parx::each_mut_enum(&mut estimate[..], |i, value| {
            *value += relaxation * (image[i] - blurred[i]);
        });
    }
    crate::parx::each_mut_zip(tile, &estimate[..], |o, &v| {
        *o = v as f32;
    });
}

/// Van Cittert restoration of one float plane with an explicit PSF: the classic iteration
/// `f <- f + relaxation * (g - K * f)`, run on the kernel the tool was given.
pub fn vancittert_plane(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    iterations: usize,
    relaxation: f64,
) -> Result<Vec<f32>> {
    if iterations == 0 {
        return Err(Error::param("iters", "the number of iterations must be at least 1"));
    }
    if !relaxation.is_finite() || relaxation <= 0.0 {
        return Err(Error::param("relax", "the relaxation must be greater than zero"));
    }
    driver(image, width, height, kernel, kernel_size, kernel_size / 2, 4, 32769, true, |tile, tw, th, k| {
        vancittert_tile(tile, tw, th, k, kernel_size, iterations, relaxation);
        None
    })
    .map(|(plane, _)| plane)
}

/// `args.alpha` of the reference: `1 / alpha` in single precision.
fn alpha32(alpha: f64) -> f32 {
    1.0f32 / (alpha as f32)
}

/// the engine `rl`: Richardson-Lucy deconvolution of one float plane with an explicit PSF.
///
/// With a kernel smaller than `options.fft_cutoff` the naive convolution is used, otherwise
/// the Fourier form, matching the choice of `deconvolve()` in the reference.
pub fn rl_plane(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    options: &IterativeOptions,
) -> Result<Vec<f32>> {
    rl_plane_with_report(image, width, height, kernel, kernel_size, options).map(|(plane, _)| plane)
}

/// The same as [`rl_plane`], also returning the iteration at which the stopping criterion
/// halted the solver, if it did (1-based, as the reference logs it).
pub fn rl_plane_with_report(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    options: &IterativeOptions,
) -> Result<(Vec<f32>, Option<usize>)> {
    if !options.alpha.is_finite() || options.alpha < 0.0 {
        return Err(Error::param("alpha", "must be finite and non-negative"));
    }
    if options.max_iter == 0 {
        return Err(Error::param("iters", "must be at least 1"));
    }
    if let Some(stop) = options.stop
        && !(0.0..=1.0).contains(&stop)
    {
        return Err(Error::param("stop", "must be between 0 and 1"));
    }
    if max_fold(image) == 0.0 {
        return Err(Error::param("deconvolution", "the image is black, there is nothing to deconvolve, aborting"));
    }
    let use_fft = kernel_size >= options.fft_cutoff;
    let copies = if use_fft { if options.regtype.uses_tv() { 12 } else { 10 } } else { 7 };
    let pad = if use_fft { kernel_size / 2 } else { 2 * kernel_size };
    // `2.f / lambda` of the caller, `lambda` being `args.alpha`
    let lambda = 2.0f32 / alpha32(options.alpha);
    let o = Iter32 {
        maxiter: options.max_iter,
        regtype: options.regtype,
        stepsize: options.stepsize as f32,
        stop: options.stop.map(|s| s as f32),
    };
    driver(image, width, height, kernel, kernel_size, pad, copies, options.max_slice_size, true, |tile, tw, th, k| {
        edgetaper(tile, tw, th, k, kernel_size, 3);
        if use_fft {
            on_a_fast_plane(tile, tw, th, 2 * kernel_size, |tile, tw, th| rl_fft_tile(tile, tw, th, k, kernel_size, lambda, &o))
        } else {
            rl_naive_tile(tile, tw, th, k, kernel_size, lambda, &o)
        }
    })
}

/// the engine `sb`: Split Bregman deconvolution of one float plane with an explicit PSF.
pub fn sb_plane(
    image: &[f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    kernel_size: usize,
    options: &IterativeOptions,
) -> Result<Vec<f32>> {
    if !options.alpha.is_finite() || options.alpha <= 0.0 {
        return Err(Error::param("alpha", "must be finite and positive"));
    }
    if options.max_iter == 0 {
        return Err(Error::param("iters", "must be at least 1"));
    }
    if max_fold(image) == 0.0 {
        return Err(Error::param("deconvolution", "the image is black, there is nothing to deconvolve, aborting"));
    }
    let lambda = 2.0f32 / alpha32(options.alpha);
    let iters = options.max_iter;
    let pad = kernel_size / 2;
    driver(image, width, height, kernel, kernel_size, pad, 16, options.max_slice_size, true, |tile, tw, th, k| {
        edgetaper(tile, tw, th, k, kernel_size, 3);
        on_a_fast_plane(tile, tw, th, 2 * kernel_size, |tile, tw, th| sb_tile(tile, tw, th, k, kernel_size, lambda, iters));
        None
    })
    .map(|(plane, _)| plane)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn delta_psf_keeps_the_plane_up_to_the_wiener_regularizer() {
        let image = [0.0f32, 0.25, 0.5, 1.0, 0.75, 0.125];
        let out = wiener_plane(&image, 3, 2, &[1.0], 1, 0.5).unwrap();
        for (actual, expected) in out.iter().zip(image) {
            assert!((*actual - expected / 1.5).abs() < 1.0e-6, "{actual} != {}", expected / 1.5);
        }
    }

    #[test]
    fn alpha_zero_limit_produces_a_zero_plane() {
        let out = wiener_plane(&[0.1, 0.2, 0.3, 0.4], 2, 2, &[1.0], 1, f32::INFINITY).unwrap();
        assert_eq!(out, [0.0; 4]);
    }

    #[test]
    fn slice_cores_follow_best_compromise_and_the_good_sizes() {
        let ample = u64::MAX;
        assert_eq!(slice_cores(206, 270, 7, 12, ample, 32769), (192, 256));
        assert_eq!(slice_cores(78, 54, 2, 7, ample, 32769), (74, 50));

        let memory_for_256 = slice_memory_bytes(256, 256, 7, 12);
        assert!(slice_cores(1000, 1000, 7, 12, memory_for_256, 32769).0 <= 256);
        // /core/max_slice_size clamps the planned slice, and the core subtracts the overlap.
        assert_eq!(slice_cores(1000, 1000, 7, 12, ample, 512), (498, 498));
        assert_eq!(slice_cores(1000, 1000, 7, 12, ample, 511), (1010, 1010), "outside the permitted range the preference is inert");
    }

    #[test]
    fn the_product_follows_libgcc() {
        assert_eq!(cmul(C32::new(1.0, 2.0), C32::new(3.0, 4.0)), C32::new(-5.0, 10.0));
    }

    /// The number of cores changes nothing in the result of any solver.
    #[test]
    fn the_cores_leave_the_result_as_it_is() {
        let (w, h) = (230usize, 197usize);
        let image: Vec<f32> = (0..w * h).map(|i| 0.1 + ((i * 7919) % 1009) as f32 / 4000.0 + f32::from(i % 613 == 0) * 0.5).collect();
        let size = 17usize;
        let kernel: Vec<f32> = (0..size * size)
            .map(|i| {
                let (dx, dy) = ((i % size) as f32 - 8.0, (i / size) as f32 - 8.0);
                (-(dx * dx + 1.3 * dy * dy) / 9.0).exp()
            })
            .collect();
        let solve = |regtype: RegType| {
            let options = IterativeOptions { max_iter: 4, regtype, ..IterativeOptions::default() };
            rl_plane(&image, w, h, &kernel, size, &options).unwrap()
        };
        let all = || {
            let mut out: Vec<Vec<f32>> = [RegType::NoneMult, RegType::FhGrad, RegType::TvGrad].map(solve).into();
            out.push(wiener_plane(&image, w, h, &kernel, size, 0.002).unwrap());
            out.push(sb_plane(&image, w, h, &kernel, size, &IterativeOptions { max_iter: 2, ..IterativeOptions::default() }).unwrap());
            out
        };
        let whole = all();
        for cores in [1, 3] {
            assert!(astrot_core::host::with_cores(cores, all) == whole, "{cores} cores");
        }
    }

    /// The solvers give the frame what they give it on the plane of its own size, right up to its
    /// border: the plane is larger only for the transforms.
    #[test]
    fn the_faster_plane_leaves_the_frame_as_it_is() {
        let (w, h, size) = (211usize, 197usize, 17usize);
        let image: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                0.3 + 0.1 * (x / 9.0).sin() * (y / 7.0).cos()
                    + 0.0005 * x
                    + 0.3 * (-((x - 205.0).powi(2) + (y - 192.0).powi(2)) / 20.0).exp()
            })
            .collect();
        let gauss = |i: usize| (-((i % size) as f32 - 8.0).powi(2) / 9.0 - ((i / size) as f32 - 8.0).powi(2) / 9.0).exp();
        let mut kernel: Vec<f32> = (0..size * size).map(gauss).collect();
        let total = sum(&kernel);
        kernel.iter_mut().for_each(|k| *k /= total);
        let (mut plane, pw, ph) = add_padding(&image, w, h, size / 2, size / 2);
        assert!((fast_side(pw, 2 * size), fast_side(ph, 2 * size)) != (pw, ph), "a size already fast tries nothing");
        edgetaper(&mut plane, pw, ph, &kernel, size, 3);
        let o = Iter32 { maxiter: 10, regtype: RegType::NoneMult, stepsize: 0.0005, stop: None };
        type Solver<'a> = &'a dyn Fn(&mut [f32], usize, usize);
        let solvers: [Solver; 3] = [
            &|v, w, h| assert!(rl_fft_tile(v, w, h, &mut kernel.clone(), size, 6000.0, &o).is_none()),
            &|v, w, h| wiener_tile(v, w, h, &kernel, size, 0.002),
            &|v, w, h| sb_tile(v, w, h, &kernel, size, 6000.0, 1),
        ];
        for (n, solve) in solvers.iter().enumerate() {
            let (mut own, mut fast) = (plane.clone(), plane.clone());
            solve(&mut own, pw, ph);
            on_a_fast_plane(&mut fast, pw, ph, 2 * size, |v, w, h| solve(v, w, h));
            let inside = |i: usize| (8..8 + w).contains(&(i % pw)) && (8..8 + h).contains(&(i / pw));
            let far = (0..pw * ph).filter(|i| inside(*i)).map(|i| (own[i] - fast[i]).abs()).fold(0.0f32, f32::max);
            assert!(far < [1.0e-5, 1.0e-5, 2.0e-3][n], "solver {n}: {far}");
        }
    }

    /// The taper of a plane brought to a fast size is the one of its own size.
    #[test]
    fn the_taper_is_that_of_the_plane_itself() {
        let (w, h, size) = (61usize, 47usize, 7usize);
        let image: Vec<f32> = (0..w * h).map(|i| ((i * 7919) % 1009) as f32 / 1009.0).collect();
        let kernel: Vec<f32> = (0..size * size).map(|i| 1.0 + (i % 5) as f32).collect();
        let total: f32 = kernel.iter().sum();
        let kernel: Vec<f32> = kernel.iter().map(|k| k / total).collect();
        let mut out = image.clone();
        edgetaper(&mut out, w, h, &kernel, size, 1);
        let weight = |i: usize, n: usize| {
            let d = i.min(n - 1 - i);
            let inside = if i < n - 1 - i { d >= size } else { i <= n - size };
            if inside { 1.0 } else { (d as f64 * std::f64::consts::PI / (2.0 * size as f64 - 1.0)).sin().powi(2) }
        };
        for (i, o) in out.iter().enumerate() {
            let (x, y) = (i % w, i / w);
            let around = (0..size * size).map(|j| {
                let (sx, sy) = ((x + w + 3 - j % size) % w, (y + h + 3 - j / size) % h);
                f64::from(kernel[j]) * f64::from(image[sy * w + sx])
            });
            let t = weight(x, w) * weight(y, h);
            let wanted = t * f64::from(image[i]) + (1.0 - t) * around.sum::<f64>();
            assert!((f64::from(*o) - wanted).abs() < 2.0e-6, "{x},{y}: {o} {wanted}");
        }
    }

    /// A plane that fits is one slice, a larger one is cut the same way on every computer.
    #[test]
    fn the_slices_follow_the_plane_alone() {
        assert_eq!(planned_memory(6252, 4176, 7, 16), u64::MAX);
        assert_eq!(planned_memory(14_000, 9_000, 7, 16), SLICE_MEMORY);
    }

    #[test]
    fn rejects_even_or_zero_sum_kernels() {
        assert!(wiener_plane(&[0.5; 4], 2, 2, &[1.0; 4], 2, 0.1).is_err());
        assert!(wiener_plane(&[0.5; 4], 2, 2, &[0.0], 1, 0.1).is_err());
    }

    #[test]
    fn richardson_lucy_sharpens_and_keeps_the_flux() {
        let (w, h) = (48usize, 40usize);
        let kernel = [0.0625f32, 0.125, 0.0625, 0.125, 0.25, 0.125, 0.0625, 0.125, 0.0625];
        let mut image = vec![0.02f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 - 23.5;
                let dy = y as f32 - 19.5;
                image[y * w + x] += 0.8 * (-(dx * dx + dy * dy) / 8.0).exp();
            }
        }
        let before: f64 = image.iter().map(|&v| f64::from(v)).sum();
        let options = IterativeOptions { max_iter: 10, regtype: RegType::NoneMult, ..IterativeOptions::default() };
        let out = rl_plane(&image, w, h, &kernel, 3, &options).unwrap();
        let after: f64 = out.iter().map(|&v| f64::from(v)).sum();
        assert!((after - before).abs() < 0.1 * before, "flux {before} -> {after}");
        let peak_before = image.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let peak_after = out.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(peak_after > peak_before * 1.05, "peak {peak_before} -> {peak_after}");
    }

    #[test]
    fn richardson_lucy_refuses_a_black_image() {
        assert!(rl_plane(&[0.0; 16], 4, 4, &[1.0], 1, &IterativeOptions::default()).is_err());
    }

    #[test]
    fn a_unit_kernel_is_a_no_op_for_multiplicative_richardson_lucy() {
        let (w, h) = (24usize, 18usize);
        let image: Vec<f32> = (0..w * h).map(|i| 0.1 + 0.5 * (((i * 37) % 101) as f32 / 101.0)).collect();
        let options = IterativeOptions { max_iter: 4, regtype: RegType::NoneMult, ..IterativeOptions::default() };
        let naive = rl_plane(&image, w, h, &[1.0], 1, &IterativeOptions { fft_cutoff: 15, ..options }).unwrap();
        let fft = rl_plane(&image, w, h, &[1.0], 1, &IterativeOptions { fft_cutoff: 1, ..options }).unwrap();
        for ((a, b), &source) in naive.iter().zip(&fft).zip(&image) {
            assert!((a - source).abs() < 1.0e-6, "{a} {b} {}", source);
            assert!((b - source).abs() < 1.0e-6, "{a} {b} {}", source);
        }
    }

    #[test]
    fn split_bregman_keeps_the_mean_on_a_flat_plane() {
        let (w, h) = (16usize, 16usize);
        let image = vec![0.3f32; w * h];
        let out = sb_plane(&image, w, h, &[1.0], 1, &IterativeOptions { max_iter: 2, ..IterativeOptions::default() }).unwrap();
        let mean: f64 = out.iter().map(|&v| f64::from(v)).sum::<f64>() / (w * h) as f64;
        assert!((mean - 0.3).abs() < 0.02, "{mean}");
    }

    #[test]
    fn a_kernel_that_splits_gives_the_result_of_the_whole_one() {
        let (w, h, size) = (61, 47, 9);
        let image: Vec<f64> = (0..w * h).map(|i| (i * 7919 % 1009) as f64 / 1009.0).collect();
        let bell = |d: f64| (-d * d / 6.0).exp();
        let round: Vec<f64> =
            (0..size * size).map(|i| f64::from((bell(i as f64 % 9.0 - 4.0) * bell((i / 9) as f64 - 4.0) / 18.0) as f32)).collect();
        let passes = passes_of(&round, size);
        assert_eq!(passes.len(), 2);
        let whole: Vec<taps::Tap<f64>> = (0..size * size).map(|i| (round[i], (i % size) as isize - 4, (i / size) as isize - 4)).collect();
        let (mut one, mut rows, mut two) = (vec![0.0; w * h], vec![0.0; w * h], vec![0.0; w * h]);
        convolve_reflected_into(&image, w, h, &whole, &mut one);
        convolve_reflected_into(&image, w, h, &passes[0], &mut rows);
        convolve_reflected_into(&rows, w, h, &passes[1], &mut two);
        assert!(one.iter().zip(&two).all(|(a, b)| (a - b).abs() < 1e-7));
        let mut slanted = round;
        slanted[10] += 0.001;
        assert_eq!(passes_of(&slanted, size).len(), 1);
    }

    #[test]
    fn multiplicative_variants_map_from_the_gradient_forms() {
        assert_eq!(RegType::TvGrad.multiplicative(), RegType::TvMult);
        assert_eq!(RegType::FhGrad.multiplicative(), RegType::FhMult);
        assert_eq!(RegType::NoneGrad.multiplicative(), RegType::NoneMult);
    }
}
