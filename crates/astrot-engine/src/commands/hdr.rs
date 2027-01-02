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

use std::path::Path;

use astrot_core::{CardValue, Error, Image, Result};
use astrot_stats::robust::quickmedian_f32;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// `NOISE_BLOCK`.
const NOISE_BLOCK: usize = 16;
/// `FIT_MAX_SAMPLES`.
const FIT_MAX_SAMPLES: usize = 2_000_000;
/// `FIT_MIN_SAMPLES`.
const FIT_MIN_SAMPLES: usize = 500;
/// `FIT_LOW_SIGMA`, the lower bound of the fit window, above the background.
const FIT_LOW_SIGMA: f64 = 5.0;
/// `SAT_LEVEL`, the fraction of each channel maximum considered saturated.
const SAT_LEVEL: f64 = 0.95;
/// `FIT_HIGH`, the upper bound of the fit window as a fraction of the saturation level.
const FIT_HIGH: f64 = 0.85;
/// `TUKEY_C`.
const TUKEY_C: f64 = 4.685;
/// `DEFICIT_SIGMA`, the significance of a deficit against the shorter exposure.
const DEFICIT_SIGMA: f64 = 5.0;
/// `DEFICIT_LEVEL`, deficits are only looked for above this fraction of the maximum.
const DEFICIT_LEVEL: f64 = 0.5;
/// `REJECT_SIGMA`.
const REJECT_SIGMA: f64 = 5.0;
/// `RATIO_WARN`.
const RATIO_WARN: f64 = 0.1;
/// `HDR_DEFAULT_FEATHER`.
const HDR_DEFAULT_FEATHER: i64 = 4;

/// Canonical parameters of `hdr`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct HdrParams {
    /// The FITS images to compose, at least two.
    pub(crate) files: Vec<String>,
    /// `struct hdr_params::feather`: growth and transition width of the saturation masks.
    pub(crate) feather: i64,
    /// The file the result is written to, instead of becoming the current image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) out: Option<String>,
}

fn parse_hdr(args: &[String]) -> Result<Value> {
    let mut p = HdrParams { files: Vec::new(), feather: HDR_DEFAULT_FEATHER, out: None };
    for a in args {
        if let Some(v) = a.strip_prefix("-feather=") {
            let n: i64 = v.parse().map_err(|_| Error::param("-feather", format!("Invalid argument to {a}, aborting.")))?;
            if !(0..=100).contains(&n) {
                return Err(Error::param("-feather", format!("Invalid argument to {a}, aborting.")));
            }
            p.feather = n;
        } else if let Some(v) = a.strip_prefix("-out=") {
            if v.is_empty() {
                return Err(Error::param("-out", format!("Missing argument to {a}, aborting.")));
            }
            p.out = Some(v.to_string());
        } else if a.starts_with('-') {
            return Err(Error::param("arguments", format!("Invalid argument {a}")));
        } else {
            p.files.push(a.clone());
        }
    }
    if p.files.len() < 2 {
        return Err(Error::param("arguments", "HDR composition needs at least two images"));
    }
    ser(&p)
}

/// One input of the composition (`hdr_img`).
struct HdrImage {
    name: String,
    planes: Vec<Vec<f32>>,
    exposure: f64,
    /// Exposure times ISO when available, used for ordering and ratios (`eff`).
    eff: f64,
    signal: f64,
    bg: [f64; 3],
    max: [f64; 3],
    sat: [f64; 3],
    /// `variance = s2 + k * max(x - bg, 0)`.
    s2: [f64; 3],
    k: [f64; 3],
    /// `y = a * x + b`, in units of the longest exposure.
    a: f64,
    b: [f64; 3],
    /// `x = c * x_prev + d`, against the previous (longer) image.
    c: f64,
    d: [f64; 3],
    mask: Vec<u8>,
    /// Validity weight in [0, 1], `None` means always valid.
    h: Option<Vec<f32>>,
    /// The empty pixels around the frame, which count for nothing.
    empty: Option<Vec<bool>>,
}

/// `sampled_median`: the median of at most a million evenly spaced samples.
fn sampled_median(x: &[f32]) -> f64 {
    let n = x.len();
    if n == 0 {
        return 0.0;
    }
    let stride = if n > 1_000_000 { n / 1_000_000 } else { 1 };
    let mut tmp: Vec<f32> = x.iter().step_by(stride).copied().collect();
    quickmedian_f32(&mut tmp)
}

/// `channel_stats`: the background, the maximum and the summed signal of every channel.
fn channel_stats(im: &mut HdrImage, nch: usize, npix: usize) {
    im.signal = 0.0;
    let found = crate::parx::task_range(nch, |ch| {
        let x = &im.planes[ch];
        let mut sum = 0.0f64;
        let mut mx = f32::NEG_INFINITY;
        for &v in x.iter().take(npix) {
            sum += f64::from(v);
            if v > mx {
                mx = v;
            }
        }
        let bg = match &im.empty {
            Some(empty) => sampled_median(&crate::parx::gather(&x[..npix], |i, v| (!empty[i]).then_some(*v))),
            None => sampled_median(&x[..npix]),
        };
        (bg, mx, sum)
    });
    for (ch, (bg, mx, sum)) in found.into_iter().enumerate() {
        im.bg[ch] = bg;
        im.max[ch] = f64::from(mx);
        im.signal += sum / npix as f64 - im.bg[ch];
    }
}

