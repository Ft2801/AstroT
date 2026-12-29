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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The convolution primitive and the classical denoisers of the Convolution / Deconvolution tool:
//! the FFT convolution with reflect padding that `convo` uses, and `classical_denoise` (TV Chambolle, non-local means, bilateral, Gaussian, median and wavelet
//! shrinkage, optionally on the L* channel alone).

use astrot_core::{Error, Result};
use astrot_ops::fft::{Complex, fft2, ifft2};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

// ------------------------------------------------------------------ parallel helpers

/// The index of a sample reflected without repeating the edge (`numpy` mode `reflect`).
fn reflect(i: isize, n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let n = n as isize;
    let period = 2 * (n - 1);
    let mut k = i.rem_euclid(period);
    if k >= n {
        k = period - k;
    }
    k as usize
}

// ------------------------------------------------------------------ convolution

/// `fftconvolve` of a plane with a kernel after a reflect padding of half the kernel, as
/// `_convolve_color` does, in tiles so a large frame stays within memory.
/// A convolved tile: its origin, its size and its samples.
type Tile = (usize, usize, usize, usize, Vec<f32>);

pub(super) fn convolve_reflect(plane: &[f32], w: usize, h: usize, kernel: &[f32], ks: usize) -> Vec<f32> {
    // `_convolve_image`: `np.pad(mode="reflect")` of half the kernel, the `same` convolution of
    // the padded plane, the window of the frame
    let pad = ks / 2;
    let (pw, ph) = (w + 2 * pad, h + 2 * pad);
    let mut padded = vec![0.0f32; pw * ph];
    crate::parx::chunks_mut_enum(&mut padded[..], pw, |y, row| {
        let sy = reflect(y as isize - pad as isize, h);
        for (x, v) in row.iter_mut().enumerate() {
            *v = plane[sy * w + reflect(x as isize - pad as isize, w)];
        }
    });
    if let Some(conv) = astrot_ops::pocketfft::scipy_fftconvolve_same(&padded, pw, ph, kernel, ks, ks) {
        let mut out = vec![0.0f32; w * h];
        crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
            row.copy_from_slice(&conv[(y + pad) * pw + pad..(y + pad) * pw + pad + w]);
        });
        return out;
    }
    convolve_reflect_tiled(plane, w, h, kernel, ks)
}

/// The tiled double precision convolution, for the frames whose transform lengths the exact
/// path does not cover (past 10000 samples).
fn convolve_reflect_tiled(plane: &[f32], w: usize, h: usize, kernel: &[f32], ks: usize) -> Vec<f32> {
    let pad = ks / 2;
    let tile = 256usize.max(2 * pad);
    let size = (tile + 2 * pad).next_power_of_two().max(16);
    // The transform of the kernel, laid at the origin of the padded tile.
    let mut kfft = vec![Complex::default(); size * size];
    for ky in 0..ks {
        for kx in 0..ks {
            kfft[ky * size + kx] = Complex::new(f64::from(kernel[ky * ks + kx]), 0.0);
        }
    }
    fft2(&mut kfft, size, size);
    let tiles: Vec<(usize, usize)> =
        (0..h.div_ceil(tile)).flat_map(|ty| (0..w.div_ceil(tile)).map(move |tx| (tx * tile, ty * tile))).collect();
    let threads = astrot_core::host::cores().min(tiles.len().max(1));
    let per = tiles.len().div_ceil(threads).max(1);
    let mut pieces: Vec<Vec<Tile>> = Vec::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = tiles
            .chunks(per)
            .map(|group| {
                let kfft = &kfft;
                s.spawn(move || {
                    let mut done = Vec::new();
                    let mut buf = vec![Complex::default(); size * size];
                    for &(x0, y0) in group {
                        let (tw, th) = (tile.min(w - x0), tile.min(h - y0));
                        buf.iter_mut().for_each(|c| *c = Complex::default());
                        let (rw, rh) = (tw + 2 * pad, th + 2 * pad);
                        for ry in 0..rh {
                            let sy = reflect(y0 as isize + ry as isize - pad as isize, h);
                            for rx in 0..rw {
                                let sx = reflect(x0 as isize + rx as isize - pad as isize, w);
                                buf[ry * size + rx] = Complex::new(f64::from(plane[sy * w + sx]), 0.0);
                            }
                        }
                        fft2(&mut buf, size, size);
                        crate::parx::each_mut_zip(&mut (buf)[..], &(kfft)[..], |b, k| {
                            *b = Complex::new(b.re * k.re - b.im * k.im, b.re * k.im + b.im * k.re);
                        });
                        ifft2(&mut buf, size, size);
                        let mut out = vec![0.0f32; tw * th];
                        crate::parx::chunks_mut_enum(&mut (out)[..], tw, |y, row_out| {
                            if y >= th {
                                return;
                            }
                            for x in 0..tw {
                                row_out[x] = buf[(y + pad + pad) * size + (x + pad + pad)].re as f32;
                            }
                        });
                        done.push((x0, y0, tw, th, out));
                    }
                    done
                })
            })
            .collect();
        for hdl in handles {
            if let Ok(p) = hdl.join() {
                pieces.push(p);
            }
        }
    });
    let mut result = vec![0.0f32; w * h];
    for (x0, y0, tw, th, out) in pieces.into_iter().flatten() {
        for y in 0..th {
            result[(y0 + y) * w + x0..(y0 + y) * w + x0 + tw].copy_from_slice(&out[y * tw..(y + 1) * tw]);
        }
    }
    result
}

