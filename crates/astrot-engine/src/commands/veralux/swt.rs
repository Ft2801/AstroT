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

/// `downsampling_convolution_periodization` with a step of one; `fstep` is the spacing of the
/// taps of the filter upsampled for the level.
fn down_periodization<T: Sample>(inp: &[T], filt: &[T], fstep: usize, out: &mut [T]) {
    let (n, f) = (inp.len(), filt.len());
    let padding = 0usize;
    let below = |a: usize, b: usize| a.wrapping_sub(b);
    let (mut i, mut o) = (f / 2, 0usize);
    while i < f && i < n {
        let mut s = T::default();
        let mut j = 0;
        while j <= i {
            s = s + filt[j] * inp[i - j];
            j += fstep;
        }
        let k_start = if fstep > 1 { j - (i + 1) } else { 0 };
        while j < f {
            let mut k = k_start;
            while k < padding && j < f {
                s = s + filt[j] * inp[n - 1];
                k += fstep;
                j += fstep;
            }
            k = k_start;
            while k < n && j < f {
                s = s + filt[j] * inp[n - 1 - k];
                k += fstep;
                j += fstep;
            }
        }
        out[o] = s;
        i += 1;
        o += 1;
    }
    while i < n {
        let mut s = T::default();
        let mut j = 0;
        while j < f {
            s = s + inp[i - j] * filt[j];
            j += fstep;
        }
        out[o] = s;
        i += 1;
        o += 1;
    }
    let wrap = |s: &mut T, i: usize, j: &mut usize| {
        while below(i, *j) >= n {
            let mut k = 0;
            while k < padding && below(i, *j) >= n {
                *s = *s + filt[i - n - *j] * inp[n - 1];
                k += 1;
                *j += 1;
            }
            k = 0;
            while k < n && below(i, *j) >= n {
                *s = *s + filt[i - n - *j] * inp[k];
                k += 1;
                *j += 1;
            }
        }
    };
    while i < f && i < n + f / 2 {
        let mut s = T::default();
        let mut j = 0usize;
        wrap(&mut s, i, &mut j);
        if fstep > 1 {
            j += (fstep - j % fstep) % fstep;
        }
        while j <= i {
            s = s + filt[j] * inp[i - j];
            j += fstep;
        }
        let k_start = if fstep > 1 { j - (i + 1) } else { 0 };
        while j < f {
            let mut k = k_start;
            while k < padding && j < f {
                s = s + filt[j] * inp[n - 1];
                k += fstep;
                j += fstep;
            }
            k = k_start;
            while k < n && j < f {
                s = s + filt[j] * inp[n - 1 - k];
                k += fstep;
                j += fstep;
            }
        }
        out[o] = s;
        i += 1;
        o += 1;
    }
    while i < n + f / 2 {
        let mut s = T::default();
        let mut j = 0usize;
        wrap(&mut s, i, &mut j);
        if fstep > 1 {
            j += (fstep - j % fstep) % fstep;
        }
        while j < f {
            s = s + filt[j] * inp[i - j];
            j += fstep;
        }
        out[o] = s;
        i += 1;
        o += 1;
    }
}

