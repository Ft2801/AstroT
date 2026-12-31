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
// -----------------------------------------------------------------------------

//! The single precision Fourier transforms of the engine, made line by line: the lines are shared
//! out among the cores and each one is transformed alone, with a plan that depends on its length
//! only. The numbers are the same at every run and with any number of cores. Without the library
//! the same lines run on the radix passes of [`crate::pocketfft`].

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub use astrot_fftw::{AlignedBuf, C32};
use astrot_fftw::{Kind, reals};

use crate::pocketfft::{Cx, PocketC};

/// `FFTW_FORWARD` / `FFTW_BACKWARD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir {
    /// The forward transform (exponent `-1`), unscaled.
    Forward,
    /// The backward transform (exponent `+1`), unscaled.
    Backward,
}

/// Whether the lines are shared out among the cores (`core.fftw_multithreaded`, on by default).
static MULTITHREADED: AtomicBool = AtomicBool::new(true);

/// Publishes the preference `core.fftw_multithreaded`.
pub fn configure(multithreaded: bool) {
    MULTITHREADED.store(multithreaded, Ordering::Relaxed);
}

/// The parts of `n` samples of `s` through `f`, on every core unless `serial`.
fn share<T: Send, S>(
    s: &mut [T],
    n: usize,
    cost: usize,
    serial: bool,
    init: impl Fn() -> S + Sync + Send,
    f: impl Fn(usize, &mut [T], &mut S) + Sync + Send,
) {
    if serial {
        let mut scratch = init();
        s.chunks_mut(n).enumerate().for_each(|(i, part)| f(i, part, &mut scratch));
    } else {
        crate::parx::costly_rows_init(s, n, cost, init, f);
    }
}

/// The unscaled transform, in place, of a complex plane of `h` rows of `w` samples.
pub fn plane(buf: &mut [C32], h: usize, w: usize, dir: Dir) {
    let kind = if dir == Dir::Forward { Kind::Forward } else { Kind::Backward };
    let serial = !MULTITHREADED.load(Ordering::Relaxed);
    let buf = &mut buf[..h * w];
    if w > 1 && h > 0 {
        let rows = Line::new(w, kind);
        share(
            buf,
            w,
            w,
            serial,
            || AlignedBuf::zeroed(w),
            |_, row, line| {
                line.copy_from_slice(row);
                rows.run(line);
                row.copy_from_slice(line);
            },
        );
    }
    if h > 1 && w > 0 {
        let lines = Line::new(h, kind);
        let stride = h.next_multiple_of(ALIGNED);
        let mut columns = AlignedBuf::zeroed(w * stride);
        let rows = &*buf;
        share(
            &mut columns[..],
            TOGETHER * stride,
            TOGETHER * stride,
            serial,
            || (),
            |i, part, ()| {
                for (y, row) in rows.chunks_exact(w).enumerate() {
                    for (x, v) in row[i * TOGETHER..].iter().take(TOGETHER).enumerate() {
                        part[x * stride + y] = *v;
                    }
                }
                part.chunks_mut(stride).for_each(|column| lines.run(column));
            },
        );
        let columns = &columns;
        share(
            buf,
            TOGETHER * w,
            TOGETHER * w,
            serial,
            || (),
            |i, part, ()| {
                for (x, column) in columns.chunks_exact(stride).enumerate() {
                    for (row, v) in part.chunks_exact_mut(w).zip(&column[i * TOGETHER..h]) {
                        row[x] = *v;
                    }
                }
            },
        );
    }
}

/// The transform of one line in place, by the library or by the radix passes.
enum Line {
    Fftw(Arc<astrot_fftw::Line>),
    Own(Box<PocketC<f32>>, usize, Kind),
}

impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if matches!(self, Self::Fftw(_)) { "Fftw" } else { "Own" })
    }
}

