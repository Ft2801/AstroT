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
// This file is derived from the VeraLux Nox script
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! VeraLux Nox: the `NoxWorker` gradient model. A variance pyramid of the brightest channel (four
//! micro scales tied to the seeing, two macro scales) weighs the sky, the stars the engine's
//! `findstar` lists are vetoed, and each channel is fitted on a grid of at most 50 px by a thin
//! membrane (second differences, `scipy.sparse.linalg.cg`) whose weights reject the signal above
//! the model; the model, upscaled by bicubic interpolation, is subtracted and one pedestal shared
//! by the channels keeps the floor at 0.001.

use astrot_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use super::np;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The controls of the window.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NoxParams {
    /// Rejection power (Aggression), 0 .. 100.
    pub aggression: i64,
    /// Membrane Stiffness (the slider is ten times it), 1.0 .. 4.0.
    pub stiffness: f64,
    /// Auto star veto from `findstar`.
    pub automask: bool,
    /// A star list of the engine (`.lst`) to use instead of running `findstar`.
    pub star_list: String,
}

impl Default for NoxParams {
    fn default() -> Self {
        Self { aggression: 50, stiffness: 2.0, automask: true, star_list: String::new() }
    }
}

pub(crate) fn parse_nox(args: &[String]) -> Result<Value> {
    let mut p = NoxParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-aggression=") {
            p.aggression = words::num(v, "aggression")?.round() as i64;
        } else if let Some(v) = a.strip_prefix("-stiffness=") {
            p.stiffness = words::num(v, "stiffness")?;
        } else if let Some(v) = a.strip_prefix("-stars=") {
            p.star_list = v.into();
        } else if a == "-no_automask" {
            p.automask = false;
        } else {
            return Err(Error::param("veralux_nox", format!("unknown option `{a}`")));
        }
    }
    ser(&p)
}

// ---- small numeric pieces -----------------------------------------------------------------

/// `expit` of SciPy in single precision.
fn expit(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// `scipy.ndimage.uniform_filter(a, size, mode='reflect')`: the running sum in double precision
/// along the rows of axis 0, then axis 1, rounded to single precision between them.
fn uniform_filter(a: &[f32], w: usize, h: usize, size: usize) -> Vec<f32> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let refl = |p: i64, n: i64| {
        let mut p = p;
        while p < 0 || p >= n {
            p = if p < 0 { -p - 1 } else { 2 * n - 1 - p };
        }
        p as usize
    };
    let line_slice = |src: &[f32], out: &mut [f32]| {
        let n = src.len();
        let s1 = size / 2;
        let ext: Vec<f64> = (-(s1 as i64)..(n + size - s1 - 1) as i64).map(|i| f64::from(src[refl(i, n as i64)])).collect();
        let mut tmp = 0f64;
        for v in &ext[..size] {
            tmp += v;
        }
        out[0] = (tmp / size as f64) as f32;
        for ll in 1..n {
            tmp += ext[ll + size - 1] - ext[ll - 1];
            out[ll] = (tmp / size as f64) as f32;
        }
    };
    // Transpose -> horizontal running sum (which is axis 0) -> transpose back -> horizontal pass (axis 1).
    let mut a_t = vec![0f32; a.len()];
    crate::parx::chunks_mut_enum(&mut a_t, h, |c, col| {
        for r in 0..h {
            col[r] = a[r * w + c];
        }
    });
    let mut mid_t = vec![0f32; a.len()];
    crate::parx::chunks_mut_enum(&mut mid_t, h, |c, col_out| {
        line_slice(&a_t[c * h..(c + 1) * h], col_out);
    });
    let mut mid = vec![0f32; a.len()];
    crate::parx::chunks_mut_enum(&mut mid, w, |r, row| {
        for c in 0..w {
            row[c] = mid_t[c * h + r];
        }
    });
    let mut out = vec![0f32; a.len()];
    crate::parx::chunks_mut_enum(&mut out, w, |r, row_out| {
        line_slice(&mid[r * w..(r + 1) * w], row_out);
    });
    out
}