/// `upsampling_convolution_valid_sf_periodization`: adds the reconstruction of `inp` with
/// `filt` into `out` (twice as long).
fn up_periodization(inp: &[f64], filt: &[f64; 4], out: &mut [f64]) {
    let (n, f) = (inp.len(), filt.len());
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
                out[2 * n - 1] += filt[2 * (start - 1 - j)] * inp[k];
                out[0] += filt[2 * (start - 1 - j) + 1] * inp[k];
                k += 1;
                j += 1;
            }
        }
        while j < n + start && j < half {
            out[2 * n - 1] += filt[2 * j] * inp[n + start - 1 - j];
            out[0] += filt[2 * j + 1] * inp[n + start - 1 - j];
            j += 1;
        }
        while j < half {
            let mut k = 0;
            while k < n && j < half {
                out[2 * n - 1] += filt[2 * j] * inp[n - 1 - k];
                out[0] += filt[2 * j + 1] * inp[n - 1 - k];
                k += 1;
                j += 1;
            }
        }
        o += 1;
    }
    while i < half && i < n {
        let mut j = 0usize;
        while j <= i {
            out[o] += filt[2 * j] * inp[i - j];
            out[o + 1] += filt[2 * j + 1] * inp[i - j];
            j += 1;
        }
        while j < half {
            let mut k = 0;
            while k < n && j < half {
                out[o] += filt[2 * j] * inp[n - 1 - k];
                out[o + 1] += filt[2 * j + 1] * inp[n - 1 - k];
                k += 1;
                j += 1;
            }
        }
        i += 1;
        o += 2;
    }
    while i < n {
        for j in 0..half {
            out[o] += filt[2 * j] * inp[i - j];
            out[o + 1] += filt[2 * j + 1] * inp[i - j];
        }
        i += 1;
        o += 2;
    }
    let wrap = |out: &mut [f64], o: usize, i: usize, j: &mut usize| {
        while below(i, *j) >= n {
            let mut k = 0;
            while k < n && below(i, *j) >= n {
                out[o] += filt[2 * (i - n - *j)] * inp[k];
                out[o + 1] += filt[2 * (i - n - *j) + 1] * inp[k];
                k += 1;
                *j += 1;
            }
        }
    };
    while i < half && i < end {
        let mut j = 0usize;
        wrap(out, o, i, &mut j);
        while j <= i && j < half {
            out[o] += filt[2 * j] * inp[i - j];
            out[o + 1] += filt[2 * j + 1] * inp[i - j];
            j += 1;
        }
        while j < half {
            let mut k = 0;
            while k < n && j < half {
                out[o] += filt[2 * j] * inp[n - 1 - k];
                out[o + 1] += filt[2 * j + 1] * inp[n - 1 - k];
                k += 1;
                j += 1;
            }
        }
        i += 1;
        o += 2;
    }
    while i < end {
        let mut j = 0usize;
        wrap(out, o, i, &mut j);
        while j <= i && j < half {
            out[o] += filt[2 * j] * inp[i - j];
            out[o + 1] += filt[2 * j + 1] * inp[i - j];
            j += 1;
        }
        i += 1;
        o += 2;
    }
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
    use rayon::prelude::*;
    let fstep = 1usize << (level - 1);
    let up = |filt: &[T]| {
        let mut e = vec![T::default(); filt.len() << (level - 1)];
        for (i, v) in filt.iter().enumerate() {
            e[i * fstep] = *v;
        }
        e
    };
    let (elo, ehi) = (up(lo), up(hi));
    let (lines, len) = if axis == 1 { (x.h, x.w) } else { (x.w, x.h) };
    let results: Vec<(Vec<T>, Vec<T>)> = (0..lines)
        .into_par_iter()
        .map(|l| {
            crate::parx::simd(|| {
                let line: Vec<T> =
                    if axis == 1 { x.v[l * x.w..(l + 1) * x.w].to_vec() } else { (0..x.h).map(|r| x.v[r * x.w + l]).collect() };
                let mut a = vec![T::default(); len];
                let mut d = vec![T::default(); len];
                down_periodization(&line, &elo, fstep, &mut a);
                down_periodization(&line, &ehi, fstep, &mut d);
                (a, d)
            })
        })
        .collect();
    let mut a = Plane { w: x.w, h: x.h, v: vec![T::default(); x.v.len()] };
    let mut d = a.clone();
    for (l, (la, ld)) in results.into_iter().enumerate() {
        for (k, (va, vd)) in la.into_iter().zip(ld).enumerate() {
            let idx = if axis == 1 { l * x.w + k } else { k * x.w + l };
            a.v[idx] = va;
            d.v[idx] = vd;
        }
    }
    (a, d)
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
    let mut cur = data.clone();
    for lvl in 0..levels {
        let (a, d) = swt_axis(&cur, &lo, &hi, lvl + 1, 0);
        let (aa, ad) = swt_axis(&a, &lo, &hi, lvl + 1, 1);
        let (da, dd) = swt_axis(&d, &lo, &hi, lvl + 1, 1);
        cur = aa.clone();
        out.push(Level { aa, da, ad, dd });
    }
    out.reverse();
    out
}

/// The strided sub-array `[r0::rs, c0::cs]` of a plane.
fn take(p: &Plane<f64>, r0: usize, rs: usize, c0: usize, cs: usize) -> Plane<f64> {
    let rows: Vec<usize> = (r0..p.h).step_by(rs).collect();
    let cols: Vec<usize> = (c0..p.w).step_by(cs).collect();
    let mut v = Vec::with_capacity(rows.len() * cols.len());
    for r in &rows {
        for c in &cols {
            v.push(p.v[r * p.w + c]);
        }
    }
    Plane { w: cols.len(), h: rows.len(), v }
}