impl Line {
    /// The plan of a line of `n` samples, from those already made.
    fn new(n: usize, kind: Kind) -> Self {
        type Lines = Mutex<HashMap<(usize, Kind), Arc<astrot_fftw::Line>>>;
        static LINES: std::sync::OnceLock<Lines> = std::sync::OnceLock::new();
        let mut lines = LINES.get_or_init(Mutex::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(line) = lines.get(&(n, kind)) {
            return Self::Fftw(Arc::clone(line));
        }
        match astrot_fftw::Line::new(n, kind) {
            Some(line) => {
                let line = Arc::new(line);
                lines.insert((n, kind), Arc::clone(&line));
                Self::Fftw(line)
            }
            None => Self::Own(Box::new(PocketC::new(n)), n, kind),
        }
    }

    fn run(&self, samples: &mut [C32]) {
        let (plan, n, kind) = match self {
            Self::Fftw(line) => {
                line.run(samples);
                return;
            }
            Self::Own(plan, n, kind) => (plan, *n, *kind),
        };
        let mut line: Vec<Cx<f32>> = match kind {
            Kind::Real => reals(samples)[..n].iter().map(|&v| Cx::new(v, 0.0)).collect(),
            Kind::RealBack => (0..n)
                .map(|i| if i <= n / 2 { Cx::new(samples[i].re, samples[i].im) } else { Cx::new(samples[n - i].re, -samples[n - i].im) })
                .collect(),
            Kind::Forward | Kind::Backward => samples[..n].iter().map(|v| Cx::new(v.re, v.im)).collect(),
        };
        plan.exec(&mut line, 1.0, matches!(kind, Kind::Forward | Kind::Real));
        if kind == Kind::RealBack {
            reals(samples).iter_mut().zip(&line).for_each(|(o, v)| *o = v.r);
        } else {
            samples[..kind.room(n)].iter_mut().zip(&line).for_each(|(o, v)| *o = C32::new(v.r, v.i));
        }
    }
}

/// The rows, and the columns, taken together: a few cache lines of each at a time.
const TOGETHER: usize = 16;
/// The samples a column is rounded up to, so that each one starts aligned.
const ALIGNED: usize = 8;

/// The Fourier transform of real planes of one size. The half spectrum is kept by columns, each one
/// at a multiple of [`Self::stride`]. The rows and then the columns are transformed one by one, a
/// few together, so that the samples in work stay in the cache of a core: a transform of the whole
/// plane at once waits for the memory most of its time.
#[derive(Debug)]
pub struct RealPlane {
    w: usize,
    h: usize,
    rows: Line,
    rows_back: Line,
    columns: Line,
    columns_back: Line,
    serial: bool,
}

/// What [`RealPlane::filter`] works on, kept from one call to the next.
#[derive(Debug)]
pub struct Work {
    rows: AlignedBuf,
    columns: AlignedBuf,
}

impl RealPlane {
    /// The transforms of the planes of `h` rows of `w` samples, neither of them zero.
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            rows: Line::new(w, Kind::Real),
            rows_back: Line::new(w, Kind::RealBack),
            columns: Line::new(h, Kind::Forward),
            columns_back: Line::new(h, Kind::Backward),
            serial: !MULTITHREADED.load(Ordering::Relaxed),
        }
    }

    /// The columns of the half spectrum.
    pub fn columns(&self) -> usize {
        self.w / 2 + 1
    }

    /// The samples from a column to the next.
    pub fn stride(&self) -> usize {
        self.h.next_multiple_of(ALIGNED)
    }

    /// The part `x` of a plane kept by columns as the half spectrum is.
    pub fn column<'a, T>(&self, plane: &'a [T], x: usize) -> &'a [T] {
        &plane[x * self.stride()..][..self.h]
    }

    /// The buffers [`Self::filter`] works on.
    pub fn work(&self) -> Work {
        Work { rows: AlignedBuf::zeroed(self.columns() * self.h), columns: AlignedBuf::zeroed(self.columns() * self.stride()) }
    }

    /// The columns of the transform of `src`, each handed to `f` with its number.
    fn forward(&self, src: &[f32], work: &mut Work, f: impl Fn(usize, &mut [C32]) + Sync + Send) {
        let (w, half, stride) = (self.w, self.columns(), self.stride());
        share(
            &mut work.rows[..],
            half,
            half,
            self.serial,
            || AlignedBuf::zeroed(half),
            |y, row, line| {
                reals(line)[..w].copy_from_slice(&src[y * w..(y + 1) * w]);
                self.rows.run(line);
                row.copy_from_slice(line);
            },
        );
        let rows = &work.rows;
        share(
            &mut work.columns[..],
            TOGETHER * stride,
            TOGETHER * stride,
            self.serial,
            || (),
            |i, part, ()| {
                let x0 = i * TOGETHER;
                for (y, row) in rows.chunks_exact(half).enumerate() {
                    for (x, v) in row[x0..].iter().take(TOGETHER).enumerate() {
                        part[x * stride + y] = *v;
                    }
                }
                for (x, column) in part.chunks_mut(stride).enumerate() {
                    self.columns.run(column);
                    f(x0 + x, &mut column[..self.h]);
                }
            },
        );
    }

    /// The half spectrum of `src`, unscaled.
    pub fn spectrum(&self, src: &[f32]) -> AlignedBuf {
        let mut work = self.work();
        self.forward(src, &mut work, |_, _| {});
        work.columns
    }

    /// `src` through a filter of the Fourier domain into `dst`: `f(x, column)` changes the column
    /// `x` of the half spectrum, which is then divided by the samples of the plane and brought back.
    pub fn filter(&self, src: &[f32], dst: &mut [f32], work: &mut Work, f: impl Fn(usize, &mut [C32]) + Sync + Send) {
        let (w, half, stride) = (self.w, self.columns(), self.stride());
        let norm = (w * self.h) as i32 as f32;
        self.forward(src, work, |x, column| {
            f(x, column);
            column.iter_mut().for_each(|v| *v = C32::new(v.re / norm, v.im / norm));
        });
        // the columns back in place, then the rows, a few at a time out of all the columns
        share(&mut work.columns[..], stride, stride, self.serial, || (), |_, column, ()| self.columns_back.run(column));
        let columns = &work.columns;
        let room = half.next_multiple_of(ALIGNED);
        share(
            &mut dst[..w * self.h],
            TOGETHER * w,
            TOGETHER * w,
            self.serial,
            || AlignedBuf::zeroed(TOGETHER * room),
            |i, part, lines| {
                let y0 = i * TOGETHER;
                let count = part.len() / w;
                for (x, column) in columns.chunks_exact(stride).enumerate() {
                    for (y, v) in column[y0..y0 + count].iter().enumerate() {
                        lines[y * room + x] = *v;
                    }
                }
                for (row, line) in part.chunks_exact_mut(w).zip(lines.chunks_exact_mut(room)) {
                    self.rows_back.run(line);
                    row.copy_from_slice(&reals(line)[..w]);
                }
            },
        );
    }

    /// The transforms of the rows of `src`, one after the other.
    fn few_rows(&self, src: &[f32]) -> AlignedBuf {
        let (w, half) = (self.w, self.columns());
        let mut rows = AlignedBuf::zeroed(half * (src.len() / w));
        share(
            &mut rows[..],
            half,
            half,
            self.serial,
            || AlignedBuf::zeroed(half),
            |y, row, line| {
                reals(line)[..w].copy_from_slice(&src[y * w..(y + 1) * w]);
                self.rows.run(line);
                row.copy_from_slice(line);
            },
        );
        rows
    }

    /// The half spectrum of the plane that is zero but for the rows `at`, which are those of `src`.
    pub fn spectrum_of_rows(&self, src: &[f32], at: &[usize]) -> AlignedBuf {
        let (half, stride) = (self.columns(), self.stride());
        let rows = self.few_rows(src);
        let mut out = AlignedBuf::zeroed(half * stride);
        share(
            &mut out[..],
            stride,
            stride,
            self.serial,
            || (),
            |x, column, ()| {
                at.iter().enumerate().for_each(|(i, y)| column[*y] = rows[i * half + x]);
                self.columns.run(column);
            },
        );
        out
    }

    /// `img_t::padcirc`: the rows of the plane that hold a kernel of `(kw, kh)` samples with its centre on
    /// the origin, what falls outside wrapped around into the far corners, and which rows they are.
    pub fn kernel_rows(&self, (kw, kh): (usize, usize), sample: impl Fn(usize, usize) -> f32) -> (Vec<f32>, Vec<usize>) {
        let (w, h) = (self.w, self.h);
        let mut rows = vec![0.0f32; w * kh];
        for (y, row) in rows.chunks_exact_mut(w).enumerate() {
            for x in 0..kw {
                row[(x + w - kw / 2) % w] = sample(x, y);
            }
        }
        (rows, (0..kh).map(|y| (y + h - kh / 2) % h).collect())
    }

    /// The half spectrum of a square kernel of `ks` samples a side, laid out by [`Self::kernel_rows`].
    pub fn kernel_spectrum(&self, k: &[f32], ks: usize) -> AlignedBuf {
        let (rows, at) = self.kernel_rows((ks, ks), |x, y| k[y * ks + x]);
        self.spectrum_of_rows(&rows, &at)
    }

    /// [`Self::filter`] for the plane that is zero but for the rows `at`, which are those of `src`: only
    /// its rows `to` come back, in `dst`. The other rows are never worked out.
    pub fn filter_rows(&self, src: &[f32], at: &[usize], dst: &mut [f32], to: &[usize], f: impl Fn(usize, &mut [C32]) + Sync + Send) {
        let (w, half, stride) = (self.w, self.columns(), self.stride());
        let norm = (w * self.h) as i32 as f32;
        let rows = self.few_rows(src);
        let mut back = AlignedBuf::zeroed(half * to.len());
        share(
            &mut back[..],
            to.len().max(1),
            stride,
            self.serial,
            || AlignedBuf::zeroed(stride),
            |x, kept, column| {
                column.fill(C32::new(0.0, 0.0));
                at.iter().enumerate().for_each(|(i, y)| column[*y] = rows[i * half + x]);
                self.columns.run(column);
                f(x, &mut column[..self.h]);
                column.iter_mut().for_each(|v| *v = C32::new(v.re / norm, v.im / norm));
                self.columns_back.run(column);
                kept.iter_mut().zip(to).for_each(|(v, y)| *v = column[*y]);
            },
        );
        share(
            &mut dst[..w * to.len()],
            w,
            w,
            self.serial,
            || AlignedBuf::zeroed(half),
            |i, row, line| {
                line.iter_mut().enumerate().for_each(|(x, v)| *v = back[x * to.len() + i]);
                self.rows_back.run(line);
                row.copy_from_slice(&reals(line)[..w]);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_plane_is_filtered_as_by_the_plain_sums() {
        for (w, h) in [(1usize, 1usize), (6, 10), (9, 7), (34, 21), (300, 130)] {
            let src: Vec<f32> = (0..w * h).map(|i| ((i * 7919) % 101) as f32 / 101.0).collect();
            let plane = RealPlane::new(w, h);
            let mut work = plane.work();
            let mut out = vec![0f32; w * h];
            plane.filter(&src, &mut out, &mut work, |_, _| {});
            assert!(out.iter().zip(&src).all(|(a, b)| (a - b).abs() < 2e-6), "{w}x{h} there and back");
            // one sample to the right and one down, as a product of the spectra
            let mut shift = vec![0f32; w * h];
            shift[(1 % h) * w + 1 % w] = 1.0;
            let by = plane.spectrum(&shift);
            plane.filter(&src, &mut out, &mut work, |x, column| {
                for (v, k) in column.iter_mut().zip(plane.column(&by, x)) {
                    *v = C32::new(v.re * k.re - v.im * k.im, v.re * k.im + v.im * k.re);
                }
            });
            for (i, v) in out.iter().enumerate() {
                let (x, y) = ((i % w + w - 1) % w, (i / w + h - 1) % h);
                assert!((v - src[y * w + x]).abs() < 2e-6, "{w}x{h} moved, {i}");
            }
        }
    }

    #[test]
    fn a_plane_of_few_rows_is_filtered_as_the_whole_one() {
        for (w, h) in [(9usize, 7usize), (34, 21), (300, 130)] {
            let (at, to) = ([h - 2, h - 1, 0, 1, 2], [h / 2, h - 1, 0, 3]);
            let src: Vec<f32> = (0..w * at.len()).map(|i| ((i * 7919) % 101) as f32 / 101.0).collect();
            let mut whole = vec![0f32; w * h];
            for (row, y) in src.chunks_exact(w).zip(at) {
                whole[y * w..][..w].copy_from_slice(row);
            }
            let plane = RealPlane::new(w, h);
            let by = plane.spectrum(&whole);
            assert_eq!(&plane.spectrum_of_rows(&src, &at)[..], &by[..], "{w}x{h}");
            let square = |x: usize, column: &mut [C32]| {
                for (v, k) in column.iter_mut().zip(plane.column(&by, x)) {
                    *v = C32::new(v.re * k.re - v.im * k.im, v.re * k.im + v.im * k.re);
                }
            };
            let (mut out, mut few) = (vec![0f32; w * h], vec![0f32; w * to.len()]);
            plane.filter(&whole, &mut out, &mut plane.work(), square);
            plane.filter_rows(&src, &at, &mut few, &to, square);
            for (row, y) in few.chunks_exact(w).zip(to) {
                assert_eq!(row, &out[y * w..][..w], "{w}x{h} row {y}");
            }
        }
    }

    #[test]
    fn the_radix_passes_do_what_the_library_does() {
        for n in [1usize, 2, 7, 12, 45, 128] {
            let mut line = AlignedBuf::zeroed(n / 2 + 1);
            let src: Vec<f32> = (0..n).map(|i| ((i * 37) % 11) as f32 - 3.0).collect();
            reals(&mut line)[..n].copy_from_slice(&src);
            Line::Own(Box::new(PocketC::new(n)), n, Kind::Real).run(&mut line);
            for (k, v) in line.iter().enumerate() {
                let turn = |i: usize| -std::f64::consts::TAU * (i * k) as f64 / n as f64;
                let re: f64 = src.iter().enumerate().map(|(i, s)| f64::from(*s) * turn(i).cos()).sum();
                let im: f64 = src.iter().enumerate().map(|(i, s)| f64::from(*s) * turn(i).sin()).sum();
                assert!((f64::from(v.re) - re).abs() < 1e-3 && (f64::from(v.im) - im).abs() < 1e-3, "{n} {k}");
            }
            Line::Own(Box::new(PocketC::new(n)), n, Kind::RealBack).run(&mut line);
            assert!(reals(&mut line).iter().zip(&src).all(|(a, b)| (a / n as f32 - b).abs() < 1e-4), "{n}");
        }
    }

    /// A plane is the double sum of its samples, there and back, on one core as on all of them.
    #[test]
    fn a_complex_plane_follows_the_plain_sums() {
        for (h, w) in [(1usize, 9usize), (7, 1), (6, 10), (19, 34)] {
            let input: Vec<C32> = (0..h * w).map(|i| C32::new(((i * 37) % 11) as f32 - 4.0, (i % 3) as f32)).collect();
            let mut buf = input.clone();
            plane(&mut buf, h, w, Dir::Forward);
            for (v, u) in [(0, 0), (h / 2, w / 3), (h - 1, w - 1)] {
                let (mut re, mut im) = (0f64, 0f64);
                for (i, c) in input.iter().enumerate() {
                    let turn = -std::f64::consts::TAU * ((i / w * v) as f64 / h as f64 + (i % w * u) as f64 / w as f64);
                    re += f64::from(c.re) * turn.cos() - f64::from(c.im) * turn.sin();
                    im += f64::from(c.re) * turn.sin() + f64::from(c.im) * turn.cos();
                }
                let got = buf[v * w + u];
                assert!((f64::from(got.re) - re).abs() < 2e-3 && (f64::from(got.im) - im).abs() < 2e-3, "{h}x{w} {v} {u}");
            }
            plane(&mut buf, h, w, Dir::Backward);
            let n = (h * w) as f32;
            assert!(buf.iter().zip(&input).all(|(a, b)| (a.re / n - b.re).abs() < 1e-5 && (a.im / n - b.im).abs() < 1e-5), "{h}x{w}");
        }
    }
}