// ------------------------------------------------------------------ the denoisers

/// `skimage.restoration.denoise_tv_chambolle`: Chambolle's projection algorithm on one plane.
fn tv_chambolle(image: &[f32], w: usize, h: usize, weight: f64, max_iter: usize) -> Vec<f32> {
    let n = w * h;
    let eps = 2e-4;
    let weight = weight.max(1e-9);
    // `norm *= tau / weight`: the ratio of the two Python floats, rounded once.
    let scale = (0.25 / weight) as f32;
    let (mut p0, mut p1) = (vec![0.0f32; n], vec![0.0f32; n]);
    let (mut g0, mut g1) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut d = vec![0.0f32; n];
    let mut out = image.to_vec();
    let (mut e_init, mut e_prev) = (0.0f32, 0.0f32);
    let mut norms = vec![0.0f32; n];
    let tau = 0.25f32;
    for i in 0..max_iter.max(1) {
        if i > 0 {
            crate::parx::chunks_mut_enum(&mut d[..n], w, |y, row| {
                for (x, v) in row.iter_mut().enumerate() {
                    let k = y * w + x;
                    let mut s = -(p0[k] + p1[k]);
                    if y > 0 {
                        s += p0[k - w];
                    }
                    if x > 0 {
                        s += p1[k - 1];
                    }
                    *v = s;
                }
            });
            crate::parx::each_mut_enum(&mut out[..n], |k, out_at| {
                (*out_at) = image[k] + d[k];
            });
        }
        // The energy is float32 and NumPy's pairwise sums: it decides when the loop stops.
        let sq: Vec<f32> = crate::parx::map_collect(&d, |v| v * v);
        let mut energy = 0.0 + astrot_cv::fops::pairwise_sum(&sq);
        crate::parx::chunks_mut_enum2(&mut g0, &mut g1, w, |y, row0, row1| {
            for (x, (v0, v1)) in row0.iter_mut().zip(row1).enumerate() {
                let k = y * w + x;
                *v0 = if y + 1 < h { out[k + w] - out[k] } else { 0.0 };
                *v1 = if x + 1 < w { out[k + 1] - out[k] } else { 0.0 };
            }
        });
        crate::parx::each_mut_enum(&mut norms[..n], |k, o| {
            *o = (g0[k] * g0[k] + g1[k] * g1[k]).sqrt();
        });
        let norm_sum = 0.0 + astrot_cv::fops::pairwise_sum(&norms);
        crate::parx::each_mut_enum2(&mut p0, &mut p1, |k, v0, v1| {
            let denom = norms[k] * scale + 1.0;
            *v0 = (*v0 - tau * g0[k]) / denom;
            *v1 = (*v1 - tau * g1[k]) / denom;
        });
        energy += weight as f32 * norm_sum;
        energy /= n as f32;
        if i == 0 {
            e_init = energy;
            e_prev = energy;
        } else if (e_prev - energy).abs() < eps as f32 * e_init {
            break;
        } else {
            e_prev = energy;
        }
    }
    out
}

/// `skimage.restoration.estimate_sigma`: one level of `pywt.dwtn(plane, 'db2')`, the median of
/// the non-zero magnitudes of its diagonal band over `norm.ppf(0.75)`, in float32.
fn estimate_sigma(plane: &[f32], w: usize, h: usize) -> f64 {
    use astrot_cv::pywt;
    let Some(wv) = pywt::wavelet::<f32>("db2") else { return 0.0 };
    let (_, details) = pywt::wavedec2(&pywt::Plane { w, h, data: plane[..w * h].to_vec() }, &wv, 1);
    let finest = details.last().map(|d| &d.dd.data[..]).unwrap_or(&[]);
    let mut mags: Vec<f32> = finest.iter().filter(|v| **v != 0.0).map(|v| v.abs()).collect();
    // A float32 median over the NumPy float64 `norm.ppf(0.75)`: a double.
    f64::from(median32(&mut mags)) / 0.674_489_750_196_081_7
}

