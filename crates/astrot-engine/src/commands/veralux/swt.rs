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
// This file reproduces the stationary wavelet transform of PyWavelets 1.8.0
// (hosted at https://github.com/PyWavelets/pywt), which is licensed under the
// MIT License. Original copyright (C) 2006-2012 Filip Wasilewski and
// (C) 2012-2025 The PyWavelets Developers.
// -----------------------------------------------------------------------------

//! `pywt.swt2` and `pywt.iswt2` with the Daubechies 2 wavelet, as PyWavelets computes them: the
//! periodized convolutions of its C core (`downsampling_convolution_periodization`,
//! `upsampling_convolution_valid_sf_periodization`) with their order of summation, the levels
//! of `swtn`, and the averaged odd / even inverse transforms of `iswtn`.

/// The Daubechies 2 filters of PyWavelets (`Wavelet('db2')`).
const DB2_DEC_LO: [f64; 4] = [-0.12940952255126037, 0.2241438680420134, 0.8365163037378079, 0.48296291314453416];
const DB2_DEC_HI: [f64; 4] = [-0.48296291314453416, 0.8365163037378079, -0.2241438680420134, -0.12940952255126037];
const DB2_REC_LO: [f64; 4] = [0.48296291314453416, 0.8365163037378079, 0.2241438680420134, -0.12940952255126037];
const DB2_REC_HI: [f64; 4] = [-0.12940952255126037, -0.2241438680420134, 0.8365163037378079, -0.48296291314453416];

/// `swt_buffer` arithmetic of one sample type.
pub(crate) trait Sample: Copy + std::ops::Add<Output = Self> + std::ops::Mul<Output = Self> + Default + Send + Sync {}

impl Sample for f32 {}

impl Sample for f64 {}

/// `downsampling_convolution_periodization` with a step of one: `tap(o, j, k)` for every product of
/// the tap `j` and the sample `k` that the output `o` adds up, in the order of its sum. `f` is the
/// length of the filter upsampled for the level, `fstep` the spacing of its taps.
fn down_taps<F: FnMut(usize, usize, usize)>(n: usize, f: usize, fstep: usize, mut tap: F) {
    let below = |a: usize, b: usize| a.wrapping_sub(b);
    let (mut i, mut o) = (f / 2, 0usize);
    while i < f && i < n {
        let mut j = 0;
        while j <= i {
            tap(o, j, i - j);
            j += fstep;
        }
        let k_start = if fstep > 1 { j - (i + 1) } else { 0 };
        while j < f {
            let mut k = k_start;
            while k < n && j < f {
                tap(o, j, n - 1 - k);
                k += fstep;
                j += fstep;
            }
        }
        i += 1;
        o += 1;
    }
    while i < n {
        let mut j = 0;
        while j < f {
            tap(o, j, i - j);
            j += fstep;
        }
        i += 1;
        o += 1;
    }
    let wrap = |tap: &mut F, o: usize, i: usize, j: &mut usize| {
        while below(i, *j) >= n {
            let mut k = 0;
            while k < n && below(i, *j) >= n {
                tap(o, i - n - *j, k);
                k += 1;
                *j += 1;
            }
        }
    };
    while i < f && i < n + f / 2 {
        let mut j = 0usize;
        wrap(&mut tap, o, i, &mut j);
        if fstep > 1 {
            j += (fstep - j % fstep) % fstep;
        }
        while j <= i {
            tap(o, j, i - j);
            j += fstep;
        }
        let k_start = if fstep > 1 { j - (i + 1) } else { 0 };
        while j < f {
            let mut k = k_start;
            while k < n && j < f {
                tap(o, j, n - 1 - k);
                k += fstep;
                j += fstep;
            }
        }
        i += 1;
        o += 1;
    }
    while i < n + f / 2 {
        let mut j = 0usize;
        wrap(&mut tap, o, i, &mut j);
        if fstep > 1 {
            j += (fstep - j % fstep) % fstep;
        }
        while j < f {
            tap(o, j, i - j);
            j += fstep;
        }
        i += 1;
        o += 1;
    }
}