/// The robust weight of one scale: `expit(-k (std - t) / t)` with `t = median + m * MAD`.
fn sigmoid_weights(img: &[f32], w: usize, h: usize, win: usize, k: f32, mads: &[f64], floor: f64) -> Vec<f32> {
    let mut std = uniform_filter(img, w, h, win);
    let sq: Vec<f32> = crate::parx::map_collect(img, |v| v * v);
    let mean_sq = uniform_filter(&sq, w, h, win);
    drop(sq);
    crate::parx::each_mut_zip(&mut std[..], &mean_sq[..], |m, &msq| {
        let v = msq - *m * *m;
        *m = (if v < 0.0 { 0.0 } else { v }).sqrt();
    });
    drop(mean_sq);
    let med = np::median32(&std);
    let dev: Vec<f32> = crate::parx::map_collect(&std, |v| (v - med).abs());
    let mad = np::median32(&dev);
    drop(dev);
    let mut t = med;
    for m in mads {
        t += *m as f32 * mad;
    }
    let t = if t < floor as f32 { floor as f32 } else { t };
    crate::parx::each_mut(&mut std[..], |s| {
        let mut arg = k * (*s - t) / t;
        if arg.is_nan() || arg == f32::INFINITY {
            arg = 50.0;
        } else if arg == f32::NEG_INFINITY {
            arg = -50.0;
        }
        *s = expit(-arg);
    });
    std
}

/// `cv::resize(src, dsize, INTER_CUBIC)` of a `CV_64F` plane: the float coefficients, the
/// horizontal pass and the plain vertical sum (no vector kernel for doubles).
fn resize_cubic_f64(src: &[f64], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f64> {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return vec![0f64; dw * dh];
    }
    let coeffs = |x: f32| -> [f32; 4] {
        const A: f32 = -0.75;
        let c0 = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
        let c1 = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
        let c2 = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
        [c0, c1, c2, 1.0 - c0 - c1 - c2]
    };
    let (scale_x, scale_y) = (1.0 / (dw as f64 / sw as f64), 1.0 / (dh as f64 / sh as f64));
    let tab = |d: usize, scale: f64| -> (i64, [f64; 4]) {
        let f = ((d as f64 + 0.5) * scale - 0.5) as f32;
        let s = f.floor();
        let c = coeffs(f - s);
        (s as i64, [f64::from(c[0]), f64::from(c[1]), f64::from(c[2]), f64::from(c[3])])
    };
    let xt: Vec<(i64, [f64; 4])> = (0..dw).map(|d| tab(d, scale_x)).collect();
    let mut rows = vec![0f64; sh * dw];
    crate::parx::chunks_mut_enum(&mut rows, dw, |y, row_out| {
        let s = &src[y * sw..(y + 1) * sw];
        for (x, &(sx, a)) in xt.iter().enumerate() {
            let at = |j: i64| s[(sx - 1 + j).clamp(0, sw as i64 - 1) as usize];
            row_out[x] = at(0) * a[0] + at(1) * a[1] + at(2) * a[2] + at(3) * a[3];
        }
    });
    let mut out = vec![0f64; dw * dh];
    crate::parx::chunks_mut_enum(&mut out, dw, |dy, out_row| {
        let (sy, b) = tab(dy, scale_y);
        let r: [&[f64]; 4] = std::array::from_fn(|k| {
            let ry = (sy - 1 + k as i64).clamp(0, sh as i64 - 1) as usize;
            &rows[ry * dw..(ry + 1) * dw]
        });
        for x in 0..dw {
            out_row[x] = r[0][x] * b[0] + r[1][x] * b[1] + r[2][x] * b[2] + r[3][x] * b[3];
        }
    });
    out
}

/// `cv::copyMakeBorder(src, p, p, q, q, BORDER_REPLICATE)`.
fn replicate<T: Copy + Send + Sync + Default>(v: &[T], w: usize, h: usize, py: usize, px: usize) -> Vec<T> {
    let (nw, nh) = (w + 2 * px, h + 2 * py);
    let mut out = vec![T::default(); nw * nh];
    if nw > 0 && w > 0 && h > 0 {
        crate::parx::chunks_mut_enum(&mut out, nw, |r, row| {
            let rr = r.saturating_sub(py).min(h - 1);
            let srow = &v[rr * w..(rr + 1) * w];
            for (c, slot) in row.iter_mut().enumerate() {
                *slot = srow[c.saturating_sub(px).min(w - 1)];
            }
        });
    }
    out
}

// ---- the variance pyramid -----------------------------------------------------------------

