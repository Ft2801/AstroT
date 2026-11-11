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
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(tiles.len().max(1));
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
    let weight = weight.max(1e-9) as f32;
    let (mut p0, mut p1) = (vec![0.0f32; n], vec![0.0f32; n]);
    let (mut g0, mut g1) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut d = vec![0.0f32; n];
    let mut out = image.to_vec();
    let (mut e_init, mut e_prev) = (0.0f64, 0.0f64);
    let tau = 0.25f32;
    for i in 0..max_iter.max(1) {
        if i > 0 {
            crate::parx::each_mut_enum(&mut d[..n], |k, d_at| {
                (*d_at) = -(p0[k] + p1[k]);
            });
            for y in 1..h {
                for x in 0..w {
                    d[y * w + x] += p0[(y - 1) * w + x];
                }
            }
            crate::parx::chunks_mut_enum(&mut (d)[..], w, |y, row_out| {
                if y >= h {
                    return;
                }
                for x in 1..w {
                    row_out[x] += p1[y * w + x - 1];
                }
            });
            crate::parx::each_mut_enum(&mut out[..n], |k, out_at| {
                (*out_at) = image[k] + d[k];
            });
        }
        let mut energy: f64 = d.iter().map(|v| f64::from(*v) * f64::from(*v)).sum();
        for y in 0..h {
            for x in 0..w {
                let k = y * w + x;
                g0[k] = if y + 1 < h { out[k + w] - out[k] } else { 0.0 };
                g1[k] = if x + 1 < w { out[k + 1] - out[k] } else { 0.0 };
            }
        }
        let mut norm_sum = 0.0f64;
        for k in 0..n {
            let norm = (g0[k] * g0[k] + g1[k] * g1[k]).sqrt();
            norm_sum += f64::from(norm);
            let denom = 1.0 + norm * tau / weight;
            p0[k] = (p0[k] - tau * g0[k]) / denom;
            p1[k] = (p1[k] - tau * g1[k]) / denom;
        }
        energy += f64::from(weight) * norm_sum;
        energy /= n as f64;
        if i == 0 {
            e_init = energy;
            e_prev = energy;
        } else if (e_prev - energy).abs() < eps * e_init {
            break;
        } else {
            e_prev = energy;
        }
    }
    out
}

/// The noise of a plane from the finest diagonal detail of a Daubechies 2 transform (median over
/// 0.6745), as `skimage.restoration.estimate_sigma` takes it.
fn estimate_sigma(plane: &[f32], w: usize, h: usize) -> f64 {
    let (lo, hi) = db_filters("db2");
    let mut details: Vec<f64> = Vec::new();
    let (cw, ch) = (w / 2, h / 2);
    // High pass along both axes, taken on the even samples.
    for y in 0..ch {
        for x in 0..cw {
            let mut acc = 0.0f64;
            for (jy, gy) in hi.iter().enumerate() {
                let sy = reflect((2 * y + jy) as isize, h);
                for (jx, gx) in hi.iter().enumerate() {
                    let sx = reflect((2 * x + jx) as isize, w);
                    acc += gy * gx * f64::from(plane[sy * w + sx]);
                }
            }
            details.push(acc.abs());
        }
    }
    let _ = lo;
    if details.is_empty() {
        return 0.0;
    }
    let mid = details.len() / 2;
    let (_, m, _) = details.select_nth_unstable_by(mid, f64::total_cmp);
    *m / 0.6745
}