/// `skimage.restoration.denoise_nl_means(plane, patch_size, patch_distance, h, fast_mode=True,
/// sigma)` of a float32 plane: `_fast_nl_means_denoising_2d`, in double, the loops in their
/// order, the weights from `_fast_exp`. No shift reads what another one left in the integral
/// image, so the shifts run side by side, a band of rows at a time; every sample then adds up
/// its weights in the order of the shifts.
fn nl_means(image: &[f32], w: usize, h: usize, h_val: f64, patch: usize, dist: usize, sigma: f64) -> Vec<f32> {
    let s = if patch.is_multiple_of(2) { patch + 1 } else { patch };
    let d = dist as i64;
    let offset = s / 2;
    let pad = offset + dist + 1;
    let (nr, nc) = (h + 2 * pad, w + 2 * pad);
    // `np.pad(mode='reflect')`: mirrored about the edge sample, which is not repeated.
    let refl = |i: i64, n: usize| -> usize {
        if n == 1 {
            return 0;
        }
        let period = 2 * (n as i64 - 1);
        let m = i.rem_euclid(period);
        (if m >= n as i64 { period - m } else { m }) as usize
    };
    let mut padded = vec![0f64; nr * nc];
    crate::parx::chunks_mut_enum(&mut padded, nc, |r, row| {
        let sr = refl(r as i64 - pad as i64, h);
        let src_row = &image[sr * w..(sr + 1) * w];
        for (c, slot) in row.iter_mut().enumerate() {
            *slot = f64::from(src_row[refl(c as i64 - pad as i64, w)]);
        }
    });
    // the last shifts of a row look past its end, at samples that count for nothing
    padded.resize(nr * nc + dist + SIDE, 0.0);
    let patches = Patches { offset, nr, nc, far: h_val * h_val * s as f64 * s as f64, noise: sigma * sigma * 2.0 };
    // the rows of the output of one round, and those of the weights it reads
    const BAND: usize = 32;
    let kept = BAND + 2 * dist;
    let mut shifts: Vec<Shifts> = (-d..=d)
        .flat_map(|t_row| (0..=dist).step_by(SIDE).map(move |t_col| (t_row, t_col)))
        .map(|(t_row, t_col)| Shifts {
            t_row,
            t_col,
            count: SIDE.min(dist + 1 - t_col),
            sums: vec![[0.0; SIDE]; patches.ring() * nc],
            summed: 1i64.max(-t_row),
            weights: std::array::from_fn(|_| vec![0; kept * nc]),
            next: (pad - dist) as i64,
        })
        .collect();
    // the samples of a row worked out at a time: their sums stay in the nearest cache
    const TILE: usize = 1024;
    let mut out = vec![0f32; w * h];
    for (round, band) in out.chunks_mut(BAND * w).enumerate() {
        let first = pad + round * BAND;
        // the weights of the row `r` lie at `r - base`
        let base = first - dist;
        crate::parx::each_task(&mut shifts, |shift| {
            if round > 0 {
                shift.weights.iter_mut().for_each(|weights| weights.copy_within(BAND * nc.., 0));
            }
            crate::parx::simd(|| shift.advance(&patches, &padded, base, (first + BAND + dist) as i64));
        });
        crate::parx::chunks_mut_enum(band, w, |r, out_row| {
            let row = (first + r) as i64;
            for (tile, out) in out_row.chunks_mut(TILE).enumerate() {
                let at = pad + tile * TILE;
                let (mut weights, mut result) = ([0f64; TILE], [0f64; TILE]);
                for shift in &shifts {
                    for (k, slots) in shift.weights.iter().enumerate().take(shift.count) {
                        let (t_row, t_col) = (shift.t_row, shift.t_col + k);
                        // adds the weights `slots` from the place `with` on, for the samples from `from` on
                        let mut add = |with: usize, from: usize| {
                            let sums = weights.iter_mut().zip(&mut result).take(out.len());
                            for ((weight, sum), (slot, v)) in sums.zip(slots[with..].iter().zip(&padded[from..])) {
                                let w = f64::from_bits(u64::from(*slot) << 32);
                                *weight += w;
                                *sum += if *slot == 0 { 0.0 } else { w * v };
                            }
                        };
                        let place = |r: i64, col: usize| r as usize * nc + col;
                        let own = (place(row - base as i64, at), place(row + t_row, at + t_col));
                        let shifted = (place(row - t_row - base as i64, at - t_col), place(row - t_row, at - t_col));
                        // which of the two samples of a pair the loop over the rows meets first
                        let (one, two) = if t_row > 0 || (t_row == 0 && t_col > 0) { (shifted, own) } else { (own, shifted) };
                        add(one.0, one.1);
                        add(two.0, two.1);
                    }
                }
                for ((v, sum), weight) in out.iter_mut().zip(&result).zip(&weights) {
                    *v = (sum / weight) as f32;
                }
            }
        });
    }
    out
}