/// `NoxCore.compute_pyramid_variance`.
fn pyramid_variance(img: &[f32], w: usize, h: usize, grid_w: usize, grid_h: usize, fwhm_avg: f64) -> Vec<f32> {
    use astrot_cv::fops::resize_area;
    let scale = (1024.0 / w.max(h) as f64).min(1.0);
    let (hp, wp) = ((h as f64 * scale) as usize, (w as f64 * scale) as usize);
    let proxy = resize_area(img, w, h, wp, hp);
    let mut fwhm_p = fwhm_avg * scale;
    if fwhm_p < 1.0 {
        fwhm_p = 1.0;
    }
    let scales = [
        ((fwhm_p * 0.5) as usize).max(3) | 1,
        ((fwhm_p * 2.0) as usize).max(3) | 1,
        ((fwhm_p * 8.0) as usize).max(9) | 1,
        ((fwhm_p * 20.0) as usize).max(15) | 1,
    ];
    let maps: Vec<Vec<f32>> =
        crate::parx::tasks(&scales[..], |s| sigmoid_weights(&proxy, wp, hp, *s, 10.0, &[3.0 * 1.4826, 1.5 * 1.4826], 1e-7));
    let micro: Vec<f32> =
        crate::parx::collect_range(wp * hp, |i| 0.50 * maps[3][i] + 0.30 * maps[2][i] + 0.15 * maps[1][i] + 0.05 * maps[0][i]);
    let macro_layer = |side: usize, m: f64, k: usize| -> Vec<f32> {
        let small = resize_area(img, w, h, side, side);
        let wts = sigmoid_weights(&small, side, side, 3, 9.0, &[m * 1.4826], 1e-9);
        let mut er = vec![0f32; wts.len()];
        astrot_cv::morph::morph_32f(&wts, &mut er, side, side, 1, k, 1, true);
        astrot_cv::fops::resize_linear_ipp(&er, side, side, wp, hp)
    };
    let (m1, m2) = rayon::join(|| macro_layer(128, 1.0, 5), || macro_layer(64, 0.70, 7));
    let combined: Vec<f32> = crate::parx::collect_range(wp * hp, |i| micro[i] * m1[i].max(m2[i]));
    resize_area(&combined, wp, hp, grid_w, grid_h)
}

// ---- the membrane -------------------------------------------------------------------------

/// The second difference matrix `D^T D` of a line of `n` samples, as its five diagonals.
fn dtd(n: usize) -> Vec<[f64; 5]> {
    // D has rows i = 0 .. n-2 with 1, -2, 1 at columns i, i+1, i+2.
    let mut m = vec![[0f64; 5]; n];
    for i in 0..n.saturating_sub(2) {
        let cols = [i, i + 1, i + 2];
        let vals = [1.0, -2.0, 1.0];
        for (a, ca) in cols.iter().enumerate() {
            for (b, cb) in cols.iter().enumerate() {
                let off = *cb as i64 - *ca as i64 + 2;
                m[*ca][off as usize] += vals[a] * vals[b];
            }
        }
    }
    m
}

/// `A = diag(w + 1e-6) + lam (kron(I, DTD_w) + kron(DTD_h, I))` in CSR with sorted columns.
struct Csr {
    ptr: Vec<usize>,
    col: Vec<usize>,
    val: Vec<f64>,
}

impl Csr {
    fn build(hp: usize, wp: usize, w_eps: &[f32], lam: f64) -> Self {
        let (dh, dw) = (dtd(hp), dtd(wp));
        let n = hp * wp;
        let mut ptr = Vec::with_capacity(n + 1);
        ptr.push(0usize);
        let mut col = Vec::with_capacity(n * 9);
        let mut val = Vec::with_capacity(n * 9);
        for y in 0..hp {
            for x in 0..wp {
                let i = y * wp + x;
                let mut entries = [(0usize, 0.0f64); 9];
                let mut len = 0usize;
                for d in [-2i64, -1, 1, 2] {
                    let yy = y as i64 + d;
                    let v = dh[y][(d + 2) as usize];
                    if yy >= 0 && (yy as usize) < hp && v != 0.0 {
                        entries[len] = (yy as usize * wp + x, v);
                        len += 1;
                    }
                    let xx = x as i64 + d;
                    let v = dw[x][(d + 2) as usize];
                    if xx >= 0 && (xx as usize) < wp && v != 0.0 {
                        entries[len] = (y * wp + xx as usize, v);
                        len += 1;
                    }
                }
                entries[len] = (i, dh[y][2] + dw[x][2]);
                len += 1;
                let slice = &mut entries[..len];
                slice.sort_unstable_by_key(|e| e.0);
                for &(c, v) in slice.iter() {
                    col.push(c);
                    val.push(if c == i { f64::from(w_eps[i]) + lam * v } else { lam * v });
                }
                ptr.push(col.len());
            }
        }
        Self { ptr, col, val }
    }