/// Non-local means with the cut-off `h_val`, a patch and a search distance, the patch distances
/// taken from running sums of the squared difference of each shifted copy.
fn nl_means(image: &[f32], w: usize, h: usize, h_val: f64, patch: usize, dist: usize, sigma: f64) -> Vec<f32> {
    let s = patch.max(1);
    let half = s / 2;
    let d = dist.max(1);
    let m = d + half;
    let (pw, ph) = (w + 2 * m, h + 2 * m);
    let mut padded = vec![0.0f32; pw * ph];
    crate::parx::chunks_mut_enum(&mut (padded)[..], pw, |y, row_out| {
        if y >= ph {
            return;
        }
        let sy = reflect(y as isize - m as isize, h);
        for x in 0..pw {
            row_out[x] = image[sy * w + reflect(x as isize - m as isize, w)];
        }
    });
    let h2 = (h_val * h_val).max(1e-12) as f32;
    let var2 = (2.0 * sigma * sigma) as f32;
    let area = (s * s) as f32;
    let mut out = vec![0.0f32; w * h];
    // Bands of rows are independent: each keeps its own sums.
    let band = 32usize;
    let bands: Vec<usize> = (0..h.div_ceil(band)).collect();
    let results: Vec<(usize, Vec<f32>)> = std::thread::scope(|sc| {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(bands.len().max(1));
        let per = bands.len().div_ceil(threads).max(1);
        let handles: Vec<_> = bands
            .chunks(per)
            .map(|group| {
                let padded = &padded;
                sc.spawn(move || {
                    let mut done = Vec::new();
                    for &b in group {
                        let (y0, y1) = (b * band, ((b + 1) * band).min(h));
                        let rows = y1 - y0;
                        let mut num = vec![0.0f32; rows * w];
                        let mut den = vec![0.0f32; rows * w];
                        // Rows of the band plus the half patch on each side.
                        let (ry0, ry1) = (y0 as isize - half as isize, y1 as isize + half as isize);
                        let nrows = (ry1 - ry0) as usize;
                        let mut diff = vec![0.0f32; nrows * w];
                        let mut hsum = vec![0.0f32; nrows * w];
                        for dy in -(d as isize)..=(d as isize) {
                            for dx in -(d as isize)..=(d as isize) {
                                // Squared difference between the frame and its shifted copy.
                                crate::parx::chunks_mut_enum(&mut (diff)[..], w, |ri, row| {
                                    let py = (ry0 + ri as isize + m as isize) as usize;
                                    let qy = (py as isize + dy) as usize;
                                    crate::parx::each_mut_enum(&mut (row)[..], |x, v| {
                                        let a = padded[py * pw + x + m];
                                        let c = padded[qy * pw + (x as isize + m as isize + dx) as usize];
                                        *v = (a - c) * (a - c);
                                    });
                                });
                                // Patch sum along x then along y.
                                for (ri, row) in diff.chunks(w).enumerate() {
                                    let dst = &mut hsum[ri * w..(ri + 1) * w];
                                    crate::parx::each_mut_enum(&mut (dst)[..], |x, v| {
                                        let mut acc = 0.0f32;
                                        for k in 0..s {
                                            let sx = reflect(x as isize + k as isize - half as isize, w);
                                            acc += row[sx];
                                        }
                                        *v = acc;
                                    });
                                }
                                for yy in 0..rows {
                                    for x in 0..w {
                                        let mut acc = 0.0f32;
                                        for k in 0..s {
                                            acc += hsum[(yy + k) * w + x];
                                        }
                                        let dist2 = (acc / area - var2).max(0.0);
                                        let wgt = (-dist2 / h2).exp();
                                        let qy = (y0 + yy) as isize + m as isize + dy;
                                        let qx = x as isize + m as isize + dx;
                                        num[yy * w + x] += wgt * padded[qy as usize * pw + qx as usize];
                                        den[yy * w + x] += wgt;
                                    }
                                }
                            }
                        }
                        let res: Vec<f32> = num.iter().zip(&den).map(|(n, d)| n / d.max(1e-12)).collect();
                        done.push((y0, res));
                    }
                    done
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).flatten().collect()
    });
    for (y0, res) in results {
        out[y0 * w..y0 * w + res.len()].copy_from_slice(&res);
    }
    out
}

/// The scaling and wavelet filters of the Daubechies families this tool offers.
fn db_filters(name: &str) -> (Vec<f64>, Vec<f64>) {
    let lo: Vec<f64> = match name {
        "db1" => vec![std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2],
        _ => vec![0.482_962_913_144_690_25, 0.836_516_303_737_469, 0.224_143_868_041_857_35, -0.129_409_522_550_921_45],
    };
    let l = lo.len();
    let hi: Vec<f64> = crate::parx::collect_range(l, |j| if j % 2 == 0 { lo[l - 1 - j] } else { -lo[l - 1 - j] });
    (lo, hi)
}

/// One level of the periodised orthogonal transform along one axis of a plane of `w` x `h`
/// samples: the low half then the high half.
fn analyse_axis(data: &mut [f64], w: usize, h: usize, along_x: bool, lo: &[f64], hi: &[f64]) {
    let (len, lines) = if along_x { (w, h) } else { (h, w) };
    let half = len / 2;
    let mut line = vec![0.0f64; len];
    let mut res = vec![0.0f64; len];
    for l in 0..lines {
        crate::parx::each_mut_enum(&mut line[..len], |i, line_at| {
            (*line_at) = if along_x { data[l * w + i] } else { data[i * w + l] };
        });
        for k in 0..half {
            let (mut a, mut d) = (0.0, 0.0);
            for j in 0..lo.len() {
                let v = line[(2 * k + j) % len];
                a += lo[j] * v;
                d += hi[j] * v;
            }
            res[k] = a;
            res[half + k] = d;
        }
        for i in 0..len {
            if along_x {
                data[l * w + i] = res[i];
            } else {
                data[i * w + l] = res[i];
            }
        }
    }
}

/// The inverse of [`analyse_axis`].
fn synthesise_axis(data: &mut [f64], w: usize, h: usize, along_x: bool, lo: &[f64], hi: &[f64]) {
    let (len, lines) = if along_x { (w, h) } else { (h, w) };
    let half = len / 2;
    let mut line = vec![0.0f64; len];
    let mut res = vec![0.0f64; len];
    for l in 0..lines {
        crate::parx::each_mut_enum(&mut line[..len], |i, line_at| {
            (*line_at) = if along_x { data[l * w + i] } else { data[i * w + l] };
        });
        res.iter_mut().for_each(|v| *v = 0.0);
        for k in 0..half {
            for j in 0..lo.len() {
                let at = (2 * k + j) % len;
                res[at] += lo[j] * line[k] + hi[j] * line[half + k];
            }
        }
        for i in 0..len {
            if along_x {
                data[l * w + i] = res[i];
            } else {
                data[i * w + l] = res[i];
            }
        }
    }
}

/// Wavelet shrinkage with BayesShrink thresholds per detail band (`denoise_wavelet`): the
/// decimated transform, the thresholds from the noise (given, or the median of the finest
/// diagonal detail over 0.6745), then the inverse.
fn wavelet_denoise(image: &[f32], w: usize, h: usize, sigma: Option<f64>, family: &str, hard: bool) -> Vec<f32> {
    let (lo, hi) = db_filters(family);
    let l = lo.len();
    let max_level = ((w.min(h) as f64 / (l as f64 - 1.0)).log2().floor() as i64).max(1);
    let levels = (max_level - 3).clamp(1, 6) as usize;
    let unit = 1usize << levels;
    let (pw, ph) = (w.div_ceil(unit) * unit, h.div_ceil(unit) * unit);
    let mut data = vec![0.0f64; pw * ph];
    crate::parx::chunks_mut_enum(&mut (data)[..], pw, |y, row_out| {
        if y >= ph {
            return;
        }
        let sy = reflect(y as isize, h);
        for x in 0..pw {
            row_out[x] = f64::from(image[sy * w + reflect(x as isize, w)]);
        }
    });
    // Decompose: each level transforms the low-low corner left by the previous one.
    for level in 0..levels {
        let (cw, ch) = (pw >> level, ph >> level);
        let mut corner = vec![0.0f64; cw * ch];
        for y in 0..ch {
            corner[y * cw..(y + 1) * cw].copy_from_slice(&data[y * pw..y * pw + cw]);
        }
        analyse_axis(&mut corner, cw, ch, true, &lo, &hi);
        analyse_axis(&mut corner, cw, ch, false, &lo, &hi);
        for y in 0..ch {
            data[y * pw..y * pw + cw].copy_from_slice(&corner[y * cw..(y + 1) * cw]);
        }
    }
    // The noise: median absolute value of the finest diagonal band.
    let (fw, fh) = (pw / 2, ph / 2);
    let sigma = sigma.unwrap_or_else(|| {
        let mut band: Vec<f64> = Vec::with_capacity(fw * fh);
        for y in fh..ph {
            for x in fw..pw {
                band.push(data[y * pw + x].abs());
            }
        }
        let mid = band.len() / 2;
        band.select_nth_unstable_by(mid, f64::total_cmp);
        band[mid] / 0.6745
    });
    let var = sigma * sigma;
    for level in 0..levels {
        let (cw, ch) = (pw >> level, ph >> level);
        let (bw, bh) = (cw / 2, ch / 2);
        for (x0, y0) in [(bw, 0), (0, bh), (bw, bh)] {
            let mut energy = 0.0f64;
            for y in y0..y0 + bh {
                for x in x0..x0 + bw {
                    energy += data[y * pw + x].powi(2);
                }
            }
            let dvar = energy / (bw * bh).max(1) as f64;
            let t = var / (dvar - var).max(1e-12).sqrt();
            for y in y0..y0 + bh {
                for x in x0..x0 + bw {
                    let v = data[y * pw + x];
                    data[y * pw + x] = if hard { if v.abs() > t { v } else { 0.0 } } else { v.signum() * (v.abs() - t).max(0.0) };
                }
            }
        }
    }
    for level in (0..levels).rev() {
        let (cw, ch) = (pw >> level, ph >> level);
        let mut corner = vec![0.0f64; cw * ch];
        for y in 0..ch {
            corner[y * cw..(y + 1) * cw].copy_from_slice(&data[y * pw..y * pw + cw]);
        }
        synthesise_axis(&mut corner, cw, ch, false, &lo, &hi);
        synthesise_axis(&mut corner, cw, ch, true, &lo, &hi);
        for y in 0..ch {
            data[y * pw..y * pw + cw].copy_from_slice(&corner[y * cw..(y + 1) * cw]);
        }
    }
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            row_out[x] = data[y * pw + x] as f32;
        }
    });
    out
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
                "db1" | "db2" => p.wav_wavelet = v.to_string(),
                other => return Err(Error::param("wavelet", format!("unknown wavelet {other} (db1, db2)"))),
            },
            "wmode" => match v {
                "soft" | "hard" => p.wav_mode = v.to_string(),
                other => return Err(Error::param("wmode", format!("unknown mode {other} (soft, hard)"))),
            },
            "lumonly" => p.lum_only = v == "1" || v == "true",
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