/// What the patches of a run are compared with.
struct Patches {
    /// Half a side.
    offset: usize,
    /// The rows and the columns of the image with its border.
    nr: usize,
    nc: usize,
    /// The distance that divides the weight by e.
    far: f64,
    /// What the noise alone adds to the distance of two samples.
    noise: f64,
}

impl Patches {
    /// The rows of the integral image in use.
    fn ring(&self) -> usize {
        2 * self.offset + 2
    }
}

/// The shifts of the non-local means worked out side by side.
const SIDE: usize = 4;

/// Some shifts of the same rows, their columns one after the other: the last rows of their integral
/// images and the weights of the rows in use, as the high word of the double (0: the patches are too
/// far apart).
struct Shifts {
    t_row: i64,
    /// The first one.
    t_col: usize,
    /// How many of them are to be used.
    count: usize,
    sums: Vec<[f64; SIDE]>,
    /// The next row of the integral images.
    summed: i64,
    weights: [Vec<u32>; SIDE],
    /// The next row of the weights.
    next: i64,
}

impl Shifts {
    /// Works out the weights down to the row before `until`; those of the row `base` are the first.
    #[inline(always)]
    fn advance(&mut self, p: &Patches, padded: &[f64], base: usize, until: i64) {
        let (nc, off, ring) = (p.nc, p.offset as i64, p.ring());
        let row_start = off.max(off - self.t_row);
        let row_end = (p.nr as i64 - off).min(p.nr as i64 - off - self.t_row);
        // the weights of a shift without columns count for half
        let start: [i32; SIDE] = std::array::from_fn(|k| 1_072_632_447 - if self.t_col + k == 0 { 1 << 20 } else { 0 });
        while self.next < until {
            let row = self.next;
            self.next += 1;
            let at = (row as usize - base) * nc;
            let mut slots = self.weights.each_mut().map(|weights| &mut weights[at..at + nc]);
            slots.iter_mut().for_each(|slots| slots.fill(0));
            if row < row_start || row >= row_end {
                continue;
            }
            // `_integral_image_2d`, down to the last row this one needs
            while self.summed <= row + off {
                let r = self.summed as usize;
                self.summed += 1;
                let here = &padded[r * nc..][..nc];
                let there = &padded[(r as i64 + self.t_row) as usize * nc + self.t_col..][..nc + SIDE - 1];
                let (up, now) = rows_of(&mut self.sums, nc, (r - 1) % ring, r % ring);
                let (mut left, mut above) = ([0.0f64; SIDE], [0.0f64; SIDE]);
                let rows = here.iter().zip(there.array_windows::<SIDE>()).zip(up.iter().zip(now));
                for ((a, b), (over, sums)) in rows.skip(1) {
                    for k in 0..SIDE {
                        let t = a - b[k];
                        left[k] = (t * t - p.noise) + over[k] + left[k] - above[k];
                    }
                    above = *over;
                    *sums = left;
                }
            }
            let low = &self.sums[(row + off) as usize % ring * nc..][..nc];
            let high = &self.sums[(row - off) as usize % ring * nc..][..nc];
            // the corners of the patch around each column
            let corners = low.iter().zip(high).zip(low[2 * p.offset..].iter().zip(&high[2 * p.offset..]));
            for (col, ((low_left, high_left), (low_right, high_right))) in corners.enumerate() {
                let mut weight = [0u32; SIDE];
                for k in 0..SIDE {
                    let raw = low_right[k] + high_left[k] - high_right[k] - low_left[k];
                    let distance = (if 0.0 > raw { 0.0 } else { raw }) / p.far;
                    // `_fast_exp` of scikit-image (Schraudolph): the high word of a double is
                    // `(int)(2^20 / ln 2 * y) + 1072632447`, the low word zero
                    let word = ((-1_512_775.395_195_185_7 * distance) as i32).wrapping_add(start[k]);
                    weight[k] = if distance > 5.0 { 0 } else { word as u32 };
                }
                for (slots, weight) in slots.iter_mut().zip(weight) {
                    slots[p.offset + col] = weight;
                }
            }
        }
    }
}