/// `fit_noise_model`: a robust weighted fit of `variance = s2 + k * (mean - bg)`.
fn fit_noise_model(u: &[f64], v: &[f64], s2_out: &mut f64, k_out: &mut f64) {
    let ng = u.len();
    let nlow = (ng / 4).max(1);
    let mut tmp: Vec<f32> = v[..nlow].iter().map(|&x| x as f32).collect();
    let mut s2 = quickmedian_f32(&mut tmp);
    let mut k = 0.0f64;
    for it in 0..30 {
        let (mut sw, mut swu, mut swv, mut swuu, mut swuv) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for g in 0..ng {
            let pred = s2 + k * u[g];
            if pred <= 0.0 {
                continue;
            }
            if it > 0 && (v[g] / pred - 1.0).abs() > 1.0 {
                continue;
            }
            let w = 1.0 / (pred * pred);
            sw += w;
            swu += w * u[g];
            swv += w * v[g];
            swuu += w * u[g] * u[g];
            swuv += w * u[g] * v[g];
        }
        let det = sw * swuu - swu * swu;
        if sw <= 0.0 {
            break;
        }
        let mut nk = if det > 0.0 { (sw * swuv - swu * swv) / det } else { 0.0 };
        let ns2;
        if nk < 0.0 {
            nk = 0.0;
            ns2 = swv / sw;
        } else {
            ns2 = (swv - nk * swu) / sw;
        }
        let done = (ns2 - s2).abs() <= 1e-6 * s2.abs() && (nk - k).abs() <= 1e-6 * k.abs() + 1e-15;
        s2 = ns2;
        k = nk;
        if done {
            break;
        }
    }
    if s2 <= 0.0 {
        s2 = f64::INFINITY;
        for &vv in v.iter() {
            if vv > 0.0 && vv < s2 {
                s2 = vv;
            }
        }
        if !s2.is_finite() {
            s2 = 1e-12;
        }
    }
    *s2_out = s2;
    *k_out = k;
}

/// `estimate_noise`: the Poisson-Gaussian model of one channel, from the local variances of a
/// 3x3 high-pass residual over 16x16 blocks grouped by their local mean.
fn estimate_noise(im: &mut HdrImage, ch: usize, rx: usize, ry: usize) {
    let sat = im.sat[ch] as f32;
    im.s2[ch] = 1e-12;
    im.k[ch] = 0.0;
    let (bw, bh) = ((rx.saturating_sub(2)) / NOISE_BLOCK, (ry.saturating_sub(2)) / NOISE_BLOCK);
    let nb = bw * bh;
    if nb < 16 {
        return;
    }
    let x = &im.planes[ch];
    // (mu, var), var < 0 = invalid
    let of_block = |b: usize| -> (f32, f32) {
        let x0 = 1 + (b % bw) * NOISE_BLOCK;
        let y0 = 1 + (b / bw) * NOISE_BLOCK;
        let mut d = [0.0f32; NOISE_BLOCK * NOISE_BLOCK];
        let mut n = 0usize;
        let mut sum = 0.0f64;
        let mut valid = true;
        if im
            .empty
            .as_ref()
            .is_some_and(|e| (y0 - 1..=y0 + NOISE_BLOCK).any(|y| e[y * rx + x0 - 1..=y * rx + x0 + NOISE_BLOCK].contains(&true)))
        {
            return (0.0, -1.0);
        }
        'outer: for yy in y0..y0 + NOISE_BLOCK {
            for xx in x0..x0 + NOISE_BLOCK {
                let c = x[yy * rx + xx];
                if c >= sat {
                    valid = false;
                    break 'outer;
                }
                let s9 = x[(yy - 1) * rx + xx - 1]
                    + x[(yy - 1) * rx + xx]
                    + x[(yy - 1) * rx + xx + 1]
                    + x[yy * rx + xx - 1]
                    + c
                    + x[yy * rx + xx + 1]
                    + x[(yy + 1) * rx + xx - 1]
                    + x[(yy + 1) * rx + xx]
                    + x[(yy + 1) * rx + xx + 1];
                d[n] = c - s9 / 9.0;
                n += 1;
                sum += f64::from(c);
            }
        }
        if !valid || n == 0 {
            return (0.0, -1.0);
        }
        let med = quickmedian_f32(&mut d[..n]) as f32;
        d[..n].iter_mut().for_each(|v| *v = (*v - med).abs());
        // the 3x3 high-pass keeps 8/9 of the variance of white noise
        let mad = 1.4826 * quickmedian_f32(&mut d[..n]);
        ((sum / n as f64) as f32, (mad * mad * 9.0 / 8.0) as f32)
    };
    let blocks: Vec<(f32, f32)> = crate::parx::task_range(bh, |j| (j * bw..(j + 1) * bw).map(of_block).collect::<Vec<_>>()).concat();

    let valid: Vec<(f32, f32)> = blocks.iter().copied().filter(|b| b.1 >= 0.0).collect();
    if valid.len() < 16 {
        return;
    }
    let mut sorted = valid;
    crate::parx::sort_stable(&mut sorted[..], |a, b| a.0.total_cmp(&b.0));

    let gsize = (sorted.len() / 256).max(32);
    let mut ng = sorted.len() / gsize;
    if ng < 1 {
        ng = 1;
    }
    let mut u = Vec::with_capacity(ng);
    let mut v = Vec::with_capacity(ng);
    for g in 0..ng {
        let group = &sorted[g * gsize..((g + 1) * gsize).min(sorted.len())];
        let mut vars: Vec<f32> = crate::parx::map_collect(group, |b| b.1);
        crate::parx::sort_total(&mut vars[..]);
        // lower quartile: blocks with real structure only inflate the variance
        v.push(f64::from(vars[vars.len() / 4]));
        u.push((f64::from(group[group.len() / 2].0) - im.bg[ch]).max(0.0));
    }
    fit_noise_model(&u, &v, &mut im.s2[ch], &mut im.k[ch]);
}