    fn matvec_into(&self, x: &[f64], out: &mut [f64]) {
        crate::parx::each_mut_enum(out, |r, slot| {
            let mut s = 0f64;
            for jj in self.ptr[r]..self.ptr[r + 1] {
                s += self.val[jj] * x[self.col[jj]];
            }
            *slot = s;
        });
    }
}

/// `scipy.sparse.linalg.cg(A, b, x0, rtol=1e-7, maxiter=500)` without a preconditioner.
/// `scipy.sparse.linalg.cg(A, b, x0, rtol=1e-7, maxiter=500)`; `None` when it does not converge
/// (`info > 0`), where the script falls back to a direct solve.
fn cg(a: &Csr, b: &[f64], x0: Vec<f64>) -> Option<Vec<f64>> {
    let bnrm2 = astrot_cv::linalg::ddot(b, b).sqrt();
    let atol = (1e-7 * bnrm2).max(0.0);
    if bnrm2 == 0.0 {
        return Some(b.to_vec());
    }
    let mut x = x0;
    let mut q = vec![0f64; b.len()];
    let mut r: Vec<f64> = if x.iter().any(|v| *v != 0.0) {
        a.matvec_into(&x, &mut q);
        crate::parx::collect_range(b.len(), |i| b[i] - q[i])
    } else {
        b.to_vec()
    };
    let mut p: Vec<f64> = Vec::new();
    let mut rho_prev = 0f64;
    for it in 0..500 {
        let rho = astrot_cv::linalg::ddot(&r, &r);
        if rho.sqrt() < atol {
            return Some(x);
        }
        if it > 0 {
            let beta = rho / rho_prev;
            crate::parx::each_mut_zip(&mut p[..], &r[..], |pv, zv| {
                *pv *= beta;
                *pv += zv;
            });
        } else {
            p = r.clone();
        }
        a.matvec_into(&p, &mut q);
        let alpha = rho / astrot_cv::linalg::ddot(&p, &q);
        crate::parx::each_mut_zip(&mut x[..], &p[..], |xv, pv| *xv += alpha * pv);
        crate::parx::each_mut_zip(&mut r[..], &q[..], |rv, qv| *rv -= alpha * qv);
        rho_prev = rho;
    }
    None
}

/// The direct solve `spsolve(A, b)` of the script's fallback, as a band Cholesky: `A` is symmetric
/// positive definite with half bandwidth `bw` (two grid rows).
fn band_solve(a: &Csr, b: &[f64], bw: usize) -> Vec<f64> {
    let n = b.len();
    // l[i * (bw + 1) + k] holds L[i][i - bw + k]
    let w = bw + 1;
    let mut l = vec![0f64; n * w];
    for r in 0..n {
        for jj in a.ptr[r]..a.ptr[r + 1] {
            let c = a.col[jj];
            if c <= r {
                l[r * w + (c + bw - r)] = a.val[jj];
            }
        }
    }
    for i in 0..n {
        let j0 = i.saturating_sub(bw);
        for j in j0..=i {
            let mut s = l[i * w + (j + bw - i)];
            let k0 = j0.max(j.saturating_sub(bw));
            for k in k0..j {
                s -= l[i * w + (k + bw - i)] * l[j * w + (k + bw - j)];
            }
            l[i * w + (j + bw - i)] = if j == i { s.max(f64::MIN_POSITIVE).sqrt() } else { s / l[j * w + bw] };
        }
    }
    let mut y = b.to_vec();
    for i in 0..n {
        let mut s = y[i];
        for k in i.saturating_sub(bw)..i {
            s -= l[i * w + (k + bw - i)] * y[k];
        }
        y[i] = s / l[i * w + bw];
    }
    for i in (0..n).rev() {
        let mut s = y[i];
        for k in i + 1..(i + bw + 1).min(n) {
            s -= l[k * w + (i + bw - k)] * y[k];
        }
        y[i] = s / l[i * w + bw];
    }
    y
}