/// The rows `one` and `other` of `sums`, the second to be written.
fn rows_of(sums: &mut [[f64; SIDE]], nc: usize, one: usize, other: usize) -> (&[[f64; SIDE]], &mut [[f64; SIDE]]) {
    let (before, after) = sums.split_at_mut(one.max(other) * nc);
    if one < other { (&before[one * nc..][..nc], &mut after[..nc]) } else { (&after[..nc], &mut before[other * nc..][..nc]) }
}

/// `np.median` of float32 samples: the middle one, or the two middle ones added and halved in
/// single precision.
fn median32(v: &mut [f32]) -> f32 {
    let n = v.len();
    if n == 0 {
        return f32::NAN;
    }
    let mid = n / 2;
    let (left, hi_ref, _) = v.select_nth_unstable_by(mid, f32::total_cmp);
    let hi = *hi_ref;
    if n % 2 == 1 {
        hi
    } else {
        let lo = left.iter().copied().max_by(f32::total_cmp).unwrap_or(hi);
        (lo + hi) / 2.0
    }
}

/// `skimage.restoration.denoise_wavelet(plane, sigma, wavelet, mode, method='BayesShrink')` of a
/// float32 plane, through PyWavelets (`wavedecn` / `waverecn`, symmetric mode): the levels are
/// `dwtn_max_level - 3` (at least one), the noise is the median of the finest diagonal band over
/// `norm.ppf(0.75)` unless given, and every band gets its own BayesShrink threshold
/// `var / sqrt(max(mean(d^2) - var, eps))`, all in float32 as NumPy evaluates them.
fn wavelet_denoise(image: &[f32], w: usize, h: usize, sigma: Option<f64>, family: &str, hard: bool) -> Vec<f32> {
    use astrot_cv::pywt;
    let (Some(wv), Some(wv64)) = (pywt::wavelet::<f32>(family), pywt::wavelet::<f64>(family)) else {
        return image[..w * h].to_vec();
    };
    let flen = wv.dec_lo.len();
    let levels = pywt::dwt_max_level(h, flen).min(pywt::dwt_max_level(w, flen)).saturating_sub(3).max(1);
    let plane = pywt::Plane { w, h, data: image[..w * h].to_vec() };
    let (approx, mut details) = pywt::wavedec2(&plane, &wv, levels);
    let mean_sq = |band: &[f32]| -> f32 {
        let sq: Vec<f32> = crate::parx::map_collect(band, |v| v * v);
        (0.0 + astrot_cv::fops::pairwise_sum(&sq)) / sq.len() as f32
    };
    match sigma {
        // A Python float: `var` meets the float32 bands rounded once, the thresholds and the
        // bands stay float32.
        Some(s) => {
            let var = (s * s) as f32;
            for d in details.iter_mut() {
                for band in [&mut d.ad, &mut d.da, &mut d.dd] {
                    let diff = mean_sq(&band.data) - var;
                    // Python's `max(diff, eps)` keeps the first unless the second is larger.
                    let m = if f32::EPSILON > diff { f32::EPSILON } else { diff };
                    let t = var / m.sqrt();
                    crate::parx::each_mut(&mut band.data, |v| {
                        *v = if hard {
                            if v.abs() < t { 0.0 } else { *v }
                        } else {
                            // `pywt.threshold(soft)`: `data * clip(1 - value / |data|, 0)`.
                            let k = 1.0 - t / v.abs();
                            if *v == 0.0 { 0.0 } else { *v * if k < 0.0 { 0.0 } else { k } }
                        };
                    });
                }
            }
            pywt::waverec2(&approx, &details, &wv).crop(w, h).data
        }
        // Estimated: `median / norm.ppf(0.75)` divides by a NumPy float64, so the noise, the
        // thresholds and a soft thresholding are double; the soft bands come back float64 and
        // PyWavelets rebuilds the whole frame in double. A hard thresholding keeps float32.
        None => {
            let finest = details.last().map(|d| &d.dd.data[..]).unwrap_or(&[]);
            let mut mags: Vec<f32> = finest.iter().filter(|v| **v != 0.0).map(|v| v.abs()).collect();
            // nothing in the finest band: there is no noise to remove
            if mags.is_empty() {
                return plane.data;
            }
            let sig = f64::from(median32(&mut mags)) / 0.674_489_750_196_081_7;
            let var = sig * sig;
            let threshold = |band: &[f32]| -> f64 {
                let diff = f64::from(mean_sq(band)) - var;
                let root = if f64::from(f32::EPSILON) > diff { f64::from(f32::EPSILON.sqrt()) } else { diff.sqrt() };
                var / root
            };
            if hard {
                for d in details.iter_mut() {
                    for band in [&mut d.ad, &mut d.da, &mut d.dd] {
                        let t = threshold(&band.data);
                        crate::parx::each_mut(&mut band.data, |v| {
                            if f64::from(v.abs()) < t {
                                *v = 0.0;
                            }
                        });
                    }
                }
                return pywt::waverec2(&approx, &details, &wv).crop(w, h).data;
            }
            let soft = |band: &pywt::Plane<f32>| -> pywt::Plane<f64> {
                let t = threshold(&band.data);
                let data = crate::parx::map_collect(&band.data, |v| {
                    let k = 1.0 - t / f64::from(v.abs());
                    if *v == 0.0 { 0.0 } else { f64::from(*v) * if k < 0.0 { 0.0 } else { k } }
                });
                pywt::Plane { w: band.w, h: band.h, data }
            };
            let details64: Vec<pywt::Details<f64>> =
                details.iter().map(|d| pywt::Details { ad: soft(&d.ad), da: soft(&d.da), dd: soft(&d.dd) }).collect();
            crate::parx::map_collect(&pywt::waverec2(&approx.to_f64(), &details64, &wv64).crop(w, h).data, |v| *v as f32)
        }
    }
}