/// One axis of `idwtn` (periodization): every output line starts at zero and receives the
/// approximation, then the detail.
fn idwt_axis(a: &Plane<f64>, d: &Plane<f64>, axis: usize) -> Plane<f64> {
    use rayon::prelude::*;
    let (lines, len) = if axis == 1 { (a.h, a.w) } else { (a.w, a.h) };
    let line = |p: &Plane<f64>, l: usize| -> Vec<f64> {
        if axis == 1 { p.v[l * p.w..(l + 1) * p.w].to_vec() } else { (0..p.h).map(|r| p.v[r * p.w + l]).collect() }
    };
    let rows: Vec<Vec<f64>> = (0..lines)
        .into_par_iter()
        .map(|l| {
            crate::parx::simd(|| {
                let mut out = vec![0f64; 2 * len];
                up_periodization(&line(a, l), &DB2_REC_LO, &mut out);
                up_periodization(&line(d, l), &DB2_REC_HI, &mut out);
                out
            })
        })
        .collect();
    if axis == 1 {
        Plane { w: 2 * len, h: lines, v: rows.concat() }
    } else {
        let mut v = vec![0f64; lines * 2 * len];
        for (c, col) in rows.iter().enumerate() {
            for (r, x) in col.iter().enumerate() {
                v[r * lines + c] = *x;
            }
        }
        Plane { w: lines, h: 2 * len, v }
    }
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
/// (double precision, the coarsest level first): the reconstruction runs in double precision.
pub(crate) fn iswt2(approx: &Plane<f32>, details: &[[Plane<f64>; 3]]) -> Plane<f64> {
    use rayon::prelude::*;
    let mut output = Plane { w: approx.w, h: approx.h, v: crate::parx::map_collect(&approx.v, |v| f64::from(*v)) };
    let n = details.len();
    for (j, det) in details.iter().enumerate() {
        let step = 1usize << (n - j - 1);
        let (sh0, sh1) = (det[0].h, det[0].w);
        // Each (f0, f1) pair reads and writes strictly disjoint residue classes (r % step == f0,
        // c % step == f1), so a single snapshot per level suffices and all subgrids are independent.
        let approx_snapshot = output.clone();
        let tasks: Vec<(usize, usize)> = (0..step).flat_map(|f0| (0..step).map(move |f1| (f0, f1))).collect();
        let subgrids: Vec<(Vec<usize>, Vec<usize>, Vec<f64>)> = tasks
            .into_par_iter()
            .map(|(f0, f1)| {
                let rows: Vec<usize> = (f0..sh0).step_by(step).collect();
                let cols: Vec<usize> = (f1..sh1).step_by(step).collect();
                let mut acc = vec![0.0f64; rows.len() * cols.len()];
                for (o0, o1) in [(0usize, 0usize), (0, 1), (1, 0), (1, 1)] {
                    let (r0, c0) = (f0 + o0 * step, f1 + o1 * step);
                    let sub = |p: &Plane<f64>| take(p, r0, 2 * step, c0, 2 * step);
                    let (da, ad, dd, aa) = (sub(&det[0]), sub(&det[1]), sub(&det[2]), sub(&approx_snapshot));
                    let a = idwt_axis(&aa, &ad, 1);
                    let d = idwt_axis(&da, &dd, 1);
                    let mut x = idwt_axis(&a, &d, 0);
                    if o0 == 1 {
                        x = roll(&x, 0);
                    }
                    if o1 == 1 {
                        x = roll(&x, 1);
                    }
                    for (ri, dst_row) in acc.chunks_exact_mut(cols.len()).enumerate() {
                        let src_row = &x.v[ri * x.w..ri * x.w + cols.len()];
                        for (dst, &sv) in dst_row.iter_mut().zip(src_row) {
                            *dst += sv;
                        }
                    }
                }
                for v in &mut acc {
                    *v /= 4.0;
                }
                (rows, cols, acc)
            })
            .collect();
        for (rows, cols, acc) in subgrids {
            for (ri, &r) in rows.iter().enumerate() {
                let srow = &acc[ri * cols.len()..(ri + 1) * cols.len()];
                for (ci, &c) in cols.iter().enumerate() {
                    output.v[r * sh1 + c] = srow[ci];
                }
            }
        }
    }
    output
}