/// `NoxCore.membrane_solve_channel` with the sky mask of a frame that has no painted mask.
fn membrane(img: &[f32], w: usize, h: usize, variance: &[f32], stiffness: f64, aggression: f64) -> Vec<f64> {
    use astrot_cv::fops::resize_area;
    let scale = (50.0 / w.max(h) as f64).min(1.0);
    let (hg, wg) = ((h as f64 * scale) as usize, (w as f64 * scale) as usize);
    let y_raw = resize_area(img, w, h, wg, hg);
    let ones = vec![1f32; w * h];
    let m_small = resize_area(&ones, w, h, wg, hg);
    let m_bin: Vec<f32> = m_small.iter().map(|v| if *v > 0.999 { 1.0 } else { 0.0 }).collect();
    let mut m_raw = vec![0f32; m_bin.len()];
    astrot_cv::morph::morph_32f(&m_bin, &mut m_raw, wg, hg, 1, 3, 1, true);
    let (py, px) = ((hg as f64 * 0.10) as usize, (wg as f64 * 0.10) as usize);
    let y_pad = replicate(&y_raw, wg, hg, py, px);
    let m_pad = replicate(&m_raw, wg, hg, py, px);
    let v_pad = replicate(variance, wg, hg, py, px);
    let (hp, wp) = (hg + 2 * py, wg + 2 * px);
    let lam = 10f64.powf((stiffness - 1.0) * 1.66 + 0.7);
    let mut w_flat: Vec<f32> = v_pad.iter().zip(&m_pad).map(|(v, m)| v * m).collect();
    let mut z: Vec<f64> = vec![0.0; hp * wp];
    let p_base = 10f64.powf(-3.0 - (aggression / 40.0));
    for i in 0..10 {
        let w_eps: Vec<f32> = w_flat.iter().map(|v| v + 1e-6f32).collect();
        let a = Csr::build(hp, wp, &w_eps, lam);
        let b: Vec<f64> = w_flat.iter().zip(&y_pad).map(|(w, y)| f64::from(w * y)).collect();
        let z_prev = z.clone();
        z = cg(&a, &b, z).unwrap_or_else(|| band_solve(&a, &b, 2 * wp));
        let diffs: Vec<f64> = z.iter().zip(&z_prev).map(|(a, b)| (a - b).abs()).collect();
        let diff = (0.0 + np::pairwise_sum64(&diffs)) / diffs.len() as f64;
        let p_curr = (p_base / 10f64.powi(i.min(4))) as f32;
        w_flat = (0..hp * wp)
            .map(|k| {
                let dyn_w = if f64::from(y_pad[k]) - z[k] > 0.0 { p_curr } else { 1.0 };
                dyn_w * v_pad[k] * m_pad[k]
            })
            .collect();
        if i > 2 && diff < 1e-4 {
            break;
        }
    }
    let crop: Vec<f64> = (0..hg).flat_map(|r| z[(r + py) * wp + px..(r + py) * wp + px + wg].iter().copied()).collect();
    resize_cubic_f64(&crop, wg, hg, w, h)
}

// ---- stars --------------------------------------------------------------------------------

/// `parse_lst` of Nox (15 columns).
fn parse_list(text: &str) -> Vec<[f64; 8]> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() < 15 {
                return None;
            }
            let n = |i: usize| p[i].parse::<f64>().ok();
            Some([n(5)?, n(6)?, n(7)?, n(8)?, n(2)?, n(3)?, n(11)?, n(13)?])
        })
        .collect()
}

/// `build_star_mask_from_lst` of Nox: the Gaussian of every star inside its protection radius.
fn star_mask(stars: &[[f64; 8]], w: usize, h: usize) -> Option<Vec<f32>> {
    if stars.is_empty() {
        return None;
    }
    let mut mask = vec![0f32; w * h];
    // The highest of the stars that cover a pixel does not depend on their order: a band of rows for
    // each core, with the stars that reach it.
    const BAND: usize = 64;
    crate::parx::chunks_mut_enum(&mut mask, w * BAND, |k, band| {
        let (top, bottom) = ((k * BAND) as i64, (k * BAND + band.len() / w) as i64);
        for s in stars {
            let [x, y, fx, fy, b, a, angle, mag] = *s;
            let fwhm = (fx + fy) / 2.0;
            let mut r = 1.8 * fwhm;
            if b.min(a) / b.max(a) < 0.3 {
                r *= 1.3;
            }
            if mag < -3.0 {
                r *= 1.4;
            }
            let r = r.max(3.0);
            let (cx, cy) = (x.round_ties_even() as i64, y.round_ties_even() as i64);
            let rad = (r + 2.0) as i64;
            let (y0, y1) = ((cy - rad).max(top), (cy + rad + 1).min(bottom));
            let (x0, x1) = ((cx - rad).max(0), (cx + rad + 1).min(w as i64));
            if y0 >= y1 || x0 >= x1 {
                continue;
            }
            let theta = angle * (std::f64::consts::PI / 180.0);
            let (c, sn) = (theta.cos(), theta.sin());
            let (sx, sy) = (fx / 2.355, fy / 2.355);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let (dx, dy) = ((xx - cx) as f64, (yy - cy) as f64);
                    let (u, v) = ((dx * c - dy * sn) / sx, (dx * sn + dy * c) / sy);
                    let g = (-0.5 * (u * u + v * v)).exp() as f32;
                    let at = &mut band[(yy - top) as usize * w + xx as usize];
                    *at = at.max(g);
                }
            }
        }
    });
    let mx = crate::parx::extremes(&mask).1.max(0.0);
    if mx > 0.0 {
        crate::parx::each_mut(&mut mask[..], |v| {
            *v /= mx;
        });
    }
    Some(mask)
}