/// `dilate_line`: a binary dilation of one line by `r` samples, with a sliding count.
fn dilate_line(get: &dyn Fn(usize) -> u8, out: &mut [u8], n: usize, r: usize) {
    let mut count = 0i64;
    for i in 0..r.min(n) {
        count += i64::from(get(i) != 0);
    }
    for (i, slot) in out.iter_mut().enumerate().take(n) {
        if i + r < n {
            count += i64::from(get(i + r) != 0);
        }
        if i > r {
            count -= i64::from(get(i - r - 1) != 0);
        }
        *slot = u8::from(count > 0);
    }
}

/// `dilate_mask`: the mask grown by `r` pixels, in place.
fn dilate_mask(mask: &mut [u8], rx: usize, ry: usize, r: usize) {
    if r == 0 {
        return;
    }
    let mut tmp = mask.to_vec();
    crate::parx::chunks_mut_enum(&mut tmp, rx, |y, out| {
        let row = &mask[y * rx..(y + 1) * rx];
        dilate_line(&|i: usize| row[i], out, rx, r);
    });
    let columns = crate::parx::task_range(rx, |x| {
        let mut out = vec![0u8; ry];
        dilate_line(&|i: usize| tmp[i * rx + x], &mut out, ry, r);
        out
    });
    crate::parx::chunks_mut_enum(&mut mask[..rx * ry], rx, |y, row| {
        for (v, column) in row.iter_mut().zip(&columns) {
            *v = column[y];
        }
    });
}

/// `box_blur`: a separable box blur of radius `r`, in place.
fn box_blur(f: &mut [f32], rx: usize, ry: usize, r: usize) {
    if r == 0 || rx == 0 || ry == 0 {
        return;
    }
    let mut tmp = vec![0.0f32; rx * ry];
    crate::parx::chunks_mut_enum(&mut tmp, rx, |y, dst_row| {
        let row = &f[y * rx..(y + 1) * rx];
        let mut sum = 0.0f64;
        let mut count = 0i64;
        for &v in row.iter().take(r.min(rx)) {
            sum += f64::from(v);
            count += 1;
        }
        for (i, slot) in dst_row.iter_mut().enumerate() {
            if i + r < rx {
                sum += f64::from(row[i + r]);
                count += 1;
            }
            if i as isize - r as isize > 0 {
                sum -= f64::from(row[i - r - 1]);
                count -= 1;
            }
            *slot = (sum / count as f64) as f32;
        }
    });
    // Transpose -> horizontal blur (which is vertical blur on original) -> transpose back.
    let mut tmp_t = vec![0.0f32; rx * ry];
    crate::parx::chunks_mut_enum(&mut tmp_t, ry, |x, col| {
        for y in 0..ry {
            col[y] = tmp[y * rx + x];
        }
    });
    let mut out_t = vec![0.0f32; rx * ry];
    crate::parx::chunks_mut_enum(&mut out_t, ry, |x, dst_col| {
        let col = &tmp_t[x * ry..(x + 1) * ry];
        let mut sum = 0.0f64;
        let mut count = 0i64;
        for &v in col.iter().take(r.min(ry)) {
            sum += f64::from(v);
            count += 1;
        }
        for (i, slot) in dst_col.iter_mut().enumerate() {
            if i + r < ry {
                sum += f64::from(col[i + r]);
                count += 1;
            }
            if i as isize - r as isize > 0 {
                sum -= f64::from(col[i - r - 1]);
                count -= 1;
            }
            *slot = (sum / count as f64) as f32;
        }
    });
    crate::parx::chunks_mut_enum(&mut f[..rx * ry], rx, |y, dst_row| {
        for (x, slot) in dst_row.iter_mut().enumerate() {
            *slot = out_t[x * ry + y];
        }
    });
}

/// `feather_mask`: the mask grown by `r` pixels, then smoothed over `r` pixels so that the
/// originally masked pixels keep a null weight.
fn feather_mask(mask: &mut [u8], rx: usize, ry: usize, r: usize) -> Vec<f32> {
    let mut grown = mask.to_vec();
    dilate_mask(&mut grown, rx, ry, r);
    let mut h: Vec<f32> = crate::parx::map_collect(&grown[..], |&m| if m != 0 { 1.0 } else { 0.0 });
    let r1 = r.div_ceil(2);
    let r2 = r / 2;
    box_blur(&mut h, rx, ry, r1);
    box_blur(&mut h, rx, ry, r2);
    crate::parx::each_mut(&mut (h)[..], |v| {
        *v = 1.0 - *v;
    });
    h
}