// ------------------------------------------------------------------ the command

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DenoiseParams {
    method: String,
    lum_only: bool,
    tv_weight: f64,
    tv_iter: i64,
    nlm_h: f64,
    nlm_patch: i64,
    nlm_dist: i64,
    bil_d: i64,
    bil_sigma_color: f64,
    bil_sigma_space: f64,
    gau_sigma: f64,
    med_size: i64,
    wav_sigma: f64,
    wav_wavelet: String,
    wav_mode: String,
    #[serde(default = "full")]
    strength: f64,
}

fn full() -> f64 {
    1.0
}

impl Default for DenoiseParams {
    fn default() -> Self {
        Self {
            method: "tv".into(),
            lum_only: true,
            tv_weight: 0.1,
            tv_iter: 10,
            nlm_h: 0.015,
            nlm_patch: 5,
            nlm_dist: 7,
            bil_d: 9,
            bil_sigma_color: 50.0,
            bil_sigma_space: 50.0,
            gau_sigma: 1.0,
            med_size: 3,
            wav_sigma: 0.0,
            wav_wavelet: "db2".into(),
            wav_mode: "soft".into(),
            strength: 1.0,
        }
    }
}

fn parse_classical_denoise(args: &[String]) -> Result<Value> {
    let mut p = DenoiseParams::default();
    for a in args {
        if a == "-allchannels" {
            p.lum_only = false;
            continue;
        }
        let (k, v) = a
            .strip_prefix('-')
            .and_then(|r| r.split_once('='))
            .ok_or_else(|| Error::param("classical_denoise", format!("Unknown parameter {a}, aborting.")))?;
        match k {
            "method" => match v {
                "tv" | "nlmeans" | "bilateral" | "gaussian" | "median" | "wavelet" => p.method = v.to_string(),
                other => {
                    return Err(Error::param(
                        "method",
                        format!("unknown method {other} (tv, nlmeans, bilateral, gaussian, median, wavelet)"),
                    ));
                }
            },
            "wavelet" => match v {
                "db1" | "db2" | "db4" | "db8" | "sym4" | "sym8" | "coif1" | "bior1.3" => p.wav_wavelet = v.to_string(),
                other => {
                    return Err(Error::param(
                        "wavelet",
                        format!("unknown wavelet {other} (db1, db2, db4, db8, sym4, sym8, coif1, bior1.3)"),
                    ));
                }
            },
            "wmode" => match v {
                "soft" | "hard" => p.wav_mode = v.to_string(),
                other => return Err(Error::param("wmode", format!("unknown mode {other} (soft, hard)"))),
            },
            "lumonly" => p.lum_only = v == "1" || v == "true",
            "strength" => p.strength = words::num(v, k)?,
            "weight" => p.tv_weight = words::num(v, k)?,
            "iters" => p.tv_iter = words::int(v, k)?,
            "h" => p.nlm_h = words::num(v, k)?,
            "patch" => p.nlm_patch = words::int(v, k)?,
            "dist" => p.nlm_dist = words::int(v, k)?,
            "d" => p.bil_d = words::int(v, k)?,
            "sigmacolor" => p.bil_sigma_color = words::num(v, k)?,
            "sigmaspace" => p.bil_sigma_space = words::num(v, k)?,
            "sigma" => {
                let n = words::num(v, k)?;
                p.gau_sigma = n;
                p.wav_sigma = n;
            }
            "size" => p.med_size = words::int(v, k)?,
            _ => return Err(Error::param("classical_denoise", format!("Unknown parameter {a}, aborting."))),
        }
    }
    ser(&p)
}