// ---- the worker ---------------------------------------------------------------------------

/// `NoxCore.normalize_input_img` of a floating point frame.
fn normalize_input(planes: &mut [Vec<f32>], w: usize, h: usize) {
    if !planes.iter().any(|p| crate::parx::any(p, |v| v.is_finite())) {
        return;
    }
    let vmax = f64::from(planes.iter().map(|p| crate::parx::extremes(p).1).fold(f32::NEG_INFINITY, f32::max));
    if vmax <= 2.0 {
        return;
    }
    if vmax <= 10.0 {
        // The outlier guard on every 8th row and column (`np.nanpercentile(img[::8, ::8], 99.99)`).
        let sub: Vec<f32> = (0..h)
            .step_by(8)
            .flat_map(|r| (0..w).step_by(8).map(move |c| r * w + c))
            .flat_map(|i| planes.iter().map(move |p| p[i]))
            .filter(|v| !v.is_nan())
            .collect();
        if !sub.is_empty() && np::percentile32(&sub, 99.99) <= 2.0 {
            return;
        }
    }
    let div = if vmax <= 255.0 { 255.0f32 } else { 65535.0f32 };
    for p in planes.iter_mut() {
        crate::parx::each_mut(p, |v| *v /= div);
    }
}

/// `NoxWorker.run`: the corrected frame and the gradient model.
pub fn nox(planes: &[Vec<f32>], w: usize, h: usize, p: &NoxParams, list_text: Option<&str>) -> Vec<Vec<f32>> {
    let stars = list_text.map(parse_list).unwrap_or_default();
    let (mask, fwhm) = if stars.is_empty() {
        (None, 4.0)
    } else {
        let f: Vec<f64> = stars.iter().map(|s| (s[2] + s[3]) / 2.0).collect();
        let med = np::median64(&f);
        (star_mask(&stars, w, h), if med < 1.0 { 1.0 } else { med })
    };
    let star_mask = if p.automask { mask } else { None };
    let scale = (50.0 / w.max(h) as f64).min(1.0);
    let (hg, wg) = (((h as f64 * scale) as usize).max(5), ((w as f64 * scale) as usize).max(5));
    let master: Vec<f32> = if planes.len() == 3 {
        crate::parx::collect_range(w * h, |i| planes[0][i].max(planes[1][i]).max(planes[2][i]))
    } else {
        planes[0].clone()
    };
    let mut vmap = pyramid_variance(&master, w, h, wg, hg, fwhm);
    if let Some(sm) = &star_mask {
        let small = astrot_cv::fops::resize_area(sm, w, h, wg, hg);
        let bin: Vec<f32> = small.iter().map(|v| if *v > 0.01 { 1.0 } else { 0.0 }).collect();
        let mut dil = vec![0f32; bin.len()];
        astrot_cv::morph::morph_32f(&bin, &mut dil, wg, hg, 1, 3, 1, false);
        for (v, d) in vmap.iter_mut().zip(&dil) {
            *v *= 1.0 - d;
        }
    }
    if !p.automask {
        vmap = vec![1.0; vmap.len()];
    }
    // every channel has a membrane of its own
    let models: Vec<Vec<f64>> = crate::parx::tasks(planes, |ch| membrane(ch, w, h, &vmap, p.stiffness, p.aggression as f64));
    const TARGET_FLOOR: f64 = 0.001;
    let sample =
        |v: &[f32]| -> Vec<f32> { (0..h).step_by(5).flat_map(|r| (0..w).step_by(5).map(move |c| r * w + c)).map(|i| v[i]).collect() };
    if planes.len() == 3 {
        let mut corrected: Vec<Vec<f32>> =
            planes.iter().zip(&models).map(|(ch, m)| crate::parx::collect_range(ch.len().min(m.len()), |i| ch[i] - m[i] as f32)).collect();
        let floors: Vec<f64> = crate::parx::tasks(&corrected, |c| f64::from(np::percentile32(&sample(c), 0.1)));
        let min_floor = floors.iter().copied().fold(f64::INFINITY, f64::min);
        let offset = if min_floor < TARGET_FLOOR { TARGET_FLOOR - min_floor } else { 0.0 };
        for c in corrected.iter_mut() {
            crate::parx::each_mut(&mut c[..], |v| {
                *v = (*v + offset as f32).clamp(0.0, 1.0);
            });
        }
        corrected
    } else {
        let corrected: Vec<f64> =
            crate::parx::collect_range(planes[0].len().min(models[0].len()), |i| f64::from(planes[0][i]) - models[0][i]);
        let s: Vec<f64> = (0..h).step_by(5).flat_map(|r| (0..w).step_by(5).map(move |c| r * w + c)).map(|i| corrected[i]).collect();
        let floor = np::percentile64(&s, 0.1);
        let offset = if floor < TARGET_FLOOR { TARGET_FLOOR - floor } else { 0.0 };
        vec![crate::parx::map_collect(&corrected[..], |v| ((v + offset).clamp(0.0, 1.0)) as f32)]
    }
}