/// The selected method on one plane scaled to [0, 1].
fn denoise_plane(p: &DenoiseParams, plane: &[f32], w: usize, h: usize) -> Vec<f32> {
    let out = match p.method.as_str() {
        "nlmeans" => {
            let odd = |n: i64| {
                let n = n.max(1) as usize;
                if n % 2 == 0 { n + 1 } else { n }
            };
            nl_means(plane, w, h, p.nlm_h, odd(p.nlm_patch), odd(p.nlm_dist), estimate_sigma(plane, w, h))
        }
        // The filters the suite already has: the bilateral of the engine (colour sigma in the 8-bit
        // units of the reference), the Gaussian of the reference (`gaussian_filter`) and the median.
        "bilateral" => {
            let mut out = vec![0.0f32; w * h];
            super::filters::bilateral_filter_interleaved(
                plane,
                &mut out,
                w,
                h,
                1,
                p.bil_d.max(1) as i32,
                p.bil_sigma_color / 255.0,
                p.bil_sigma_space,
            );
            out
        }
        "gaussian" => astrot_color::wavescale::gauss_blur(plane, w, h, p.gau_sigma.max(0.05)),
        "median" => {
            let size = (p.med_size.max(1) as usize) | 1;
            astrot_filters::median::median_filter_f32(plane, w, h, size, 1.0)
        }
        "wavelet" => wavelet_denoise(plane, w, h, (p.wav_sigma > 1e-6).then_some(p.wav_sigma), &p.wav_wavelet, p.wav_mode == "hard"),
        _ => tv_chambolle(plane, w, h, p.tv_weight, p.tv_iter.max(1) as usize),
    };
    out.into_iter().map(|v| v.clamp(0.0, 1.0)).collect()
}