/// The selected method on one plane scaled to [0, 1], clipped as the per-channel path clips it.
fn denoise_plane(p: &DenoiseParams, plane: &[f32], w: usize, h: usize) -> Vec<f32> {
    denoise_plane_raw(p, plane, w, h).into_iter().map(|v| v.clamp(0.0, 1.0)).collect()
}

/// `_denoise_single_channel`: the methods that clip their own result (Gaussian, median,
/// wavelet) clip it here, the others return it as the filter gives it.
fn denoise_plane_raw(p: &DenoiseParams, plane: &[f32], w: usize, h: usize) -> Vec<f32> {
    let clip = |v: Vec<f32>| -> Vec<f32> { v.into_iter().map(|x| x.clamp(0.0, 1.0)).collect() };
    match p.method.as_str() {
        "nlmeans" => {
            let odd = |n: i64| {
                let n = n.max(1) as usize;
                if n.is_multiple_of(2) { n + 1 } else { n }
            };
            nl_means(plane, w, h, p.nlm_h, odd(p.nlm_patch), odd(p.nlm_dist), estimate_sigma(plane, w, h))
        }
        // The filters the suite already has: the bilateral of the engine (colour sigma in the 8-bit
        // units of the reference), the Gaussian of the reference (`gaussian_filter`) and the median.
        "bilateral" => super::filters::bilateral_plane(plane, w, h, p.bil_d.max(1) as i32, p.bil_sigma_color / 255.0, p.bil_sigma_space),
        "gaussian" => clip(astrot_cv::ndimage::gaussian_filter(plane, w, h, p.gau_sigma.max(0.05))),
        "median" => {
            let size = (p.med_size.max(1) as usize) | 1;
            clip(astrot_cv::ndimage::median_filter(plane, w, h, size))
        }
        "wavelet" => clip(wavelet_denoise(plane, w, h, (p.wav_sigma > 1e-6).then_some(p.wav_sigma), &p.wav_wavelet, p.wav_mode == "hard")),
        _ => tv_chambolle(plane, w, h, p.tv_weight, p.tv_iter.max(1) as usize),
    }
}