pub(crate) fn exec_nox(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: NoxParams = de(p)?;
    // the background is measured on a copy of 1024 pixels at most, which must keep both its sides
    let img = e.image()?;
    let (short, long) = (img.width().min(img.height()), img.width().max(img.height()));
    if short < 8 || short * 1024 < long {
        return Err(Error::param("image", "the image is too small"));
    }
    let mut messages = vec!["VeraLux: Measuring PSF for Physics Engine...".to_string()];
    let list_text = if !params.star_list.trim().is_empty() {
        let path = e.resolve(params.star_list.trim());
        Some(astrot_core::textfile::read(&path).map_err(|err| Error::io(&path, err))?)
    } else {
        let base = std::env::temp_dir().join(format!("astrot_nox_{}", std::process::id()));
        let base_s = base.to_string_lossy().replace('\\', "/");
        let found = e.exec_line(&format!("findstar \"-out={base_s}\""));
        let _ = e.exec_line("clearstar");
        found?;
        let text = std::fs::read_to_string(&base).ok();
        let _ = std::fs::remove_file(&base);
        text
    };
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let mut planes: Vec<Vec<f32>> = (0..if c >= 3 { 3 } else { 1 }).map(|k| crate::parx::copied(&img.data()[k * n..(k + 1) * n])).collect();
    normalize_input(&mut planes, w, h);
    let out = nox(&planes, w, h, &params, list_text.as_deref());
    let res = img.with_data(w, h, out.len(), crate::parx::concat(&out))?;
    *e.image_mut()? = res;
    messages.push(format!("VeraLux Nox applied: stiffness {:.2}, rejection {}%.", params.stiffness, params.aggression));
    Ok(Outcome { messages, ..Outcome::default() })
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_nox",
        aliases: &["nox"],
        usage: "veralux_nox [-aggression=50] [-stiffness=2.0] [-no_automask] [-stars=list.lst]",
        summary: "VeraLux Nox: gradient removal by a weighted thin membrane on a coarse grid, with star veto and linked pedestal",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_nox,
        exec: |e, p| crate::commands::border::without(e, p, exec_nox),
        params: &[],
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_second_difference_matrix_is_symmetric_pentadiagonal() {
        let m = dtd(6);
        assert_eq!(m[0], [0.0, 0.0, 1.0, -2.0, 1.0]);
        assert_eq!(m[2], [1.0, -4.0, 6.0, -4.0, 1.0]);
        assert_eq!(m[5], [1.0, -2.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn ddot_matches_the_plain_sum_on_short_vectors() {
        let x = [1.0, 2.0, 3.0];
        assert_eq!(astrot_cv::linalg::ddot(&x, &x), 14.0);
    }
}