/// The median of the values of the pixels of one channel of the selection.
fn channel_median(v: &[f32], of: &[u32]) -> f32 {
    let mut tmp: Vec<f32> = crate::parx::map_collect(of, |&i| v[i as usize]);
    if tmp.is_empty() {
        return 0.0;
    }
    quickmedian_f32(&mut tmp) as f32
}

/// `fit_pair`: robust fit of `S = c * L + d_ch` on the pixels where `L` is well exposed.
/// Regressing the short exposure on the long one keeps the fit unbiased: the selection is made
/// on the regressor, which is also the less noisy.
fn fit_pair(l: &HdrImage, s: &HdrImage, excl: &[u8], nch: usize, npix: usize, c0: f64) -> Option<(f64, [f64; 3], usize)> {
    let stride = npix / FIT_MAX_SAMPLES + 1;
    let mut lo = [0.0f64; 3];
    let mut hi = [0.0f64; 3];
    for ch in 0..nch {
        lo[ch] = l.bg[ch] + FIT_LOW_SIGMA * l.s2[ch].sqrt();
        hi[ch] = FIT_HIGH * l.sat[ch];
    }
    // the samples of a block of pixels, the blocks in their order
    const TOGETHER: usize = 4096;
    let looked = npix.div_ceil(stride);
    let pairs = crate::parx::gather_rows(looked.div_ceil(TOGETHER), TOGETHER * nch, |block, out: &mut Vec<(f32, f32, u8)>| {
        for p in (block * TOGETHER..((block + 1) * TOGETHER).min(looked)).map(|k| k * stride) {
            if excl.get(p).copied().unwrap_or(0) == 0 {
                for ch in 0..nch {
                    let lv = l.planes[ch][p];
                    if f64::from(lv) > lo[ch] && f64::from(lv) < hi[ch] {
                        out.push((lv, s.planes[ch][p], ch as u8));
                    }
                }
            }
        }
    });
    let xs: Vec<f32> = crate::parx::map_collect(&pairs, |p| p.0);
    let ys: Vec<f32> = crate::parx::map_collect(&pairs, |p| p.1);
    let chan: Vec<u8> = crate::parx::map_collect(&pairs, |p| p.2);
    drop(pairs);
    let n = xs.len();
    if n < FIT_MIN_SAMPLES {
        return None;
    }
    // where the samples of each channel are
    let of: Vec<Vec<u32>> =
        crate::parx::task_range(nch, |ch| crate::parx::gather(&chan, |i, c| (usize::from(*c) == ch).then_some(i as u32)));

    let mut c = c0;
    let mut d = [0.0f64; 3];
    if c <= 0.0 {
        let mut ratios: Vec<f32> = crate::parx::collect_range(n, |i| {
            let ch = usize::from(chan[i]);
            ((f64::from(ys[i]) - s.bg[ch]) / (f64::from(xs[i]) - l.bg[ch])) as f32
        });
        c = quickmedian_f32(&mut ratios);
    }
    let level: Vec<f32> = crate::parx::collect_range(n, |i| ys[i] - (c as f32) * xs[i]);
    for (slot, median) in d.iter_mut().zip(crate::parx::tasks(&of, |of| channel_median(&level, of))) {
        *slot = f64::from(median);
    }
    drop(level);

    let mut w = vec![0.0f32; n];
    for it in 0..50 {
        let mut scale = [0.0f64; 3];
        crate::parx::each_mut_enum(&mut w[..n], |i, w_at| {
            (*w_at) = (f64::from(ys[i]) - (c * f64::from(xs[i]) + d[usize::from(chan[i])])).abs() as f32;
        });
        for (slot, median) in scale.iter_mut().zip(crate::parx::tasks(&of, |of| channel_median(&w, of))) {
            *slot = 1.4826 * f64::from(median);
            if *slot <= 0.0 {
                *slot = 1e-9;
            }
        }
        crate::parx::each_mut_enum(&mut w[..n], |i, w_at| {
            let rr = f64::from(*w_at) / (TUKEY_C * scale[usize::from(chan[i])]);
            *w_at = if rr < 1.0 { ((1.0 - rr * rr) * (1.0 - rr * rr)) as f32 } else { 0.0 };
        });
        // the sums of a channel run over its own samples, in their order
        let sums = crate::parx::tasks(&of, |of| {
            let (mut sw, mut sx, mut sy) = (0.0f64, 0.0f64, 0.0f64);
            for i in of.iter().map(|i| *i as usize) {
                let wf = f64::from(w[i]);
                sw += wf;
                sx += wf * f64::from(xs[i]);
                sy += wf * f64::from(ys[i]);
            }
            (sw, sx, sy)
        });
        let (mut xm, mut ym) = ([0.0f64; 3], [0.0f64; 3]);
        for (ch, &(sw, sx, sy)) in sums.iter().enumerate() {
            if sw <= 0.0 {
                return None;
            }
            xm[ch] = sx / sw;
            ym[ch] = sy / sw;
        }
        let (mut num, mut den) = (0.0f64, 0.0f64);
        for i in 0..n {
            let ch = usize::from(chan[i]);
            let dx = f64::from(xs[i]) - xm[ch];
            let wf = f64::from(w[i]);
            num += wf * dx * (f64::from(ys[i]) - ym[ch]);
            den += wf * dx * dx;
        }
        if den <= 0.0 {
            return None;
        }
        let nc = num / den;
        for ch in 0..nch {
            d[ch] = ym[ch] - nc * xm[ch];
        }
        let done = (nc - c).abs() <= 1e-7 * c.abs();
        c = nc;
        if done && it > 0 {
            break;
        }
    }
    if c <= 0.0 || !c.is_finite() {
        return None;
    }
    let nused = crate::parx::count(&w, |&v| v > 0.0);
    if nused < FIT_MIN_SAMPLES {
        return None;
    }
    Some((c, d, nused))
}