/// `upsampling_convolution_valid_sf_periodization` of `n` samples: `tap(o, j, k)` for every product
/// of the tap `j` and the sample `k` that the output `o` (one of `2 n`) receives, in their order.
fn up_taps<F: FnMut(usize, usize, usize)>(n: usize, mut tap: F) {
    let f = DB2_REC_LO.len();
    let start = f / 4;
    let mut i = start;
    let end = n + start - if (f / 2) % 2 == 1 { 0 } else { 1 };
    let mut o = 0usize;
    let half = f / 2;
    let below = |a: usize, b: usize| a.wrapping_sub(b);
    if half % 2 == 0 {
        let mut j = 0usize;
        while start >= 1 && j < start {
            let mut k = 0;
            while k < n && j < start {
                tap(2 * n - 1, 2 * (start - 1 - j), k);
                tap(0, 2 * (start - 1 - j) + 1, k);
                k += 1;
                j += 1;
            }
        }
        while j < n + start && j < half {
            tap(2 * n - 1, 2 * j, n + start - 1 - j);
            tap(0, 2 * j + 1, n + start - 1 - j);
            j += 1;
        }
        while j < half {
            let mut k = 0;
            while k < n && j < half {
                tap(2 * n - 1, 2 * j, n - 1 - k);
                tap(0, 2 * j + 1, n - 1 - k);
                k += 1;
                j += 1;
            }
        }
        o += 1;
    }
    while i < half && i < n {
        let mut j = 0usize;
        while j <= i {
            tap(o, 2 * j, i - j);
            tap(o + 1, 2 * j + 1, i - j);
            j += 1;
        }
        while j < half {
            let mut k = 0;
            while k < n && j < half {
                tap(o, 2 * j, n - 1 - k);
                tap(o + 1, 2 * j + 1, n - 1 - k);
                k += 1;
                j += 1;
            }
        }
        i += 1;
        o += 2;
    }
    while i < n {
        for j in 0..half {
            tap(o, 2 * j, i - j);
            tap(o + 1, 2 * j + 1, i - j);
        }
        i += 1;
        o += 2;
    }
    let wrap = |tap: &mut F, o: usize, i: usize, j: &mut usize| {
        while below(i, *j) >= n {
            let mut k = 0;
            while k < n && below(i, *j) >= n {
                tap(o, 2 * (i - n - *j), k);
                tap(o + 1, 2 * (i - n - *j) + 1, k);
                k += 1;
                *j += 1;
            }
        }
    };
    while i < half && i < end {
        let mut j = 0usize;
        wrap(&mut tap, o, i, &mut j);
        while j <= i && j < half {
            tap(o, 2 * j, i - j);
            tap(o + 1, 2 * j + 1, i - j);
            j += 1;
        }
        while j < half {
            let mut k = 0;
            while k < n && j < half {
                tap(o, 2 * j, n - 1 - k);
                tap(o + 1, 2 * j + 1, n - 1 - k);
                k += 1;
                j += 1;
            }
        }
        i += 1;
        o += 2;
    }
    while i < end {
        let mut j = 0usize;
        wrap(&mut tap, o, i, &mut j);
        while j <= i && j < half {
            tap(o, 2 * j, i - j);
            tap(o + 1, 2 * j + 1, i - j);
            j += 1;
        }
        i += 1;
        o += 2;
    }
}

/// The taps of every output of `runs`, in the order of its sum.
fn table(outputs: usize, runs: impl FnOnce(&mut dyn FnMut(usize, usize, usize))) -> Vec<Vec<(usize, usize)>> {
    let mut of = vec![Vec::new(); outputs];
    runs(&mut |o, j, k| of[o].push((j, k)));
    of
}

/// A row-major `h x w` array.
#[derive(Clone)]
pub(crate) struct Plane<T> {
    pub w: usize,
    pub h: usize,
    pub v: Vec<T>,
}