fn exec_classical_denoise(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: DenoiseParams = de(v)?;
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let color = img.channels() == 3;
    let before = (p.strength < 1.0).then(|| img.data().to_vec());
    if color && p.lum_only {
        // L* alone: the chroma stays, as the reference converts to Lab and back.
        let n = w * h;
        let (r, g, b) = (img.plane(0).map(<[f32]>::to_vec), img.plane(1).map(<[f32]>::to_vec), img.plane(2).map(<[f32]>::to_vec));
        let (Some(r), Some(g), Some(b)) = (r, g, b) else { return Err(Error::param("classical_denoise", "a channel is missing")) };
        // `skimage.color.rgb2lab`, L / 100 denoised unclipped, `L * 100` clipped to [0, 100],
        // `lab2rgb`.
        let mut lab = vec![[0.0f32; 3]; n];
        let mut lum = vec![0.0f32; n];
        crate::parx::each_mut_enum2(&mut lab[..n], &mut lum[..n], |i, lab_at, lum_at| {
            (*lab_at) = astrot_cv::skcolor::rgb2lab(r[i], g[i], b[i]);
            (*lum_at) = lab_at[0] / 100.0;
        });
        let den = denoise_plane_raw(&p, &lum, w, h);
        let (p0, rest) = img.data_mut().split_at_mut(n);
        let (p1, p2) = rest.split_at_mut(n);
        crate::parx::each_mut_enum3(&mut p0[..n], &mut p1[..n], &mut p2[..n], |i, r_out, g_out, b_out| {
            let (l, a, bb) = ((den[i] * 100.0).clamp(0.0, 100.0), lab[i][1], lab[i][2]);
            let [rr, gg, b2] = astrot_cv::skcolor::lab2rgb(l, a, bb);
            *r_out = rr;
            *g_out = gg;
            *b_out = b2;
        });
    } else {
        let ch = img.channels();
        let planes: Vec<Vec<f32>> = (0..ch)
            .map(|c| img.plane(c).map(<[f32]>::to_vec).ok_or_else(|| Error::param("classical_denoise", "a channel is missing")))
            .collect::<Result<_>>()?;
        let outs: Vec<Vec<f32>> = if ch > 1 && matches!(p.method.as_str(), "nlmeans" | "nl_means" | "nlm") {
            use rayon::prelude::*;
            planes.par_iter().map(|plane| denoise_plane(&p, plane, w, h)).collect()
        } else {
            planes.iter().map(|plane| denoise_plane(&p, plane, w, h)).collect()
        };
        for (c, out) in outs.into_iter().enumerate() {
            if let Some(dst) = img.plane_mut(c) {
                dst.copy_from_slice(&out);
            }
        }
    }
    if let Some(before) = &before {
        crate::parx::each_mut(img.data_mut(), |v| *v = v.clamp(0.0, 1.0));
        super::convo_extra::apply_strength(img, before, p.strength);
    }
    Ok(Outcome::msg(format!("Classical denoise ({}) applied{}", p.method, if color && p.lum_only { " on L*" } else { "" })))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "classical_denoise",
        aliases: &["tv_denoise"],
        usage: "classical_denoise [-method=tv|nlmeans|bilateral|gaussian|median|wavelet] [-allchannels] [-weight=] [-iters=] [-h=] [-patch=] [-dist=] [-d=] [-sigmacolor=] [-sigmaspace=] [-sigma=] [-size=] [-wavelet=db1|db2|db4|db8|sym4|sym8|coif1|bior1.3] [-wmode=soft|hard] [-strength=1]",
        summary: "convo/deconvo: TV Chambolle, non-local means, bilateral, Gaussian, median or wavelet denoising, on L* or per channel",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse: parse_classical_denoise,
        exec: exec_classical_denoise,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn noisy(w: usize, h: usize) -> (Vec<f32>, Vec<f32>) {
        let clean: Vec<f32> = (0..w * h).map(|i| 0.3 + 0.2 * (((i % w) / 16) % 2) as f32).collect();
        let mut seed = 12345u32;
        let noisy = clean
            .iter()
            .map(|v| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let r = (seed >> 8) as f32 / 16_777_216.0 - 0.5;
                (v + r * 0.12).clamp(0.0, 1.0)
            })
            .collect();
        (clean, noisy)
    }

    fn mse(a: &[f32], b: &[f32]) -> f64 {
        a.iter().zip(b).map(|(x, y)| f64::from(x - y).powi(2)).sum::<f64>() / a.len() as f64
    }

    #[test]
    fn every_denoiser_lowers_the_error_of_a_noisy_step_pattern() {
        let (w, h) = (64usize, 48usize);
        let (clean, noisy) = noisy(w, h);
        let before = mse(&clean, &noisy);
        for method in ["tv", "nlmeans", "bilateral", "gaussian", "median", "wavelet"] {
            let p = DenoiseParams { method: method.into(), tv_weight: 0.2, nlm_h: 0.08, ..Default::default() };
            let out = denoise_plane(&p, &noisy, w, h);
            assert!(mse(&clean, &out) < before, "{method}: {} vs {before}", mse(&clean, &out));
        }
    }

    #[test]
    fn the_wavelet_transform_returns_the_frame_without_thresholds() {
        let (w, h) = (32usize, 32usize);
        let (_, frame) = noisy(w, h);
        // a threshold of zero keeps every coefficient: the soft shrinkage of a null noise.
        let out = wavelet_denoise(&frame, w, h, Some(1e-12), "db2", true);
        assert!(mse(&frame, &out) < 1e-9, "{}", mse(&frame, &out));
    }

    #[test]
    fn the_convolution_keeps_a_flat_field_and_spreads_a_point() {
        let (w, h) = (40usize, 40usize);
        let (kernel, ks) = astrot_ops::convo::elliptical_gaussian_psf(2.0, 2.0, 1.0, 0.0);
        let flat = vec![0.25f32; w * h];
        let out = convolve_reflect(&flat, w, h, &kernel, ks);
        assert!(out.iter().all(|v| (v - 0.25).abs() < 1e-4), "flat field");
        let mut point = vec![0.0f32; w * h];
        point[20 * w + 20] = 1.0;
        let out = convolve_reflect(&point, w, h, &kernel, ks);
        assert!(out[20 * w + 20] < 1.0 && out[20 * w + 21] > 0.0, "the point is spread");
        let total: f32 = out.iter().sum();
        assert!((total - 1.0).abs() < 1e-3, "the energy is kept: {total}");
    }
}