/// `var_model`.
fn var_model(im: &HdrImage, ch: usize, x: f64) -> f64 {
    im.s2[ch] + im.k[ch] * (x - im.bg[ch]).max(0.0)
}

/// `flag_deficits`: pixels of a longer exposure fall short of what the next shorter exposure
/// predicts when they are saturated, non-linear or bloomed.
fn flag_deficits(l: &mut HdrImage, s: &HdrImage, nch: usize, npix: usize) {
    let l_planes = &l.planes;
    let l_max = &l.max;
    let l_s2 = &l.s2;
    let l_k = &l.k;
    let l_bg = &l.bg;
    let l_var = |ch: usize, x: f64| l_s2[ch] + l_k[ch] * (x - l_bg[ch]).max(0.0);
    crate::parx::each_mut_enum(&mut l.mask[..npix], |p, m| {
        if *m != 0 || s.empty.as_ref().is_some_and(|e| e[p]) {
            return;
        }
        for ch in 0..nch {
            let xs = f64::from(s.planes[ch][p]);
            let pred = (xs - s.d[ch]) / s.c;
            if pred < DEFICIT_LEVEL * l_max[ch] {
                continue;
            }
            let v = l_var(ch, pred) + var_model(s, ch, xs) / (s.c * s.c);
            if f64::from(l_planes[ch][p]) - pred < -DEFICIT_SIGMA * v.sqrt() {
                *m = 1;
                break;
            }
        }
    });
}

/// `sensitivity_factors`: relative sensitivity of each image, in ADU per unit of exposure time.
/// The `GAIN` keyword has vendor-specific units and is never converted: only the e-/ADU value
/// can account for different gains.
fn sensitivity_factors(images: &[Image], messages: &mut Vec<String>) -> (bool, Vec<f64>) {
    let cvf = |i: usize| images[i].meta.get_f64("CVF").filter(|v| *v > 0.0);
    let iso = |i: usize| images[i].meta.get_f64("ISO_SPEED").filter(|v| *v > 0.0);
    let gain = |i: usize| images[i].meta.get_f64("GAIN");
    let all_cvf = (0..images.len()).all(|i| cvf(i).is_some());
    let same_cvf = all_cvf && (1..images.len()).all(|i| cvf(i) == cvf(0));
    let mut gains_differ = false;
    if let Some(g0) = gain(0) {
        gains_differ = (1..images.len()).any(|i| gain(i).is_some_and(|g| (g - g0).abs() > f64::EPSILON));
    }
    let all_iso = (0..images.len()).all(|i| iso(i).is_some());
    if all_cvf && !(gains_differ && same_cvf) {
        if gains_differ {
            messages.push("Images taken with different gains: using their e-/ADU values".into());
        }
        return (true, crate::parx::collect_range(images.len(), |i| 1.0 / cvf(i).unwrap_or(1.0)));
    }
    if !gains_differ {
        return (true, crate::parx::collect_range(images.len(), |i| if all_iso { iso(i).unwrap_or(1.0) } else { 1.0 }));
    }
    messages.push(
        "Images taken with different gains and without usable e-/ADU values: images are ordered by signal level \
         and the exposure ratios rely on the measurements only"
            .into(),
    );
    (false, vec![1.0; images.len()])
}