/// One level of `swtn` along one axis: the approximation and the detail of every line.
fn swt_axis<T: Sample>(x: &Plane<T>, lo: &[T], hi: &[T], level: usize, axis: usize) -> (Plane<T>, Plane<T>) {
    let fstep = 1usize << (level - 1);
    let f = lo.len() << (level - 1);
    let n = if axis == 1 { x.w } else { x.h };
    let taps = table(n, |tap| down_taps(n, f, fstep, tap));
    // the taps between those of the filter are zero
    let of = |filt: &[T], j: usize| if j.is_multiple_of(fstep) { filt[j / fstep] } else { T::default() };
    // the outputs whose taps all lie inside the line
    let inside = if n > f { f / 2..n - f / 2 } else { 0..0 };
    let make = |filt: &[T]| {
        let mut v = vec![T::default(); x.v.len()];
        crate::parx::chunks_mut_enum(&mut v, x.w.max(1), |r, row| {
            if axis == 0 {
                for &(j, k) in &taps[r] {
                    let tap = of(filt, j);
                    row.iter_mut().zip(&x.v[k * x.w..(k + 1) * x.w]).for_each(|(s, v)| *s = *s + tap * *v);
                }
                return;
            }
            let line = &x.v[r * x.w..(r + 1) * x.w];
            for (o, s) in row.iter_mut().enumerate().filter(|(o, _)| !inside.contains(o)) {
                taps[o].iter().for_each(|&(j, k)| *s = *s + of(filt, j) * line[k]);
            }
            if inside.is_empty() {
                return;
            }
            for (tap, j) in filt.iter().zip((0..f).step_by(fstep)) {
                row[inside.clone()].iter_mut().zip(&line[inside.start + f / 2 - j..]).for_each(|(s, v)| *s = *s + *tap * *v);
            }
        });
        Plane { w: x.w, h: x.h, v }
    };
    rayon::join(|| make(lo), || make(hi))
}

/// The four sub-bands of one level of `swt2`: `aa`, then the details `da`, `ad`, `dd`.
pub(crate) struct Level<A, D> {
    pub aa: Plane<A>,
    pub da: Plane<D>,
    pub ad: Plane<D>,
    pub dd: Plane<D>,
}

/// `pywt.swt2(data, 'db2', level=levels)` of single precision data, the coarsest level first.
pub(crate) fn swt2(data: &Plane<f32>, levels: usize) -> Vec<Level<f32, f32>> {
    let lo: Vec<f32> = DB2_DEC_LO.iter().map(|v| *v as f32).collect();
    let hi: Vec<f32> = DB2_DEC_HI.iter().map(|v| *v as f32).collect();
    let mut out = Vec::with_capacity(levels);
    for lvl in 0..levels {
        let cur = out.last().map_or(data, |l: &Level<f32, f32>| &l.aa);
        let (a, d) = swt_axis(cur, &lo, &hi, lvl + 1, 0);
        let (aa, ad) = swt_axis(&a, &lo, &hi, lvl + 1, 1);
        let (da, dd) = swt_axis(&d, &lo, &hi, lvl + 1, 1);
        out.push(Level { aa, da, ad, dd });
    }
    out.reverse();
    out
}

/// The strided sub-array `[r0::rs, c0::cs]` of a plane.
fn take(p: &Plane<f64>, r0: usize, rs: usize, c0: usize, cs: usize) -> Plane<f64> {
    let (h, w) = ((r0..p.h).step_by(rs).len(), (c0..p.w).step_by(cs).len());
    let mut v = vec![0f64; h * w];
    crate::parx::chunks_mut_enum(&mut v, w.max(1), |r, row| {
        let from = &p.v[(r0 + r * rs) * p.w..(r0 + r * rs + 1) * p.w];
        row.iter_mut().zip(from[c0..].iter().step_by(cs)).for_each(|(v, x)| *v = *x);
    });
    Plane { w, h, v }
}

/// One axis of `idwtn` (periodization): every output line starts at zero and receives the
/// approximation, then the detail.
fn idwt_axis(a: &Plane<f64>, d: &Plane<f64>, axis: usize) -> Plane<f64> {
    let (w, h) = if axis == 1 { (2 * a.w, a.h) } else { (a.w, 2 * a.h) };
    let mut v = vec![0f64; w * h];
    if axis == 1 {
        crate::parx::chunks_mut_enum(&mut v, w.max(1), |r, row| {
            for (p, filt) in [(a, &DB2_REC_LO), (d, &DB2_REC_HI)] {
                let line = &p.v[r * p.w..(r + 1) * p.w];
                up_taps(p.w, |o, j, k| row[o] += filt[j] * line[k]);
            }
        });
    } else {
        let taps = table(h, |tap| up_taps(a.h, tap));
        crate::parx::chunks_mut_enum(&mut v, w.max(1), |r, row| {
            for (p, filt) in [(a, &DB2_REC_LO), (d, &DB2_REC_HI)] {
                for &(j, k) in &taps[r] {
                    row.iter_mut().zip(&p.v[k * w..(k + 1) * w]).for_each(|(s, v)| *s += filt[j] * *v);
                }
            }
        });
    }
    Plane { w, h, v }
}