fn exec_classical_denoise(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: DenoiseParams = de(v)?;
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let color = img.channels() == 3;
    if color && p.lum_only {
        // L* alone: the chroma stays, as the reference converts to Lab and back.
        let n = w * h;
        let (r, g, b) = (img.plane(0).map(<[f32]>::to_vec), img.plane(1).map(<[f32]>::to_vec), img.plane(2).map(<[f32]>::to_vec));
        let (Some(r), Some(g), Some(b)) = (r, g, b) else { return Err(Error::param("classical_denoise", "a channel is missing")) };
        let mut lab = vec![(0.0f32, 0.0f32, 0.0f32); n];
        let mut lum = vec![0.0f32; n];
        crate::parx::each_mut_enum2(&mut lab[..n], &mut lum[..n], |i, lab_at, lum_at| {
            (*lab_at) = astrot_color::wavescale::rgb_to_lab(r[i], g[i], b[i]);
            (*lum_at) = (lab_at.0 / 100.0).clamp(0.0, 1.0);
        });
        let den = denoise_plane(&p, &lum, w, h);
        for i in 0..n {
            let (l, a, bb) = (den[i] * 100.0, lab[i].1, lab[i].2);
            let (rr, gg, b2) = astrot_color::wavescale::lab_to_rgb(l, a, bb);
            if let Some(pl) = img.plane_mut(0) {
                pl[i] = rr;
            }
            if let Some(pl) = img.plane_mut(1) {
                pl[i] = gg;
            }
            if let Some(pl) = img.plane_mut(2) {
                pl[i] = b2;
            }
        }
    } else {
        for c in 0..img.channels() {
            let plane = img.plane(c).map(<[f32]>::to_vec).ok_or_else(|| Error::param("classical_denoise", "a channel is missing"))?;
            let out = denoise_plane(&p, &plane, w, h);
            if let Some(dst) = img.plane_mut(c) {
                dst.copy_from_slice(&out);
            }
        }
    }
    Ok(Outcome::msg(format!("Classical denoise ({}) applied{}", p.method, if color && p.lum_only { " on L*" } else { "" })))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "classical_denoise",
        aliases: &["tv_denoise"],
        usage: "classical_denoise [-method=tv|nlmeans|bilateral|gaussian|median|wavelet] [-allchannels] [-weight=] [-iters=] [-h=] [-patch=] [-dist=] [-d=] [-sigmacolor=] [-sigmaspace=] [-sigma=] [-size=] [-wavelet=db1|db2] [-wmode=soft|hard]",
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