fn exec_hdr(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: HdrParams = de(v)?;
    if p.files.len() < 2 {
        return Err(Error::param("arguments", "HDR composition needs at least two images"));
    }
    let mut messages = Vec::new();
    let paths: Vec<_> = p.files.iter().map(|f| e.image_path(f)).collect();
    if let Some(k) = paths.iter().position(|path| !path.is_file()) {
        return Err(Error::param("file", format!("{} is not a FITS image", p.files[k])));
    }
    let images = crate::parx::tasks(&paths, |path| astrot_io::load(path)).into_iter().collect::<Result<Vec<_>>>()?;
    let (rx, ry, nch) = (images[0].width(), images[0].height(), images[0].channels());
    for (i, img) in images.iter().enumerate() {
        if img.width() != rx || img.height() != ry || img.channels() != nch {
            return Err(Error::param(
                "file",
                format!("HDR composition: all images must have the same size and number of channels ({} differs)", p.files[i]),
            ));
        }
    }
    if nch > 3 {
        return Err(Error::param("file", "HDR composition works on mono or color images"));
    }
    let npix = rx * ry;

    let mut known = images.iter().all(|img| img.meta.exposure().unwrap_or(0.0) > 0.0);
    let mut ims: Vec<HdrImage> = crate::parx::task_range(images.len(), |i| {
        let img = &images[i];
        let exposure = img.meta.exposure().unwrap_or(0.0);
        let planes: Vec<Vec<f32>> = crate::parx::task_range(nch, |c| crate::parx::copied(img.plane(c).unwrap_or(&[])));
        let mut im = HdrImage {
            name: Path::new(&p.files[i]).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            planes,
            exposure,
            eff: 0.0,
            signal: 0.0,
            bg: [0.0; 3],
            max: [0.0; 3],
            sat: [0.0; 3],
            s2: [1e-12; 3],
            k: [0.0; 3],
            a: 1.0,
            b: [0.0; 3],
            c: 1.0,
            d: [0.0; 3],
            mask: vec![0; npix],
            h: None,
            empty: astrot_core::empty_border(rx, ry, |px| (0..nch).all(|ch| img.plane(ch).is_some_and(|v| v[px] == 0.0))),
        };
        channel_stats(&mut im, nch, npix);
        im
    });
    if !known {
        messages.push("Exposure time missing from at least one header: images are ordered by signal level".into());
    } else {
        let (ok, factor) = sensitivity_factors(&images, &mut messages);
        known = ok;
        crate::parx::each_mut_enum(&mut (ims)[..], |i, im| {
            im.eff = if known { im.exposure * factor[i] } else { 0.0 };
        });
    }
    // `cmp_hdr_img`: decreasing eff, ties by decreasing signal.
    crate::parx::sort_stable(&mut ims[..], |a, b| b.eff.total_cmp(&a.eff).then(b.signal.total_cmp(&a.signal)));

    crate::parx::each_task(&mut ims, |im| {
        for ch in 0..nch {
            im.sat[ch] = SAT_LEVEL * im.max[ch];
            estimate_noise(im, ch, rx, ry);
        }
    });
    for (i, im) in ims.iter().enumerate() {
        let mut noise = 0.0f64;
        let mut k = 0.0f64;
        for ch in 0..nch {
            noise += im.s2[ch].sqrt() / nch as f64;
            k += im.k[ch] / nch as f64;
        }
        if im.exposure > 0.0 {
            messages.push(format!(
                "HDR input {}: {}, exposure {} s, noise {:.3e}, shot-noise factor {:.3e}",
                i + 1,
                im.name,
                im.exposure,
                noise,
                k
            ));
        } else {
            messages.push(format!("HDR input {}: {}, unknown exposure, noise {:.3e}, shot-noise factor {:.3e}", i + 1, im.name, noise, k));
        }
    }

    // the shortest exposure is the last resort and is never masked
    for i in 0..ims.len() - 1 {
        ims[i].mask =
            crate::parx::collect_range(npix, |px| u8::from((0..nch).any(|ch| f64::from(ims[i].planes[ch][px]) >= ims[i].sat[ch])));
    }

    ims[0].a = 1.0;
    for i in 1..ims.len() {
        let (c0, s_bg, l_bg) = {
            let l = &ims[i - 1];
            let s = &ims[i];
            (if known { s.eff / l.eff } else { 0.0 }, s.bg, l.bg)
        };
        let mut excl = ims[i - 1].mask.clone();
        dilate_mask(&mut excl, rx, ry, p.feather.max(1) as usize);
        if let Some(empty) = &ims[i].empty {
            crate::parx::each_mut_enum(&mut excl[..], |px, m| *m |= u8::from(empty[px]));
        }
        let fit = {
            let (l, s) = (&ims[i - 1], &ims[i]);
            fit_pair(l, s, &excl, nch, npix, c0)
        };
        match fit {
            Some((c, d, nused)) => {
                ims[i].c = c;
                ims[i].d = d;
                if known {
                    messages.push(format!(
                        "Exposure ratio {} / {}: {:.4} measured on {} pixels, {:.4} from headers",
                        ims[i - 1].name,
                        ims[i].name,
                        1.0 / c,
                        nused,
                        1.0 / c0
                    ));
                    if (c / c0 - 1.0).abs() > RATIO_WARN {
                        messages.push(format!(
                            "The measured ratio differs from the header ratio by more than {}%: check the exposure \
                             times, gains and sky transparency",
                            (RATIO_WARN * 100.0) as i32
                        ));
                    }
                } else {
                    messages.push(format!(
                        "Exposure ratio {} / {}: {:.4} measured on {} pixels",
                        ims[i - 1].name,
                        ims[i].name,
                        1.0 / c,
                        nused
                    ));
                }
            }
            None => {
                if !known {
                    return Err(Error::param(
                        "hdr",
                        format!(
                            "HDR composition: not enough well exposed pixels in common between {} and {} to measure \
                             their exposure ratio",
                            ims[i - 1].name,
                            ims[i].name
                        ),
                    ));
                }
                messages.push(format!(
                    "Not enough well exposed pixels in common between {} and {}, using the header exposure ratio and \
                     the background levels",
                    ims[i - 1].name,
                    ims[i].name
                ));
                ims[i].c = c0;
                for ch in 0..nch {
                    ims[i].d[ch] = s_bg[ch] - c0 * l_bg[ch];
                }
            }
        }
        let (l_a, l_b) = (ims[i - 1].a, ims[i - 1].b);
        let (c, d) = (ims[i].c, ims[i].d);
        ims[i].a = l_a / c;
        for ch in 0..nch {
            ims[i].b[ch] = l_b[ch] - l_a * d[ch] / c;
        }
    }

    for i in 0..ims.len() - 1 {
        // the deficit check reads the next (shorter) image and writes the current mask
        let (before, after) = ims.split_at_mut(i + 1);
        let l = &mut before[i];
        let s = &after[0];
        flag_deficits(l, s, nch, npix);
        let nmasked = crate::parx::count(&l.mask, |m| *m != 0);
        messages.push(format!("{}: {nmasked} pixels ({:.3}%) saturated or non-linear", l.name, 100.0 * nmasked as f64 / npix as f64));
        let mut mask = l.mask.clone();
        l.h = Some(feather_mask(&mut mask, rx, ry, p.feather.max(0) as usize));
        l.mask = mask;
    }

    for im in &mut ims {
        if let Some(empty) = &im.empty {
            let h = im.h.get_or_insert_with(|| vec![1.0; npix]);
            crate::parx::each_mut_enum(&mut h[..], |px, v| {
                if empty[px] {
                    *v = 0.0;
                }
            });
        }
    }

    // merging: two passes, the weights of the second one come from the estimated radiance
    let mut out = vec![0.0f32; npix * nch];
    crate::parx::chunks_mut_enum(&mut out, rx, |line, row| {
        let (ch, y) = (line / ry, line % ry);
        {
            for (x, slot) in row.iter_mut().enumerate() {
                let px = y * rx + x;
                let mut num = 0.0f64;
                let mut den = 0.0f64;
                for im in &ims {
                    let hw = im.h.as_ref().map_or(1.0, |h| f64::from(h[px]));
                    if hw <= 0.0 {
                        continue;
                    }
                    let y = im.a * f64::from(im.planes[ch][px]) + im.b[ch];
                    let w = hw / (im.a * im.a * im.s2[ch].max(1e-12));
                    num += w * y;
                    den += w;
                }
                let y0 = if den > 0.0 { num / den } else { 0.0 };
                num = 0.0;
                den = 0.0;
                for im in &ims {
                    let hw = im.h.as_ref().map_or(1.0, |h| f64::from(h[px]));
                    if hw <= 0.0 {
                        continue;
                    }
                    let a = im.a;
                    let y = a * f64::from(im.planes[ch][px]) + im.b[ch];
                    let v = a * a * var_model(im, ch, (y0 - im.b[ch]) / a).max(1e-12);
                    if (y - y0).abs() > REJECT_SIGMA * v.sqrt() {
                        continue;
                    }
                    num += hw / v * y;
                    den += hw / v;
                }
                let yf = if den > 0.0 { (num / den) as f32 } else { y0 as f32 };
                *slot = yf;
            }
        }
    });
    let highest = |line: usize| out[line * rx..(line + 1) * rx].iter().fold(0.0f32, |m, v| if *v > m { *v } else { m });
    let maxv = crate::parx::task_range(ry * nch, highest).into_iter().fold(0.0f32, f32::max);
    if maxv <= 0.0 {
        return Err(Error::param("hdr", "HDR composition: empty result"));
    }
    let norm = 1.0 / maxv;
    crate::parx::each_mut(&mut (out)[..], |v| {
        *v = (*v * norm).max(0.0);
    });

    let mut composed = Image::from_planar(rx, ry, nch, out)?;
    // the header of the first image: its solution, its optics, its profile
    composed.meta = images[0].meta.clone();
    composed.meta.source_format = None;
    composed.meta.remove("DATAMAX");
    composed.meta.remove("DATAMIN");
    // the frames and the time of every image are in the result
    let total = |key: &str| images.iter().map(|img| img.meta.get_f64(key)).sum::<Option<f64>>();
    if let (Some(frames), Some(time)) = (total("STACKCNT"), total("LIVETIME")) {
        composed.meta.set("STACKCNT", CardValue::Int(frames as i64), "Stack frames");
        composed.meta.set("LIVETIME", CardValue::Real(time), "[s] Exposure time after deadtime correction");
    }
    let mut tags = Vec::new();
    for im in &ims {
        if im.exposure > 0.0 {
            tags.push(format!("{}s", im.exposure));
        } else {
            tags.push("?s".to_string());
        }
    }
    let history = format!("HDR composition of {}", tags.join(" "));
    let exposure = if ims[0].exposure > 0.0 { ims[0].exposure / f64::from(maxv) } else { 0.0 };
    if exposure > 0.0 {
        composed.meta.set("EXPTIME", CardValue::Real(exposure), "[s] Exposure time");
    }
    composed.meta.history.push(history);
    messages.push(if exposure > 0.0 {
        format!(
            "HDR composition done: dynamic range extended by a factor {:.1}, equivalent exposure {:.1} s",
            ims[ims.len() - 1].a,
            exposure
        )
    } else {
        format!("HDR composition done: dynamic range extended by a factor {:.1}", ims[ims.len() - 1].a)
    });
    if let Some(out) = &p.out {
        let mut path = e.resolve(out);
        if astrot_io::FileFormat::from_extension(path.extension().and_then(|x| x.to_str()).unwrap_or_default()).is_none() {
            path = e.resolve(&format!("{out}.{}", e.fits_ext));
        }
        astrot_io::save(&path, &composed, &astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() })?;
        messages.push(format!("Saving FITS: file {}, {nch} layer(s), {rx}x{ry} pixels, 32 bits", path.display()));
    } else {
        e.image = Some(composed);
    }
    Ok(Outcome { messages, data: Some(json!({ "images": ims.len(), "max": maxv })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "hdr",
        aliases: &[],
        usage: "hdr file1 file2 [file3 ...] [-feather=value] [-out=file]",
        summary: "Compose images of different exposure times into one with an extended dynamic range",
        origins: &[Origin::Engine],
        needs_image: false,
        records_history: false,
        parse: parse_hdr,
        exec: exec_hdr,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("astrot_hdr_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    /// A synthetic pair: the "long" frame is saturated above 0.9, the "short" one covers the
    /// whole range at a tenth of the level.
    fn pair(d: &std::path::Path) -> (String, String) {
        let (w, h) = (64usize, 32usize);
        let mut long = Image::filled(w, h, 1, 0.0).expect("the frame");
        let mut short = Image::filled(w, h, 1, 0.0).expect("the frame");
        for y in 0..h {
            for x in 0..w {
                let v = (x + y) as f32 / (w + h) as f32;
                long.set(x, y, 0, v);
                short.set(x, y, 0, v * 0.1);
            }
        }
        long.meta.set("EXPTIME", CardValue::Real(100.0), "");
        short.meta.set("EXPTIME", CardValue::Real(10.0), "");
        let a = d.join("long.fit");
        let b = d.join("short.fit");
        astrot_io::save(&a, &long, &astrot_io::SaveOptions::default()).expect("the long frame");
        astrot_io::save(&b, &short, &astrot_io::SaveOptions::default()).expect("the short frame");
        (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned())
    }

    #[test]
    fn the_widgets_follow_the_reference() {
        let p: HdrParams = de(&parse_hdr(&w(&["a.fit", "b.fit"])).expect("the defaults")).expect("deserialize");
        assert_eq!((p.files.len(), p.feather), (2, 4));
        let p: HdrParams = de(&parse_hdr(&w(&["a.fit", "b.fit", "c.fit", "-feather=0"])).expect("the options")).expect("deserialize");
        assert_eq!((p.files.len(), p.feather), (3, 0));
        assert!(parse_hdr(&w(&["a.fit"])).is_err());
        assert!(parse_hdr(&w(&["a.fit", "b.fit", "-feather=200"])).is_err());
        assert!(parse_hdr(&w(&["a.fit", "b.fit", "-bogus"])).is_err());
    }

    /// The composition is written over the session image and reports its inputs.
    #[test]
    fn the_composition_replaces_the_image() {
        let d = dir("run");
        let (long, short) = pair(&d);
        let mut e = Engine::new();
        e.cwd = d.clone();
        let out = e.exec_line(&format!("hdr {long} {short}")).expect("the composition");
        assert!(out.messages.iter().any(|m| m.starts_with("HDR input 1:")), "{:?}", out.messages);
        assert!(out.messages.iter().any(|m| m.contains("HDR composition done")), "{:?}", out.messages);
        let img = e.image.as_ref().expect("the composed image");
        assert_eq!((img.width(), img.height()), (64, 32));
        // The result is normalised to [0, 1] and keeps the shape of the ramp.
        let data = img.plane(0).expect("the plane");
        assert!(data.iter().all(|&v| (0.0..=1.0).contains(&v)), "values outside [0, 1]");
        assert!(data[0] < data[data.len() - 1], "the ramp is not increasing");
        // with -out= the same pixels go to the file and the current image stays
        let shown = data.to_vec();
        e.image = None;
        e.exec_line(&format!("hdr {long} {short} -out=merged")).expect("the composition in a file");
        assert!(e.image.is_none());
        assert_eq!(astrot_io::load(d.join("merged.fit")).expect("the file").data(), &shown[..]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A single image and a missing file are refused.
    #[test]
    fn the_inputs_are_checked() {
        let d = dir("check");
        let (long, short) = pair(&d);
        let mut e = Engine::new();
        e.cwd = d.clone();
        assert!(e.exec_line(&format!("hdr {long}")).is_err());
        // the names can come without their extension
        let bare = long.strip_suffix(".fit").expect("a FITS name");
        assert!(e.exec_line(&format!("hdr {bare} {}", short.strip_suffix(".fit").expect("a FITS name"))).is_ok());
        let err = e.exec_line(&format!("hdr {long} missing.fit")).expect_err("missing").to_string();
        assert!(err.contains("is not a FITS image"), "{err}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