/// `np.roll(x, 1, axis)`.
fn roll(p: &Plane<f64>, axis: usize) -> Plane<f64> {
    let mut v = vec![0f64; p.v.len()];
    if p.w > 0 && p.h > 0 {
        crate::parx::chunks_mut_enum(&mut v, p.w, |nr, out_row| {
            let sr = if axis == 0 { (nr + p.h - 1) % p.h } else { nr };
            let srow = &p.v[sr * p.w..(sr + 1) * p.w];
            if axis == 0 {
                out_row.copy_from_slice(srow);
            } else {
                out_row[0] = srow[p.w - 1];
                out_row[1..].copy_from_slice(&srow[..p.w - 1]);
            }
        });
    }
    Plane { w: p.w, h: p.h, v }
}

/// `pywt.iswt2` of the coarsest approximation (single precision) and the thresholded details
/// (double precision, the coarsest level first): the reconstruction runs in double precision. Each
/// level of the details is asked for when its turn comes, so only one is in memory.
pub(crate) fn iswt2(approx: &Plane<f32>, details: impl ExactSizeIterator<Item = [Plane<f64>; 3]>) -> Plane<f64> {
    use rayon::prelude::*;
    let mut output = Plane { w: approx.w, h: approx.h, v: crate::parx::map_collect(&approx.v, |v| f64::from(*v)) };
    let n = details.len();
    for (j, det) in details.enumerate() {
        let step = 1usize << (n - j - 1);
        let (sh0, sh1) = (det[0].h, det[0].w);
        // Each (f0, f1) pair reads and writes strictly disjoint residue classes (r % step == f0,
        // c % step == f1), so all subgrids are independent.
        let tasks: Vec<(usize, usize)> = (0..step).flat_map(|f0| (0..step).map(move |f1| (f0, f1))).collect();
        let subgrids: Vec<(usize, Vec<f64>)> = tasks
            .into_par_iter()
            .map(|(f0, f1)| {
                let (rows, cols) = ((f0..sh0).step_by(step).len(), (f1..sh1).step_by(step).len());
                let mut acc = vec![0.0f64; rows * cols];
                for (o0, o1) in [(0usize, 0usize), (0, 1), (1, 0), (1, 1)] {
                    let (r0, c0) = (f0 + o0 * step, f1 + o1 * step);
                    let sub = |p: &Plane<f64>| take(p, r0, 2 * step, c0, 2 * step);
                    let (da, ad, dd, aa) = (sub(&det[0]), sub(&det[1]), sub(&det[2]), sub(&output));
                    let a = idwt_axis(&aa, &ad, 1);
                    let d = idwt_axis(&da, &dd, 1);
                    let mut x = idwt_axis(&a, &d, 0);
                    if o0 == 1 {
                        x = roll(&x, 0);
                    }
                    if o1 == 1 {
                        x = roll(&x, 1);
                    }
                    crate::parx::chunks_mut_enum(&mut acc, cols.max(1), |r, row| {
                        row.iter_mut().zip(&x.v[r * x.w..]).for_each(|(sum, v)| *sum += *v);
                    });
                }
                crate::parx::each_mut(&mut acc, |v| *v /= 4.0);
                (cols, acc)
            })
            .collect();
        crate::parx::chunks_mut_enum(&mut output.v, sh1.max(1), |r, row| {
            for (f1, (cols, acc)) in subgrids[r % step * step..][..step].iter().enumerate() {
                let from = &acc[r / step * cols..][..*cols];
                row[f1.min(sh1)..].iter_mut().step_by(step).zip(from).for_each(|(v, x)| *v = *x);
            }
        });
    }
    output
}
