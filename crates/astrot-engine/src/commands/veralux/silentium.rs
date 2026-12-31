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
// This file is derived from the VeraLux Silentium script
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! VeraLux Silentium: `SilentiumCore.apply_noise_reduction` as `process_full_resolution` runs it.
//! The lightness (Lab, or the mean of the channels) is split by a four-level stationary wavelet
//! transform (Daubechies 2) and its details are soft-thresholded against a noise map, protected
//! by an edge map gated by the signal probability, pushed in the shadows by the Shadow Smoothness
//! and modulated by the seeing of the stars the engine's `findstar` lists; the chrominance goes through
//! the same engine. Frames larger than 2500 px are processed in tiles of 2048 px.

use astrot_core::{Error, Image, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use super::np;
use super::swt::{self, Plane};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The controls of the window (slider units, `SilentiumDefaults`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SilentiumParams {
    /// Noise Intensity (the label shows it divided by 50, "Log S").
    pub intensity: i64,
    /// Detail Guard, percent.
    pub detail_guard: i64,
    /// Chroma Strength, percent.
    pub chroma_strength: i64,
    /// Shadow Smoothness, percent.
    pub deep_smooth: i64,
    pub adaptive_noise: bool,
    /// Chroma denoise in Lab (off: the luminance only).
    pub enable_chroma: bool,
    /// Protect the stars `findstar` lists.
    pub use_stars: bool,
    /// No star protection when the star mask is weak (a starless frame).
    pub auto_starless: bool,
    /// A star list of the engine (`list.lst`) to use instead of running `findstar`.
    pub star_list: String,
}

impl Default for SilentiumParams {
    fn default() -> Self {
        Self {
            intensity: 25,
            detail_guard: 50,
            chroma_strength: 30,
            deep_smooth: 10,
            adaptive_noise: true,
            enable_chroma: true,
            use_stars: true,
            auto_starless: true,
            star_list: String::new(),
        }
    }
}

pub(crate) fn parse_silentium(args: &[String]) -> Result<Value> {
    let mut p = SilentiumParams::default();
    for a in args {
        let int = |v: &str, name: &str| -> Result<i64> { Ok(words::num(v, name)?.round() as i64) };
        if let Some(v) = a.strip_prefix("-intensity=") {
            p.intensity = int(v, "intensity")?;
        } else if let Some(v) = a.strip_prefix("-guard=") {
            p.detail_guard = int(v, "guard")?;
        } else if let Some(v) = a.strip_prefix("-chroma=") {
            p.chroma_strength = int(v, "chroma")?;
        } else if let Some(v) = a.strip_prefix("-shadow=") {
            p.deep_smooth = int(v, "shadow")?;
        } else if let Some(v) = a.strip_prefix("-stars=") {
            p.star_list = v.into();
        } else if a == "-no_adaptive" {
            p.adaptive_noise = false;
        } else if a == "-luma" {
            p.enable_chroma = false;
        } else if a == "-no_stars" {
            p.use_stars = false;
        } else if a == "-no_auto_starless" {
            p.auto_starless = false;
        } else {
            return Err(Error::param("veralux_silentium", format!("unknown option `{a}`")));
        }
    }
    ser(&p)
}

fn plane32(w: usize, h: usize, v: Vec<f32>) -> Plane<f32> {
    Plane { w, h, v }
}

// ---- colour ------------------------------------------------------------------------------

// The sRGB matrices of the script, kept digit for digit.
#[allow(clippy::excessive_precision)]
const M: [[f32; 3]; 3] = [[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.1191920, 0.9503041]];
#[allow(clippy::excessive_precision)]
const M_INV: [[f32; 3]; 3] = [[3.2404542, -1.5371385, -0.4985314], [-0.9692660, 1.8760108, 0.0415560], [0.0556434, -0.2040259, 1.0572252]];

/// `np.einsum('ij,jhw->ihw', M, x)`: `(m0 r + m1 g) + m2 b` in single precision.
fn einsum(m: &[[f32; 3]; 3], x: &[Vec<f32>]) -> Vec<Vec<f32>> {
    m.iter().map(|row| crate::parx::collect_range(x[0].len(), |i| row[0] * x[0][i] + row[1] * x[1][i] + row[2] * x[2][i])).collect()
}

/// `ColorSpace.rgb_to_lab`.
fn rgb_to_lab(rgb: &[Vec<f32>]) -> Vec<Vec<f32>> {
    let xyz = einsum(&M, rgb);
    let (eps, kappa) = (0.008856f32, 903.3f32);
    let f = |t: f32| if t > eps { t.cbrt() } else { (kappa * t + 16.0) / 116.0 };
    let n = xyz[0].len();
    let (mut l, mut a, mut b) = (vec![0f32; n], vec![0f32; n], vec![0f32; n]);
    crate::parx::each_mut_enum3(&mut l[..], &mut a[..], &mut b[..], |i, l, a, b| {
        let fx = f(xyz[0][i] / 0.95047);
        let fy = f(xyz[1][i] / 1.0);
        let fz = f(xyz[2][i] / 1.08883);
        *l = 116.0 * fy - 16.0;
        *a = 500.0 * (fx - fy);
        *b = 200.0 * (fy - fz);
    });
    vec![l, a, b]
}

/// `ColorSpace.lab_to_rgb`.
fn lab_to_rgb(lab: &[Vec<f32>]) -> Vec<Vec<f32>> {
    let (eps, kappa) = (0.008856f32, 903.3f32);
    let finv = |t: f32| {
        let t3 = t.powf(3.0);
        if t3 > eps { t3 } else { (116.0 * t - 16.0) / kappa }
    };
    let n = lab[0].len();
    let mut xyz = vec![vec![0f32; n], vec![0f32; n], vec![0f32; n]];
    if let [x, y, z] = &mut xyz[..] {
        crate::parx::each_mut_enum3(&mut x[..], &mut y[..], &mut z[..], |i, x, y, z| {
            let fy = (lab[0][i] + 16.0) / 116.0;
            let fx = lab[1][i] / 500.0 + fy;
            let fz = fy - lab[2][i] / 200.0;
            *x = 0.95047f32 * finv(fx);
            *y = 1.0f32 * finv(fy);
            *z = 1.08883f32 * finv(fz);
        });
    }
    einsum(&M_INV, &xyz)
}

// ---- statistics and maps -----------------------------------------------------------------

/// `SilentiumCore.estimate_noise_map`: the robust sigma of the darker half of each 64 px block.
fn estimate_noise_map(ch: &Plane<f32>) -> Vec<f32> {
    const BLOCK: usize = 64;
    let (w, h) = (ch.w, ch.h);
    let mut map = vec![0f32; w * h];
    if w > 0 && h > 0 {
        let fill_band = |(by, band): (usize, &mut [f32])| {
            let y = by * BLOCK;
            let y2 = (y + BLOCK).min(h);
            let bh = y2 - y;
            let mut patch = Vec::with_capacity(BLOCK * BLOCK);
            for x in (0..w).step_by(BLOCK) {
                let x2 = (x + BLOCK).min(w);
                patch.clear();
                for r in y..y2 {
                    patch.extend_from_slice(&ch.v[r * w + x..r * w + x2]);
                }
                let q = np::percentile32(&patch, 50.0);
                let mut bg: Vec<f32> = patch.iter().copied().filter(|v| *v <= q).collect();
                if bg.len() < 16 {
                    bg.clone_from(&patch);
                }
                let med = np::median32(&bg);
                let dev: Vec<f32> = bg.iter().map(|v| (v - med).abs()).collect();
                let mad = np::median32(&dev);
                let sigma = if mad > 0.0 { 1.4826f32 * mad } else { np::std32(&bg) };
                for dr in 0..bh {
                    band[dr * w + x..dr * w + x2].fill(sigma);
                }
            }
        };
        if w * h >= crate::parx::MIN_LEN {
            map.par_chunks_mut(w * BLOCK).enumerate().for_each(fill_band);
        } else {
            map.chunks_mut(w * BLOCK).enumerate().for_each(fill_band);
        }
    }
    if crate::parx::any(&map, |v| *v <= 0.0) {
        let positive: Vec<f32> = crate::parx::gather(&map, |_, v| (*v > 0.0).then_some(*v));
        let fill = if positive.is_empty() { 1e-6f32 } else { np::median32(&positive) };
        crate::parx::each_mut(&mut map[..], |v| {
            if *v <= 0.0 {
                *v = fill;
            }
        });
    }
    map
}

/// `SilentiumCore.compute_signal_probability`: a ramp from 1 to 3.5 robust sigmas above the
/// median (0 on the background, 1 on safe signal).
fn signal_probability(ch: &[f32]) -> Vec<f32> {
    let med = f64::from(np::median32(ch));
    let dev = crate::parx::map_collect(ch, |v| (v - med as f32).abs());
    let mad = f64::from(np::median32(&dev));
    let sigma = if mad > 0.0 { 1.4826 * mad } else { 1e-6 };
    let low = med + 1.0 * sigma;
    let high = med + 3.5 * sigma;
    let mut diff = high - low;
    if diff < 1e-9 {
        diff = 1e-9;
    }
    let (low, diff) = (low as f32, diff as f32);
    crate::parx::map_collect(ch, |v| ((v - low) / diff).clamp(0.0, 1.0))
}

/// `SilentiumCore._auto_stretch_proxy`: the engine's auto-stretch of one channel (the transfer
/// function runs in double precision, its midtone being a NumPy double).
fn auto_stretch_proxy(img: &[f32]) -> Vec<f32> {
    let median = f64::from(np::median32(img));
    let dev: Vec<f32> = crate::parx::map_collect(img, |v| (v - median as f32).abs());
    let mut mad = f64::from(np::median32(&dev)) * 1.4826;
    if mad == 0.0 {
        mad = 0.001;
    }
    let candidate = median + -2.8 * mad;
    let shadows = if candidate > 0.0 { candidate } else { 0.0 };
    let highlights = 1.0;
    let x = ((median - shadows) / (highlights - shadows + 1e-9)).clamp(0.0, 1.0);
    let y = 0.25;
    let midtones = if x == 0.5 || x == y {
        0.5
    } else {
        let num = x * (y - 1.0);
        let den = 2.0 * x * y - x - y;
        if den == 0.0 { 0.5 } else { num / den }
    };
    let m = midtones.clamp(0.01, 0.99);
    let (sh, span) = (shadows as f32, (highlights - shadows + 1e-9) as f32);
    crate::parx::map_collect(img, |v| {
        let n = f64::from(((v - sh) / span).clamp(0.0, 1.0));
        let r = ((m - 1.0) * n) / ((2.0 * m - 1.0) * n - m);
        let r = if r.is_nan() || r == f64::NEG_INFINITY {
            0.0
        } else if r == f64::INFINITY {
            1.0
        } else {
            r
        };
        r as f32
    })
}

/// `scipy.signal.convolve2d(x, k, mode='same', boundary='symm')` of a 3 x 3 kernel, in single
/// precision with the order of SciPy's loop.
fn convolve3(x: &Plane<f32>, k: &[[f32; 3]; 3]) -> Vec<f32> {
    let (w, h) = (x.w as i64, x.h as i64);
    let sym = |p: i64, n: i64| {
        if p < 0 {
            -p - 1
        } else if p >= n {
            2 * n - 1 - p
        } else {
            p
        }
    };
    let mut out = vec![0f32; x.v.len()];
    if x.w > 0 && x.h > 0 {
        crate::parx::chunks_exact_mut_enum(&mut out, x.w, |ru, row| {
            let r = ru as i64;
            for (cu, slot) in row.iter_mut().enumerate() {
                let c = cu as i64;
                let mut s = 0f32;
                for t in (0..9).rev() {
                    let (dy, dx) = (t / 3, t % 3);
                    let kk = k[2 - dy as usize][2 - dx as usize];
                    let v = x.v[(sym(r + dy - 1, h) * w + sym(c + dx - 1, w)) as usize];
                    s += kk * v;
                }
                *slot = s;
            }
        });
    }
    out
}

/// `SilentiumCore.compute_edge_map`: the Sobel magnitude of the stretched lightness, scaled by
/// its 98th percentile and thickened by a 2 x 2 maximum.
fn edge_map(l: &Plane<f32>) -> Vec<f32> {
    let st = plane32(l.w, l.h, auto_stretch_proxy(&l.v));
    let kx = [[-1.0f32, 0.0, 1.0], [-2.0, 0.0, 2.0], [-1.0, 0.0, 1.0]];
    let ky = [[-1.0f32, -2.0, -1.0], [0.0, 0.0, 0.0], [1.0, 2.0, 1.0]];
    let (gx, gy) = rayon::join(|| convolve3(&st, &kx), || convolve3(&st, &ky));
    let mut mag: Vec<f32> = crate::parx::collect_range(gx.len(), |i| (gx[i] * gx[i] + gy[i] * gy[i]).sqrt());
    let mx = np::percentile32(&mag, 98.0);
    let mx = if mx <= 1e-9f32 { 1e-9f32 } else { mx };
    crate::parx::each_mut(&mut mag[..], |v| *v = (*v / mx).clamp(0.0, 1.0));
    let (w, h) = (l.w, l.h);
    let mut out = vec![0f32; w * h];
    let back = |p: usize| if p == 0 { 0 } else { p - 1 };
    if w > 0 {
        crate::parx::chunks_mut_enum(&mut out, w, |r, out_row| {
            let r0 = back(r);
            for (c, slot) in out_row.iter_mut().enumerate() {
                let c0 = back(c);
                *slot = mag[r0 * w + c0].max(mag[r0 * w + c]).max(mag[r * w + c0]).max(mag[r * w + c]);
            }
        });
    }
    out
}

// ---- stars --------------------------------------------------------------------------------

/// One line of a star list of the engine.
struct ListStar {
    x: f64,
    y: f64,
    fwhmx: f64,
    fwhmy: f64,
    b: f64,
    a: f64,
    angle: f64,
    full: bool,
}

/// The data lines of a `.lst` file, as `parse_lst` (9 columns) and `build_star_mask_from_lst`
/// (15 columns) read them.
fn read_list(text: &str) -> (usize, Vec<ListStar>) {
    let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).collect();
    let stars = lines
        .iter()
        .filter_map(|l| {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() < 9 {
                return None;
            }
            let num = |i: usize| p.get(i).and_then(|s| s.parse::<f64>().ok());
            Some(ListStar {
                x: num(5)?,
                y: num(6)?,
                fwhmx: num(7)?,
                fwhmy: num(8)?,
                b: num(2).unwrap_or(0.0),
                a: num(3).unwrap_or(0.0),
                angle: num(11).unwrap_or(0.0),
                full: p.len() >= 15 && num(2).is_some() && num(3).is_some() && num(11).is_some() && num(13).is_some(),
            })
        })
        .collect();
    (lines.len(), stars)
}

/// `build_star_mask_from_lst`: the elliptical Gaussian of every star (4 sigma), normalized.
fn star_mask(list: &(usize, Vec<ListStar>), w: usize, h: usize) -> Option<Vec<f32>> {
    if list.0 < 5 {
        return None;
    }
    let mut mask = vec![0f32; w * h];
    // The highest of the stars that cover a pixel does not depend on their order: a band of rows for
    // each core, with the stars that reach it.
    const BAND: usize = 64;
    crate::parx::chunks_mut_enum(&mut mask, w * BAND, |k, band| {
        let (top, bottom) = ((k * BAND) as i64, (k * BAND + band.len() / w) as i64);
        for s in list.1.iter().filter(|s| s.full) {
            let _ = (s.a, s.b);
            let (cx, cy) = (s.x.round_ties_even() as i64, s.y.round_ties_even() as i64);
            let (rad_x, rad_y) = ((4.0 * s.fwhmx / 2.355) as i64, (4.0 * s.fwhmy / 2.355) as i64);
            let (y0, y1) = ((cy - rad_y).max(top), (cy + rad_y + 1).min(bottom));
            let (x0, x1) = ((cx - rad_x).max(0), (cx + rad_x + 1).min(w as i64));
            if y0 >= y1 || x0 >= x1 {
                continue;
            }
            let theta = s.angle * (std::f64::consts::PI / 180.0);
            let (ct, st) = (theta.cos(), theta.sin());
            let (sx, sy) = (s.fwhmx / 2.355, s.fwhmy / 2.355);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let (dx, dy) = ((xx - cx) as f64, (yy - cy) as f64);
                    let xr = dx * ct - dy * st;
                    let yr = dx * st + dy * ct;
                    let (u, v) = (xr / sx, yr / sy);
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

/// `compute_fwhm_modulation_map`: 4 everywhere on a starless frame, otherwise the local seeing of
/// the stars (double precision once a star has been laid).
fn fwhm_map(list: Option<&(usize, Vec<ListStar>)>, w: usize, h: usize) -> FwhmMap {
    let Some(list) = list else { return FwhmMap::Uniform };
    let Some(mask) = star_mask(list, w, h) else { return FwhmMap::Uniform };
    if crate::parx::extremes(&mask).1 < 0.1 || list.1.is_empty() {
        return FwhmMap::Uniform;
    }
    // Every pixel takes the smallest candidate of all the stars, `fwhm w + 0.1 (1 - w)` with
    // `w = exp(-q^2 / 2)`. Beyond 40 radii `w` is exactly zero in double precision, so the
    // candidate there is exactly 0.1: the exponential runs only within that reach of each star,
    // and a pixel out of the reach of any star takes 0.1 as that star would give it (the minimum
    // is exact and does not depend on the order). A star with a value that is not finite keeps
    // the computation on the whole row.
    struct Star {
        x: f64,
        y: f64,
        fwhm: f64,
        r_inf: f64,
        reach: f64,
        everywhere: bool,
    }
    let stars: Vec<Star> = list
        .1
        .iter()
        .map(|s| {
            let fwhm = (s.fwhmx + s.fwhmy) / 2.0;
            let r_inf = 1.5 * fwhm;
            let everywhere = !(fwhm.is_finite() && r_inf > 0.0 && s.x.is_finite() && s.y.is_finite());
            Star { x: s.x, y: s.y, fwhm, r_inf, reach: 40.0 * r_inf, everywhere }
        })
        .collect();
    let n_stars = stars.len();
    let mut map: Vec<f64> = vec![f64::from(4.0f32); w * h];
    crate::parx::chunks_mut_enum_init(&mut map[..], w, Vec::new, |yy, row, covered: &mut Vec<u32>| {
        covered.clear();
        covered.resize(row.len(), 0);
        for s in &stars {
            let dy = yy as f64 - s.y;
            let (x0, x1) = if s.everywhere {
                (0, row.len())
            } else if dy.abs() >= s.reach {
                continue;
            } else {
                let lo = (s.x - s.reach).floor().max(0.0) as usize;
                let hi = ((s.x + s.reach).ceil() + 1.0).clamp(0.0, row.len() as f64) as usize;
                (lo.min(row.len()), hi)
            };
            for xx in x0..x1 {
                let dx = xx as f64 - s.x;
                let dist = (dx * dx + dy * dy).sqrt();
                let q = dist / s.r_inf;
                let weight = (-0.5 * (q * q)).exp();
                let cand = s.fwhm * weight + 0.1 * (1.0 - weight);
                row[xx] = row[xx].min(cand);
                covered[xx] += 1;
            }
        }
        for (v, &c) in row.iter_mut().zip(covered.iter()) {
            if (c as usize) < n_stars {
                *v = v.min(0.1);
            }
        }
    });
    FwhmMap::Stars(map)
}

enum FwhmMap {
    /// The single precision 4.0 of a starless frame.
    Uniform,
    Stars(Vec<f64>),
}

// ---- multiscale denoise -------------------------------------------------------------------

/// `np.pad(x, ((0, ph), (0, pw)), mode='reflect')` to a multiple of 16.
fn pad<T: Copy + Send + Sync + Default>(v: &[T], w: usize, h: usize) -> (Vec<T>, usize, usize) {
    let (ph, pw) = ((16 - h % 16) % 16, (16 - w % 16) % 16);
    let (nw, nh) = (w + pw, h + ph);
    // NumPy reflects as many times as the pad needs (period 2 (n - 1)).
    let refl = |p: usize, n: usize| {
        if n == 1 {
            return 0;
        }
        let m = p % (2 * (n - 1));
        if m < n { m } else { 2 * (n - 1) - m }
    };
    let mut out = vec![T::default(); nw * nh];
    if nw > 0 && w > 0 && h > 0 {
        crate::parx::chunks_mut_enum(&mut out, nw, |r, row| {
            let rr = refl(r, h);
            let srow = &v[rr * w..(rr + 1) * w];
            for (c, slot) in row.iter_mut().enumerate() {
                *slot = srow[refl(c, w)];
            }
        });
    }
    (out, nw, nh)
}

/// `SilentiumCore.multiscale_denoise`.
#[allow(clippy::too_many_arguments)]
fn multiscale_denoise(
    ch: &Plane<f32>,
    sigma_map: &[f32],
    edge: &[f32],
    intensity: f64,
    detail_guard: f64,
    signal: &[f32],
    deep_smooth: f64,
    is_chroma: bool,
    fwhm: &FwhmMap,
) -> Vec<f32> {
    let (w, h) = (ch.w, ch.h);
    let (padded, pw, ph) = pad(&ch.v, w, h);
    let mut coeffs = swt::swt2(&plane32(pw, ph, padded), 4);
    let base = 4.5 * intensity;
    let layer_weights = [0.60, 0.80, 1.0, 1.0];
    let (pad_sigma, ..) = pad(sigma_map, w, h);
    let (pad_edge, ..) = pad(edge, w, h);
    let (pad_signal, ..) = pad(signal, w, h);
    // pad_sigma *= pad_fwhm (in place, single precision)
    let (pad_fwhm, sigma): (Vec<f64>, Vec<f32>) = match fwhm {
        FwhmMap::Uniform => (vec![4.0; pw * ph], crate::parx::map_collect(&pad_sigma, |s| s * 4.0f32)),
        FwhmMap::Stars(m) => {
            let (pf, ..) = pad(m, w, h);
            let s = crate::parx::collect_range(pad_sigma.len(), |i| (f64::from(pad_sigma[i]) * pf[i]) as f32);
            (pf, s)
        }
    };
    let uniform = matches!(fwhm, FwhmMap::Uniform);
    let n = pw * ph;
    // robust_edge = pad_edge * pad_signal * pad_fwhm ** 1.0
    let guard: Vec<f64> = crate::parx::collect_range(n, |i| {
        let es = pad_edge[i] * pad_signal[i];
        let r = if uniform { f64::from(es * 4.0f32) } else { f64::from(es) * pad_fwhm[i] };
        1.0 + (40.0 * detail_guard) * r
    });
    let boost: Option<Vec<f64>> = (deep_smooth > 0.01).then(|| {
        crate::parx::map_collect(&pad_signal, |s| {
            let gate = (s * 4.0f32).clamp(0.0, 1.0);
            1.0 + (3.0 * deep_smooth) * f64::from(1.0f32 - gate)
        })
    });
    let approx = std::mem::replace(&mut coeffs[0].aa, plane32(0, 0, Vec::new()));
    let details = coeffs.into_iter().enumerate().map(|(i, lvl)| {
        let w_layer = layer_weights[i];
        let level_idx = 4 - i as i32;
        let scale = 2f64.powi(level_idx);
        let degrade = if is_chroma { 1.0 / 2f64.powi(4 - level_idx) } else { 1.0 };
        let thr: Vec<f64> = crate::parx::collect_range(n, |k| {
            let mut t = f64::from(sigma[k]) * base;
            t /= scale.sqrt();
            t *= degrade;
            t *= w_layer;
            t /= guard[k];
            if let Some(b) = &boost {
                t *= b[k];
            }
            t
        });
        let soft = |p: &Plane<f32>| Plane {
            w: p.w,
            h: p.h,
            v: crate::parx::collect_range(p.v.len(), |k| {
                let c = p.v[k];
                let t = thr[k];
                let sign = if c > 0.0 {
                    1.0
                } else if c < 0.0 {
                    -1.0
                } else {
                    0.0
                };
                sign * (f64::from(c.abs()) - t).max(0.0)
            }),
        };
        [soft(&lvl.da), soft(&lvl.ad), soft(&lvl.dd)]
    });
    let rec = swt::iswt2(&approx, details);
    let mut out = vec![0f32; w * h];
    if w > 0 {
        crate::parx::chunks_mut_enum(&mut out, w, |r, row| {
            let srow = &rec.v[r * rec.w..r * rec.w + w];
            for (dst, &v) in row.iter_mut().zip(srow) {
                *dst = v as f32;
            }
        });
    }
    out
}

/// `SilentiumCore._process_chunk` of three planes.
#[allow(clippy::too_many_arguments)]
fn process_chunk(
    img: &[Vec<f32>],
    w: usize,
    h: usize,
    p: &SilentiumParams,
    star_mask: Option<&[f32]>,
    stars: Option<&(usize, Vec<ListStar>)>,
) -> Vec<Vec<f32>> {
    let n = w * h;
    let intensity = (p.intensity as f64 / 100.0).clamp(0.0, 1.0);
    let guard = (p.detail_guard as f64 / 100.0).clamp(0.0, 1.0);
    let chroma = (p.chroma_strength as f64 / 100.0).clamp(0.0, 1.0);
    let deep = (p.deep_smooth as f64 / 100.0).clamp(0.0, 1.0);
    let l_full: Vec<f32> = crate::parx::collect_range(n, |i| (img[0][i] + img[1][i] + img[2][i]) / 3.0);
    // the FWHM map of the stars, the same for every plane of the tile
    let fwhm = fwhm_map(stars, w, h);
    let signal = signal_probability(&l_full);
    let mut out: Vec<Vec<f32>>;
    if p.enable_chroma {
        let lab = rgb_to_lab(img);
        let l_norm = plane32(w, h, crate::parx::map_collect(&lab[0], |v| v / 100.0));
        let sigma_l = if p.adaptive_noise {
            estimate_noise_map(&l_norm)
        } else {
            let med = np::median32(&l_norm.v);
            let dev: Vec<f32> = crate::parx::map_collect(&l_norm.v, |v| (v - med).abs());
            let mad = np::median32(&dev);
            vec![if mad > 0.0 { 1.4826f32 * mad } else { 1e-6f32 }; n]
        };
        let edge = edge_map(&l_norm);
        let l_dn = multiscale_denoise(&l_norm, &sigma_l, &edge, intensity, guard, &signal, deep, false, &fwhm);
        let l_dn: Vec<f32> = crate::parx::map_collect(&l_dn, |v| v.clamp(0.0, 1.0) * 100.0);
        let (a_dn, b_dn) = if chroma > 0.01 {
            let soft_guard = guard * 0.5;
            let run = |c: &Vec<f32>| {
                let pl = plane32(w, h, c.clone());
                let sigma = if p.adaptive_noise { estimate_noise_map(&pl) } else { vec![np::std32(c); n] };
                multiscale_denoise(&pl, &sigma, &edge, chroma, soft_guard, &signal, deep * 0.5, true, &fwhm)
            };
            rayon::join(|| run(&lab[1]), || run(&lab[2]))
        } else {
            (lab[1].clone(), lab[2].clone())
        };
        out = lab_to_rgb(&[l_dn, a_dn, b_dn]);
    } else {
        let l = plane32(w, h, l_full.clone());
        let sigma = if p.adaptive_noise { estimate_noise_map(&l) } else { vec![np::std32(&l_full); n] };
        let edge = edge_map(&l);
        let l_dn = multiscale_denoise(&l, &sigma, &edge, intensity, guard, &signal, deep, false, &fwhm);
        out = (0..3).map(|c| crate::parx::collect_range(n, |i| l_dn[i].clamp(0.0, 1.0) * (img[c][i] / l_full[i].max(1e-8)))).collect();
    }
    if let Some(mask) = star_mask {
        let k = if deep > 0.1 { 1.5f32 } else { 0.7f32 };
        for c in 0..3 {
            crate::parx::each_mut_enum(&mut out[c], |i, o| {
                let alpha = (mask[i] * k).clamp(0.0, 1.0);
                *o = *o * (1.0 - alpha) + img[c][i] * alpha;
            });
        }
    }
    for ch in &mut out {
        crate::parx::each_mut(ch, |v| *v = v.clamp(0.0, 1.0));
    }
    out
}

/// `SilentiumCore.apply_noise_reduction` with the tiles of the full resolution run.
fn apply_noise_reduction(
    img: &[Vec<f32>],
    w: usize,
    h: usize,
    p: &SilentiumParams,
    star_mask: Option<&[f32]>,
    stars: Option<&(usize, Vec<ListStar>)>,
) -> Vec<Vec<f32>> {
    if w.max(h) <= 2500 {
        return process_chunk(img, w, h, p, star_mask, stars);
    }
    const TILE: usize = 2048;
    const PAD: usize = 128;
    let mut out = vec![vec![0f32; w * h]; 3];
    for y in (0..h).step_by(TILE) {
        for x in (0..w).step_by(TILE) {
            let (y0, y1) = (y.saturating_sub(PAD), (y + TILE + PAD).min(h));
            let (x0, x1) = (x.saturating_sub(PAD), (x + TILE + PAD).min(w));
            let (tw, th) = (x1 - x0, y1 - y0);
            let cut = |v: &[f32]| -> Vec<f32> {
                let mut part = vec![0f32; tw * th];
                crate::parx::chunks_mut_enum(&mut part, tw, |r, row| row.copy_from_slice(&v[(y0 + r) * w + x0..(y0 + r) * w + x1]));
                part
            };
            let tile: Vec<Vec<f32>> = img.iter().map(|c| cut(c)).collect();
            let mask = star_mask.map(cut);
            let res = process_chunk(&tile, tw, th, p, mask.as_deref(), stars);
            let (vy, vx) = (y - y0, x - x0);
            let (oh, ow) = (TILE.min(h - y), TILE.min(w - x));
            for c in 0..3 {
                crate::parx::chunks_mut_enum(&mut out[c][y * w..(y + oh) * w], w, |r, row| {
                    row[x..x + ow].copy_from_slice(&res[c][(vy + r) * tw + vx..(vy + r) * tw + vx + ow]);
                });
            }
        }
    }
    out
}

/// `SilentiumCore.normalize_input` of a floating point frame.
fn normalize_input(planes: &mut [Vec<f32>]) {
    let max = planes.iter().map(|p| crate::parx::extremes(p).1).fold(f32::NEG_INFINITY, f32::max);
    if f64::from(max) <= 1.0 + 1e-5 {
        return;
    }
    let div = if f64::from(max) <= 65535.0 { 65535.0f32 } else { max.max(1e-6) };
    for p in planes.iter_mut() {
        crate::parx::each_mut(p, |v| *v /= div);
    }
}

/// Silentium on a frame, with the star list text (`findstar -out`) when stars are protected.
pub fn silentium(img: &Image, p: &SilentiumParams, list_text: Option<&str>) -> Result<Image> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let mut planes: Vec<Vec<f32>> = (0..c.min(3)).map(|k| crate::parx::copied(&img.data()[k * n..(k + 1) * n])).collect();
    normalize_input(&mut planes);
    let rgb: Vec<Vec<f32>> = if planes.len() == 3 { planes } else { vec![planes[0].clone(); 3] };
    let list = list_text.map(read_list);
    let mut mask = if p.use_stars { list.as_ref().and_then(|l| star_mask(l, w, h)) } else { None };
    if p.auto_starless && mask.as_ref().is_some_and(|m| crate::parx::extremes(m).1 < 0.1) {
        mask = None;
    }
    let out = apply_noise_reduction(&rgb, w, h, p, mask.as_deref(), list.as_ref());
    if c < 3 { img.with_data(w, h, 1, out[0].clone()) } else { img.with_data(w, h, 3, crate::parx::concat(&out)) }
}

pub(crate) fn exec_silentium(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: SilentiumParams = de(p)?;
    let mut messages = Vec::new();
    let list_text = if !params.use_stars {
        None
    } else if !params.star_list.trim().is_empty() {
        let path = e.resolve(params.star_list.trim());
        Some(astrot_core::textfile::read(&path).map_err(|err| Error::io(&path, err))?)
    } else {
        // `findstar -out=list` then `clearstar`, as the script asks the engine.
        let base = std::env::temp_dir().join(format!("astrot_silentium_{}", std::process::id()));
        let base_s = base.to_string_lossy().replace('\\', "/");
        messages.push("Silentium: Running 'findstar -out=list'".to_string());
        let found = e.exec_line(&format!("findstar \"-out={base_s}\""));
        let _ = e.exec_line("clearstar");
        found?;
        let path = [base.with_extension("lst"), base.clone()].into_iter().find(|p| p.is_file());
        let text = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        if let Some(p) = path {
            let _ = std::fs::remove_file(p);
        }
        text
    };
    let out = silentium(e.image()?, &params, list_text.as_deref())?;
    *e.image_mut()? = out;
    messages.push("VeraLux Silentium: Noise reduction applied.".to_string());
    Ok(Outcome { messages, ..Outcome::default() })
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_silentium",
        aliases: &["silentium"],
        usage: "veralux_silentium [-intensity=25] [-guard=50] [-chroma=30] [-shadow=10] [-no_adaptive] [-luma] [-no_stars] [-no_auto_starless] [-stars=list.lst]",
        summary: "VeraLux Silentium: stationary wavelet denoiser with signal gating, detail guard and star protection",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_silentium,
        exec: exec_silentium,
        params: &[],
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_star_list_columns_are_read_as_the_script_reads_them() {
        let text = "# 1 stars\n# sigma\n# star#\tlayer\n1\t1\t0.5\t0.6\t-1.00\t10.50\t20.25\t3.10\t2.90\t-1.00\t-1.00\t12.50\t1.000e-03\t-5.20\t0\tGaussian\t0.000000\t0.000000\n";
        let (lines, stars) = read_list(text);
        assert_eq!(lines, 1);
        assert_eq!(stars.len(), 1);
        assert!(stars[0].full && stars[0].x == 10.5 && stars[0].y == 20.25 && stars[0].angle == 12.5);
    }
}
