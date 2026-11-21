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
//
// This file reproduces the behaviour of NumPy, SciPy and Astropy (hosted at
// https://numpy.org, https://scipy.org, https://www.astropy.org), which are
// licensed under BSD-3-Clause.  Original copyright their respective authors.
// -----------------------------------------------------------------------------

#[inline]
fn clip01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn nth(v: &mut [f32], k: usize) -> f32 {
    let (_, x, _) = v.select_nth_unstable_by(k, |a, b| crate::parx::cmp_nan_last(a, b));
    *x
}

/// `np.median` of float32 data (mean of the two central values in float32 for even sizes).
pub fn median_f32(v: &[f32]) -> f32 {
    let n = v.len();
    if n == 0 {
        return f32::NAN;
    }
    let mut t = v.to_vec();
    let hi = nth(&mut t, n / 2);
    if n % 2 == 1 {
        return hi;
    }
    let lo = t[..n / 2].iter().copied().fold(f32::NEG_INFINITY, f32::max);
    (lo + hi) / 2.0
}

/// `np.percentile(a, pct)` (linear method) on a float32 array with the percentile given as a
/// Python number: the virtual index `n q + (1 - q) - 1` in double precision, then the
/// interpolation between the two neighbours in single precision, the weight being a weak scalar,
/// taken from the upper neighbour once the weight reaches one half (`_lerp`).
pub fn percentile_f32(v: &[f32], pct: f64) -> f32 {
    let n = v.len();
    if n == 0 {
        return f32::NAN;
    }
    let mut s = v.to_vec();
    crate::parx::sort_stable(&mut s[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let q = pct / 100.0;
    // `n * q + (1 + q * -1) - 1` of NumPy; the product by -1 is the exact negation.
    let virt = (n as f64 * q + (1.0 + -q)) - 1.0;
    let prev = virt.floor();
    let g = virt - prev;
    let at = |i: f64| s[(i.max(0.0) as usize).min(n - 1)];
    let (a, b) = (at(prev), at(prev + 1.0));
    let d = b - a;
    if g >= 0.5 { b - d * ((1.0 - g) as f32) } else { a + d * (g as f32) }
}

/// `pedestal._prep_float01`: data whose maximum exceeds 5 are divided by it.
pub fn prep_float01(planes: &mut [&mut [f32]]) {
    let mx = planes.iter().flat_map(|p| p.iter()).copied().fold(f32::NEG_INFINITY, f32::max);
    if mx > 5.0 {
        crate::parx::each_mut(&mut (planes)[..], |p| {
            crate::parx::each_mut(&mut (p)[..], |v| {
                *v /= mx;
            });
        });
    }
}

/// Pedestal estimate of `pedestal._pedestal_scalar`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PedestalMode {
    Min,
    Percentile(f64),
    FirstNonzero,
}

fn pedestal_scalar(values: &[f32], mode: PedestalMode) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    match mode {
        PedestalMode::Percentile(p) => percentile_f32(values, p),
        PedestalMode::FirstNonzero => {
            values.iter().copied().filter(|&v| v > 0.0).fold(None, |m: Option<f32>, v| Some(m.map_or(v, |m| m.min(v)))).unwrap_or(0.0)
        }
        PedestalMode::Min => values.iter().copied().fold(f32::INFINITY, f32::min),
    }
}

/// `pedestal.remove_pedestal_array`: returns the subtracted values.
pub fn remove_pedestal(planes: &mut [&mut [f32]], mode: PedestalMode, per_channel: bool) -> Vec<f32> {
    prep_float01(planes);
    let vals: Vec<f32> = if planes.len() == 1 || !per_channel {
        let all: Vec<f32> = planes.iter().flat_map(|p| p.iter().copied()).collect();
        vec![pedestal_scalar(&all, mode); planes.len()]
    } else {
        crate::parx::map_collect(&planes[..], |p| pedestal_scalar(p, mode))
    };
    crate::parx::each_mut_zip(&mut (planes)[..], &(vals)[..], |p, &v| {
        crate::parx::each_mut(&mut (p)[..], |x| {
            *x = clip01(*x - v);
        });
    });
    vals
}

/// `whitebalance.apply_manual_white_balance`.
pub fn white_balance_manual(planes: &mut [&mut [f32]], gains: [f32; 3]) {
    crate::parx::each_mut_zip(&mut (planes)[..], &(gains)[..], |p, g| {
        crate::parx::each_mut(&mut (p)[..], |v| {
            *v = clip01(*v * g);
        });
    });
}

/// `np.mean` over the pixels of one channel of an HxWx3 float32 array: sequential float32
/// accumulation in row-major order, then a float32 division.
fn mean_seq(p: &[f32]) -> f32 {
    let mut s = 0.0f32;
    for &v in p {
        s += v;
    }
    s / p.len() as f32
}

/// `whitebalance.apply_auto_white_balance` (gray world).
pub fn white_balance_auto(planes: &mut [&mut [f32]]) {
    let mut means: Vec<f32> = crate::parx::map_collect(&planes[..], |p| mean_seq(p));
    let overall = ((means[0] + means[1]) + means[2]) / 3.0;
    crate::parx::each_mut(&mut (means)[..], |m| {
        if *m <= 1e-8 {
            *m = 1e-8;
        }
    });
    crate::parx::each_mut_zip(&mut (planes)[..], &(means)[..], |p, m| {
        let scale = overall / m;
        crate::parx::each_mut(&mut (p)[..], |v| {
            *v = clip01(*v * scale);
        });
    });
}

/// `backgroundneutral.background_neutralize_rgb` mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeutralMode {
    Pivot1,
    Offset,
}

/// `backgroundneutral._remove_channel_pedestal`: the minimum of every channel over the whole
/// frame is subtracted from that channel, and the result is clipped to `[0, 1]`. Returns the
/// three pedestals.
pub fn remove_channel_pedestal(planes: &mut [&mut [f32]]) -> Vec<f32> {
    let mins: Vec<f32> = planes
        .iter()
        .map(|p| {
            let m = p.iter().copied().filter(|v| v.is_finite()).fold(f32::INFINITY, f32::min);
            if m.is_finite() { m } else { 0.0 }
        })
        .collect();
    crate::parx::each_mut_zip(&mut (planes)[..], &(mins)[..], |p, &m| {
        crate::parx::each_mut(&mut (p)[..], |v| {
            *v = clip01(*v - m);
        });
    });
    mins
}

/// `backgroundneutral.background_neutralize_rgb`: the medians of the sample rectangle move every
/// channel onto their mean `t`, either by an offset that is capped so that nothing clips, or -
/// with [`NeutralMode::Pivot1`] - by a scaling that keeps `1` fixed, so that the highlights stay
/// where they are. `rect` is `(left, top, width, height)` in pixels and is clamped to the frame.
pub fn background_neutralize(planes: &mut [&mut [f32]], w: usize, h: usize, rect: (i64, i64, i64, i64), mode: NeutralMode, pedestal: bool) {
    if planes.len() < 3 || w == 0 || h == 0 {
        return;
    }
    if pedestal {
        // The pedestal comes off the whole frame first, so the medians below are pedestal free.
        remove_channel_pedestal(planes);
    }
    let (left, top, rw, rh) = rect;
    let x = left.clamp(0, w as i64 - 1) as usize;
    let y = top.clamp(0, h as i64 - 1) as usize;
    let rw = rw.clamp(1, w as i64 - x as i64) as usize;
    let rh = rh.clamp(1, h as i64 - y as i64) as usize;
    let mut m = [0.0f32; 3];
    let mut sample = Vec::with_capacity(rw * rh);
    for (ch, plane) in planes.iter().take(3).enumerate() {
        sample.clear();
        for row in y..y + rh {
            sample.extend_from_slice(&plane[row * w + x..row * w + x + rw]);
        }
        m[ch] = median_f32(&sample);
    }
    let t = (m[0] + m[1] + m[2]) / 3.0;
    let eps = 1e-8f32;
    if mode == NeutralMode::Offset {
        // The offsets are capped by the frame extents, so the shift can never clip a pixel.
        let mut delta = [0.0f32; 3];
        for ch in 0..3 {
            let plane = &*planes[ch];
            let ch_min = plane.iter().copied().fold(f32::INFINITY, f32::min);
            let ch_max = plane.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            delta[ch] = (t - m[ch]).clamp(-ch_min, 1.0 - ch_max);
        }
        for (ch, plane) in planes.iter_mut().take(3).enumerate() {
            crate::parx::each_mut(&mut (plane)[..], |v| {
                *v = clip01(*v + delta[ch]);
            });
        }
        return;
    }
    let mut g = [0.0f32; 3];
    for ch in 0..3 {
        g[ch] = ((1.0 - t) / (1.0 - m[ch]).max(eps)).clamp(0.0, 10.0);
    }
    for (ch, plane) in planes.iter_mut().take(3).enumerate() {
        crate::parx::each_mut(&mut (plane)[..], |v| {
            *v = clip01(1.0 - (1.0 - *v) * g[ch]);
        });
    }
}

/// `starbasedwhitebalance._sample_star_circle_medians`: every star is measured as the median of
/// the pixels inside a circle of `radius` around the rounded centre, channel by channel. Stars
/// whose circle falls outside the frame are dropped, and the index of the star is returned with
/// its sample so the caller can filter its own lists.
pub fn circular_median_samples(planes: &[&[f32]], w: usize, h: usize, centers: &[(f64, f64)], radius: usize) -> Vec<(usize, [f32; 3])> {
    let mut out = Vec::with_capacity(centers.len());
    if planes.len() < 3 {
        return out;
    }
    let r2 = (radius * radius) as i64;
    let mut patch: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for (idx, &(cx, cy)) in centers.iter().enumerate() {
        // `int(round(x))` of Python rounds the halves to even.
        let cx = cx.round_ties_even() as i64;
        let cy = cy.round_ties_even() as i64;
        let x0 = (cx - radius as i64).max(0) as usize;
        let x1 = ((cx + radius as i64 + 1).min(w as i64)).max(0) as usize;
        let y0 = (cy - radius as i64).max(0) as usize;
        let y1 = ((cy + radius as i64 + 1).min(h as i64)).max(0) as usize;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        for p in &mut patch {
            p.clear();
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as i64 - cx;
                let dy = y as i64 - cy;
                if dx * dx + dy * dy > r2 {
                    continue;
                }
                for (ch, p) in patch.iter_mut().enumerate() {
                    p.push(planes[ch][y * w + x]);
                }
            }
        }
        if patch[0].is_empty() {
            continue;
        }
        let med = [median_f32(&patch[0]), median_f32(&patch[1]), median_f32(&patch[2])];
        if med.iter().all(|v| v.is_finite()) {
            out.push((idx, med));
        }
    }
    out
}

/// `starbasedwhitebalance._photometric_keep_mask`: a star counts only when no channel of its
/// sample is clipped at the top or buried in the noise floor.
pub fn photometric_keep_mask(samples: &[[f32; 3]], clip_high: f32, clip_low: f32) -> Vec<bool> {
    crate::parx::map_collect(samples, |s| s.iter().all(|&v| v.is_finite() && v < clip_high && v > clip_low))
}

/// The diagonal stage of `apply_star_based_white_balance`: the median of the unsaturated star
/// samples is the reference colour, and every channel is scaled so that the reference lands on
/// its brightest channel - the median star becomes grey. Returns the three gains.
pub fn star_white_balance_gains(samples: &[[f32; 3]], clip_high: f32, clip_low: f32) -> Option<[f32; 3]> {
    if samples.is_empty() {
        return None;
    }
    let keep = photometric_keep_mask(samples, clip_high, clip_low);
    let source: Vec<[f32; 3]> =
        if keep.iter().any(|&k| k) { samples.iter().zip(&keep).filter(|(_, k)| **k).map(|(s, _)| *s).collect() } else { samples.to_vec() };
    let mut ref_color = [0.0f32; 3];
    for ch in 0..3 {
        let mut v: Vec<f32> = crate::parx::map_collect(&source[..], |s| s[ch]);
        let mut m = median_f32(&v);
        if m <= 1e-8 {
            // The reference of the Python is floored at epsilon before the division.
            m = 1e-8;
        }
        ref_color[ch] = m;
        v.clear();
    }
    let target = ref_color.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    Some([target / ref_color[0], target / ref_color[1], target / ref_color[2]])
}

/// `balanced = (image - pivot) * gains + pivot`: the background pivot of the sample box does not
/// move, so the neutralization that precedes the gains is preserved where it matters.
pub fn apply_gains_around_pivot(planes: &mut [&mut [f32]], gains: [f32; 3], pivot: [f32; 3]) {
    for (ch, plane) in planes.iter_mut().take(3).enumerate() {
        let (g, p) = (gains[ch], pivot[ch]);
        crate::parx::each_mut(&mut (plane)[..], |v| {
            *v = clip01((*v - p) * g + p);
        });
    }
}

/// Reference temperature and locus constants of `starbasedwhitebalance` (`LOCUS_REF_TEMP_K`,
/// `LOCUS_TARGET_SLOPE`, `LOCUS_NEUTRAL_GB`), derived from the same Planck to CIE 1931 XYZ to
/// linear sRGB chain the diagnostic plot draws the locus with.
pub const LOCUS_REF_TEMP_K: f64 = 7000.0;
pub const LOCUS_TARGET_SLOPE: f64 = 0.6139;
pub const LOCUS_NEUTRAL_GB: f64 = 0.9501;

/// Least squares solution of the tall system `a x = b` with three unknowns and three right hand
/// sides, by Householder QR: `x[k][c]` is unknown `k` of right hand side `c`. `None` when the
/// columns are dependent. `a` and `b` are overwritten.
#[allow(clippy::needless_range_loop)] // the columns of a fixed three column system
fn lstsq3(a: &mut [[f64; 3]], b: &mut [[f64; 3]]) -> Option<[[f64; 3]; 3]> {
    let n = a.len();
    if n < 3 {
        return None;
    }
    let mut diag = [0.0f64; 3];
    for col in 0..3 {
        let norm = a[col..].iter().map(|r| r[col] * r[col]).sum::<f64>().sqrt();
        if norm < 1e-300 {
            return None;
        }
        let alpha = if a[col][col] > 0.0 { -norm } else { norm };
        // v = x - alpha e1, stored in place of the column.
        a[col][col] -= alpha;
        let vnorm2 = a[col..].iter().map(|r| r[col] * r[col]).sum::<f64>();
        diag[col] = alpha;
        if vnorm2 == 0.0 {
            continue;
        }
        for k in col + 1..3 {
            let dot = a[col..].iter().map(|r| r[col] * r[k]).sum::<f64>();
            let f = 2.0 * dot / vnorm2;
            for r in a[col..].iter_mut() {
                r[k] -= f * r[col];
            }
        }
        for c in 0..3 {
            let dot = a[col..].iter().zip(&b[col..]).map(|(r, s)| r[col] * s[c]).sum::<f64>();
            let f = 2.0 * dot / vnorm2;
            for (r, s) in a[col..].iter().zip(b[col..].iter_mut()) {
                s[c] -= f * r[col];
            }
        }
    }
    let mut x = [[0.0f64; 3]; 3];
    for c in 0..3 {
        for row in (0..3).rev() {
            let mut sum = b[row][c];
            for k in row + 1..3 {
                sum -= a[row][k] * x[k][c];
            }
            x[row][c] = sum / diag[row];
        }
    }
    Some(x)
}

/// `starbasedwhitebalance._apply_color_matrix_wb`: a 3x3 matrix that rotates the stellar
/// `(R/B, G/B)` scatter toward the blackbody locus while keeping a neutral pixel neutral.
///
/// Every star is projected orthogonally onto the locus line `gb = slope * rb + intercept`, and
/// `tilt_strength` says how far each star is moved toward that projection; the target colours
/// keep the star's own luminance. A weighted row pins `(0.5, 0.5, 0.5)` on the locus-neutral
/// point `(0.5, 0.5 * LOCUS_NEUTRAL_GB, 0.5)`, and the three rows are solved together. A solve
/// whose matrix falls outside the bounds of a real rotation is refused (`None`), as the
/// reference does.
#[allow(clippy::needless_range_loop)] // the three channels of a pixel and of its source
pub fn color_matrix_white_balance(
    planes: &mut [&mut [f32]],
    w: usize,
    h: usize,
    star_samples: &[[f32; 3]],
    target_slope: f64,
    tilt_strength: f64,
) -> Option<[[f64; 3]; 3]> {
    let eps = 1e-8f64;
    if planes.len() < 3 || star_samples.len() < 10 {
        return None;
    }
    let intercept = LOCUS_NEUTRAL_GB - target_slope;
    let tilt = tilt_strength.clamp(0.0, 1.0);
    // The ratios and the targets are float32 arrays in the reference (its scalars are weak), the
    // luminance of the source and the targets themselves are float64.
    let (eps32, slope32, icpt32, tilt32) = (eps as f32, target_slope as f32, intercept as f32, tilt as f32);
    let mut src: Vec<[f64; 3]> = Vec::new();
    let mut rb_m: Vec<f32> = Vec::new();
    let mut gb_m: Vec<f32> = Vec::new();
    let keep = photometric_keep_mask(star_samples, 0.95, 0.005);
    for (s, &k) in star_samples.iter().zip(&keep) {
        let rb = s[0] / (s[2] + eps32);
        let gb = s[1] / (s[2] + eps32);
        if !k || !(rb.is_finite() && gb.is_finite()) || !(rb > 0.2 && rb < 3.0 && gb > 0.2 && gb < 3.0) || f64::from(s[2]) <= eps {
            continue;
        }
        src.push([f64::from(s[0]), f64::from(s[1]), f64::from(s[2])]);
        rb_m.push(rb);
        gb_m.push(gb);
    }
    let n = src.len();
    if n < 10 {
        return None;
    }
    let one_plus = (1.0 + target_slope * target_slope) as f32;
    let (keep_w, tilt_w) = ((1.0 - tilt) as f32, tilt32);
    let mut dst = Vec::with_capacity(n);
    for i in 0..n {
        let (rb, gb) = (rb_m[i], gb_m[i]);
        let rb_t = (rb + slope32 * (gb - icpt32)) / one_plus;
        let gb_t = slope32 * rb_t + icpt32;
        let rb_target = keep_w * rb + tilt_w * rb_t;
        let gb_target = keep_w * gb + tilt_w * gb_t;
        let lum = 0.2126 * src[i][0] + 0.7152 * src[i][1] + 0.0722 * src[i][2];
        let lum = if lum <= eps { eps } else { lum };
        let denom = 0.2126f32 * rb_target + 0.7152f32 * gb_target + 0.0722f32;
        let denom = if denom <= eps32 { eps32 } else { denom };
        let b_t = lum / f64::from(denom);
        dst.push([f64::from(rb_target) * b_t, f64::from(gb_target) * b_t, b_t]);
    }
    // The weighted neutral row: a mid grey must land on the locus neutral point.
    let neutral_weight = n as f64 * 2.0;
    // The augmented system: the stars, then the neutral row scaled by its weight. It is solved
    // by Householder QR (the reference calls `numpy.linalg.lstsq`, an SVD solve): the normal
    // equations would square the condition number the heavy neutral row gives the system.
    let neutral_src = [0.5 * neutral_weight; 3];
    let mut rows: Vec<[f64; 3]> = src.clone();
    rows.push(neutral_src);
    let mut rhs: Vec<[f64; 3]> = dst.clone();
    rhs.push([0.5 * neutral_weight, 0.5 * LOCUS_NEUTRAL_GB * neutral_weight, 0.5 * neutral_weight]);
    let sol = lstsq3(&mut rows, &mut rhs)?;
    let mut m = [[0.0f64; 3]; 3];
    for ch in 0..3 {
        for k in 0..3 {
            m[ch][k] = sol[k][ch];
        }
    }
    // A real rotation needs its off-diagonals; a solve that leaves the bounds is degenerate.
    let measured_slope = if n >= 2 {
        let (slope, _) = linear_fit(rb_m.iter().map(|&v| f64::from(v)).collect(), gb_m.iter().map(|&v| f64::from(v)).collect())?;
        slope.clamp(0.01, 5.0)
    } else {
        target_slope
    };
    let correction = (target_slope / measured_slope.max(1e-3)).abs().clamp(1.0, 4.0);
    let off_limit = (0.8 * correction).clamp(0.8, 2.0);
    for (row, line) in m.iter().enumerate() {
        for (col, &v) in line.iter().enumerate() {
            if row == col {
                if v.abs() > 2.5 {
                    return None;
                }
            } else if v.abs() > off_limit {
                return None;
            }
        }
    }
    // The matrix works in raw pixel space, so there is no pivot shift here. The product is
    // taken in double precision and stored in single; the pixels that went negative are blended
    // back toward the input by how far they overshot, and a single scalar compression takes care
    // of anything above one. Every step after the product runs in single precision, as the
    // float32 arrays of the reference do.
    let source: Vec<[f32; 3]> = crate::parx::collect_range(w * h, |i| [planes[0][i], planes[1][i], planes[2][i]]);
    let mut out: Vec<[f32; 3]> = crate::parx::map_collect(&source[..], |s| {
        let (r, g, b) = (f64::from(s[0]), f64::from(s[1]), f64::from(s[2]));
        // `flat @ M.T` runs through the dgemm of OpenBLAS, whose kernel chains fused
        // multiply-adds over the three columns.
        let dot = |row: &[f64; 3]| b.mul_add(row[2], g.mul_add(row[1], r * row[0])) as f32;
        let mut o = [dot(&m[0]), dot(&m[1]), dot(&m[2])];
        let min = o[0].min(o[1]).min(o[2]);
        if min < 0.0 {
            let severity = (-min / 0.2f32).clamp(0.0, 1.0);
            for k in 0..3 {
                o[k] = o[k] * (1.0 - severity) + s[k] * severity;
            }
        }
        o
    });
    let max = out.iter().flat_map(|p| p.iter()).copied().filter(|v| !v.is_nan()).fold(f32::NEG_INFINITY, f32::max);
    if f64::from(max) > 1.0 {
        let lum: Vec<f32> = crate::parx::map_collect(&out[..], |p| 0.2126f32 * p[0] + 0.7152f32 * p[1] + 0.0722f32 * p[2]);
        let pivot = median_f32(&lum);
        let denom = (f64::from(max) - f64::from(pivot)).max(1e-8);
        let a = ((1.0 - f64::from(pivot)) / denom) as f32;
        crate::parx::each_mut(&mut out[..], |p| {
            for v in p.iter_mut() {
                *v = pivot + (*v - pivot) * a;
            }
        });
    }
    // The blown cores carry no colour: above ninety two percent of luminance the matrix output
    // fades back into the linearly balanced frame.
    let span = (0.995f64 - 0.92f64) as f32;
    crate::parx::each_mut_enum(&mut out[..], |i, p| {
        let s = source[i];
        let l_in = 0.2126f32 * s[0] + 0.7152f32 * s[1] + 0.0722f32 * s[2];
        let t = ((l_in - 0.92f32) / span).clamp(0.0, 1.0);
        let wgt = t * t * (3.0 - 2.0 * t);
        for k in 0..3 {
            p[k] = p[k] * (1.0 - wgt) + s[k] * wgt;
        }
    });
    // The reference hands the result on without a final clip.
    for (ch, plane) in planes.iter_mut().take(3).enumerate() {
        crate::parx::each_mut_enum(&mut plane[..], |i, v| {
            *v = out[i][ch];
        });
    }
    Some(m)
}

/// Least squares line through the points, the `numpy.polyfit(..., 1)` of the reference.
fn linear_fit(x: Vec<f64>, y: Vec<f64>) -> Option<(f64, f64)> {
    let n = x.len().min(y.len());
    if n < 2 {
        return None;
    }
    let mean_x = x[..n].iter().sum::<f64>() / n as f64;
    let mean_y = y[..n].iter().sum::<f64>() / n as f64;
    let mut num = 0.0;
    let mut den = 0.0;
    for i in 0..n {
        num += (x[i] - mean_x) * (y[i] - mean_y);
        den += (x[i] - mean_x) * (x[i] - mean_x);
    }
    if den.abs() < 1e-18 {
        return None;
    }
    let slope = num / den;
    Some((slope, mean_y - slope * mean_x))
}

/// The automatic background box of `backgroundneutral.py`, the "Find Background" button.
///
/// The frame is cut into ten by ten tiles, the medians of the tiles are sorted and the walk
/// starts in the two darkest ones: from a random pixel of the tile it steps to the darkest
/// neighbour until it reaches a local minimum, two hundred times, and the pixel whose
/// neighbourhood has the smallest median wins. The winning centre is then clamped so that a
/// `box` square fits inside the frame with `margin` pixels of border and refined on a three
/// by three grid of steps.
///
/// The reference draws its starting pixels from an unseeded generator, so its answer changes
/// from run to run; AstroT draws them from a fixed sequence, which makes the box reproducible
/// and lands in the same darkest area.
pub fn auto_rect_box(lum: &[f32], w: usize, h: usize, box_size: usize, margin: usize) -> (i64, i64, i64, i64) {
    let max_box = {
        let mw = w.saturating_sub(2 * margin + 2).max(10);
        let mh = h.saturating_sub(2 * margin + 2).max(10);
        10.max(mw.min(mh))
    };
    let box_size = box_size.clamp(10, max_box);
    let half = box_size / 2;
    let (cy, cx) = best_patch_center(lum, w, h);
    let (min_cx, max_cx) = (margin + half, w.saturating_sub(margin + half));
    let (min_cy, max_cy) = (margin + half, h.saturating_sub(margin + half));
    let mut cx = np_clip(cx as i64, min_cx as i64, max_cx as i64) as usize;
    let mut cy = np_clip(cy as i64, min_cy as i64, max_cy as i64) as usize;
    let step = 4.max(half / 2);
    let mut best = f64::INFINITY;
    let (mut tx, mut ty) = (cx, cy);
    for dy in [-(step as i64), 0, step as i64] {
        for dx in [-(step as i64), 0, step as i64] {
            let y = np_clip(cy as i64 + dy, min_cy as i64, max_cy as i64).max(0) as usize;
            let x = np_clip(cx as i64 + dx, min_cx as i64, max_cx as i64).max(0) as usize;
            let y0 = y as i64 - half as i64;
            let x0 = x as i64 - half as i64;
            if y0 < 0 || x0 < 0 || y0 as usize + box_size > h || x0 as usize + box_size > w {
                continue;
            }
            let m = f64::from(median_of(lum, w, x0 as usize, y0 as usize, box_size, box_size));
            if m < best {
                best = m;
                tx = x;
                ty = y;
            }
        }
    }
    cx = tx;
    cy = ty;
    let mut x0 = cx as i64 - half as i64;
    let mut y0 = cy as i64 - half as i64;
    x0 = np_clip(x0, margin as i64, w as i64 - margin as i64 - box_size as i64);
    y0 = np_clip(y0, margin as i64, h as i64 - margin as i64 - box_size as i64);
    (x0, y0, box_size as i64, box_size as i64)
}

/// `numpy.clip`, which returns the upper bound when the lower one is larger.
fn np_clip(v: i64, lo: i64, hi: i64) -> i64 {
    if lo > hi {
        return hi;
    }
    v.max(lo).min(hi)
}

fn median_of(lum: &[f32], w: usize, x0: usize, y0: usize, bw: usize, bh: usize) -> f32 {
    let mut v = Vec::with_capacity(bw * bh);
    for y in y0..y0 + bh {
        v.extend_from_slice(&lum[y * w + x0..y * w + x0 + bw]);
    }
    median_f32(&v)
}

/// A small deterministic generator, the stand-in for the unseeded one of the reference.
struct Walk(u64);

impl Walk {
    fn next_below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        if n == 0 { 0 } else { (self.0 % n as u64) as usize }
    }
}

fn best_patch_center(lum: &[f32], w: usize, h: usize) -> (usize, usize) {
    let th = h / 10;
    let tw = w / 10;
    if th == 0 || tw == 0 {
        return (h / 2, w / 2);
    }
    let mut meds = vec![0.0f32; 100];
    crate::parx::chunks_mut_enum(&mut (meds)[..], 10, |i, row_out| {
        if i >= 10 {
            return;
        }
        for j in 0..10 {
            let y0 = i * th;
            let x0 = j * tw;
            let y1 = if i < 9 { (i + 1) * th } else { h };
            let x1 = if j < 9 { (j + 1) * tw } else { w };
            row_out[j] = median_of(lum, w, x0, y0, x1 - x0, y1 - y0);
        }
    });
    let mut order: Vec<usize> = (0..100).collect();
    crate::parx::sort_stable(&mut order[..], |a, b| crate::parx::cmp_nan_last(meds[*a], meds[*b]));
    let mut walk = Walk(0x9E37_79B9_7F4A_7C15);
    let mut finals: Vec<(usize, usize)> = Vec::new();
    for &idx in order.iter().take(2) {
        let (ti, tj) = (idx / 10, idx % 10);
        let y0 = ti * th;
        let x0 = tj * tw;
        let y1 = if ti < 9 { (ti + 1) * th } else { h };
        let x1 = if tj < 9 { (tj + 1) * tw } else { w };
        for _ in 0..200 {
            let mut y = y0 + walk.next_below(y1 - y0);
            let mut x = x0 + walk.next_below(x1 - x0);
            loop {
                let mut mv = lum[y * w + x];
                let mut mpos = (y, x);
                for dy in [-1i64, 0, 1] {
                    for dx in [-1i64, 0, 1] {
                        if dy == 0 && dx == 0 {
                            continue;
                        }
                        let ny = y as i64 + dy;
                        let nx = x as i64 + dx;
                        if ny < 0 || nx < 0 || ny >= h as i64 || nx >= w as i64 {
                            continue;
                        }
                        let v = lum[ny as usize * w + nx as usize];
                        if v < mv {
                            mv = v;
                            mpos = (ny as usize, nx as usize);
                        }
                    }
                }
                if mpos == (y, x) {
                    break;
                }
                y = mpos.0;
                x = mpos.1;
            }
            finals.push((y, x));
        }
    }
    let mut best_val = f64::INFINITY;
    let mut best_pt = (h / 2, w / 2);
    for (y, x) in finals {
        let y0 = y.saturating_sub(25);
        let y1 = (y + 25).min(h);
        let x0 = x.saturating_sub(25);
        let x1 = (x + 25).min(w);
        if y1 <= y0 || x1 <= x0 {
            continue;
        }
        let m = f64::from(median_of(lum, w, x0, y0, x1 - x0, y1 - y0));
        if m < best_val {
            best_val = m;
            best_pt = (y, x);
        }
    }
    best_pt
}

/// The luminance the finder works on: the plain mean of the three channels.
pub fn auto_rect_luminance(planes: &[&[f32]]) -> Vec<f32> {
    let n = planes.first().map(|p| p.len()).unwrap_or(0);
    let mut lum = vec![0.0f32; n];
    if planes.is_empty() {
        return lum;
    }
    crate::parx::each_mut_enum(&mut lum[..n], |k, lum_at| {
        let mut sum = 0.0f32;
        for p in planes {
            sum += p[k];
        }
        (*lum_at) = sum / planes.len() as f32;
    });
    lum
}

/// `luminancerecombine` luminance methods.
#[derive(Debug, Clone, PartialEq)]
pub enum LumaMethod {
    Rec709,
    Rec601,
    Rec2020,
    Equal,
    Max,
    Median,
    Snr(Vec<f32>),
    Weights(Vec<f32>, bool),
}

pub const REC709: [f32; 3] = [0.2126, 0.7152, 0.0722];
pub const REC601: [f32; 3] = [0.2990, 0.5870, 0.1140];
pub const REC2020: [f32; 3] = [0.2627, 0.6780, 0.0593];

/// `luminancerecombine._estimate_noise_sigma_per_channel`.
pub fn estimate_noise_sigma(planes: &[&[f32]], w: usize, h: usize) -> Vec<f32> {
    planes
        .iter()
        .map(|p| {
            let mut sub = Vec::new();
            for y in (0..h).step_by(4) {
                for x in (0..w).step_by(4) {
                    sub.push(p[y * w + x]);
                }
            }
            let med = median_f32(&sub);
            let dev: Vec<f32> = crate::parx::map_collect(&sub[..], |v| (v - med).abs());
            let mad = median_f32(&dev);
            // 1.4826 * mad: a Python float times a float32 array is a float32 product
            let s = 1.4826f32 * mad;
            if s <= 1e-12 { 1e-12 } else { s }
        })
        .collect()
}

/// `luminancerecombine.compute_luminance` on data clipped to [0, 1].
pub fn compute_luminance(planes: &[&[f32]], n: usize, method: &LumaMethod) -> Vec<f32> {
    let c = planes.len();
    let at = |k: usize, i: usize| clip01(planes[k][i]);
    if c == 1 {
        return crate::parx::collect_range(n, |i| at(0, i));
    }
    let weights_of = |w: &[f32]| -> Vec<f32> { w.to_vec() };
    let mut out = vec![0.0f32; n];
    match method {
        LumaMethod::Equal => {
            crate::parx::each_mut_enum(&mut (out)[..], |i, o| {
                *o = ((at(0, i) + at(1, i)) + at(2, i)) / 3.0;
            });
        }
        LumaMethod::Max => {
            crate::parx::each_mut_enum(&mut (out)[..], |i, o| {
                *o = (0..c).map(|k| at(k, i)).fold(f32::NEG_INFINITY, f32::max);
            });
        }
        LumaMethod::Median => {
            let mut t = vec![0.0f32; c];
            for (i, o) in out.iter_mut().enumerate() {
                for (k, tv) in t.iter_mut().enumerate() {
                    *tv = at(k, i);
                }
                *o = median_f32(&t);
            }
        }
        other => {
            let w: Vec<f32> = match other {
                LumaMethod::Rec601 => weights_of(&REC601),
                LumaMethod::Rec2020 => weights_of(&REC2020),
                LumaMethod::Snr(ns) => {
                    let mut w: Vec<f32> = crate::parx::map_collect(&ns[..], |s| 1.0 / (s * s + 1e-12));
                    let sum: f32 = w.iter().sum();
                    crate::parx::each_mut(&mut (w)[..], |v| {
                        *v /= sum;
                    });
                    w
                }
                LumaMethod::Weights(ws, normalize) => {
                    let mut w = ws.clone();
                    if *normalize {
                        let s: f32 = w.iter().sum();
                        if s != 0.0 {
                            crate::parx::each_mut(&mut (w)[..], |v| {
                                *v /= s;
                            });
                        }
                    }
                    w
                }
                _ => weights_of(&REC709),
            };
            // np.tensordot -> BLAS sgemv: OpenBLAS accumulates the row with fused multiply-adds.
            let use_c = w.len().min(c);
            crate::parx::each_mut_enum(&mut (out)[..], |i, o| {
                let mut s = at(0, i) * w[0];
                for (k, wk) in w.iter().enumerate().take(use_c).skip(1) {
                    s = at(k, i).mul_add(*wk, s);
                }
                *o = s;
            });
        }
    }
    crate::parx::each_mut(&mut (out)[..], |v| {
        *v = clip01(*v);
    });
    out
}

/// `linear_fit._postprocess`: 0 = clip, 1 = normalise when outside [0, 1], 2 = keep.
pub fn linear_fit_postprocess(planes: &mut [&mut [f32]], rescale: i32) {
    match rescale {
        2 => {}
        0 => {
            crate::parx::each_mut(&mut (planes)[..], |p| {
                crate::parx::each_mut(&mut (p)[..], |v| {
                    *v = clip01(*v);
                });
            });
        }
        _ => {
            let vals = planes.iter().flat_map(|p| p.iter()).copied().filter(|v| !v.is_nan());
            let (mn, mx) = vals.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            if mn >= 0.0 && mx <= 1.0 {
                return;
            }
            let rng = ((mx - mn) as f64).max(1e-12) as f32;
            crate::parx::each_mut(&mut (planes)[..], |p| {
                crate::parx::each_mut(&mut (p)[..], |v| {
                    *v = (*v - mn) / rng;
                });
            });
        }
    }
}

fn nanmedian(v: &[f32]) -> f64 {
    let f: Vec<f32> = v.iter().copied().filter(|x| !x.is_nan()).collect();
    let m = median_f32(&f) as f64;
    if m.is_finite() { m } else { 0.0 }
}

/// `linear_fit.linear_fit_rgb`: each channel scaled to the reference channel median
/// (0 = highest, 1 = lowest, 2 = R, 3 = G, 4 = B). Returns the reference index.
pub fn linear_fit_rgb(planes: &mut [&mut [f32]], ref_mode: i32, rescale: i32) -> usize {
    let meds: Vec<f64> = planes.iter().take(3).map(|p| nanmedian(p)).collect();
    let ref_idx = match ref_mode {
        0 => (0..3).fold(0, |b, i| if meds[i] > meds[b] { i } else { b }),
        1 => (0..3).fold(0, |b, i| if meds[i] < meds[b] { i } else { b }),
        2 => 0,
        3 => 1,
        _ => 2,
    };
    let m_ref = meds[ref_idx].max(1e-12);
    for (c, p) in planes.iter_mut().take(3).enumerate() {
        let s = (m_ref / meds[c].max(1e-12)) as f32;
        crate::parx::each_mut(&mut (p)[..], |v| {
            *v *= s;
        });
    }
    linear_fit_postprocess(planes, rescale);
    ref_idx
}

/// `linear_fit.linear_fit_mono_to_ref`: mono scaled to the reference median (Rec.709 luma of
/// an RGB reference).
pub fn linear_fit_mono(mono: &mut [f32], reference: &[&[f32]], rescale: i32) {
    let m_ref = if reference.len() >= 3 {
        let lum: Vec<f32> =
            (0..reference[0].len()).map(|i| (0.2126f32 * reference[0][i] + 0.7152 * reference[1][i]) + 0.0722 * reference[2][i]).collect();
        nanmedian(&lum)
    } else {
        nanmedian(reference[0])
    };
    let m_src = nanmedian(mono);
    let s = (m_ref / m_src.max(1e-12)) as f32;
    crate::parx::each_mut(&mut (mono)[..], |v| {
        *v *= s;
    });
    let mut planes: Vec<&mut [f32]> = vec![mono];
    linear_fit_postprocess(&mut planes, rescale);
}

/// `star_stretch._StarStretchWorker.run`: `3^a x / ((3^a - 1) x + 1)` (double, clipped),
/// mean-based saturation, `g = min(g, (r + b) / 2)`; mono images are processed as RGB.
pub fn star_stretch(planes: &mut [&mut [f32]], amount: f64, sat: f64, scnr: bool) {
    let factor = 3f64.powf(amount);
    let denom = factor - 1.0;
    crate::parx::each_mut(&mut (planes)[..], |p| {
        crate::parx::each_mut(&mut (p)[..], |v| {
            let x = clip01(*v) as f64;
            let val = (factor * x) / (denom * x + 1.0);
            *v = val.clamp(0.0, 1.0) as f32;
        });
    });
    if planes.len() == 3 && (sat - 1.0).abs() > 1e-6 {
        let amt = sat as f32;
        let (rp, rest) = planes.split_at_mut(1);
        let (gp, bp) = rest.split_at_mut(1);
        let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *bp[0]);
        for i in 0..rp.len() {
            let mean = ((rp[i] + gp[i]) + bp[i]) / 3.0;
            rp[i] = clip01(mean + (rp[i] - mean) * amt);
            gp[i] = clip01(mean + (gp[i] - mean) * amt);
            bp[i] = clip01(mean + (bp[i] - mean) * amt);
        }
    }
    if scnr && planes.len() == 3 {
        let (rp, rest) = planes.split_at_mut(1);
        let (gp, bp) = rest.split_at_mut(1);
        let (rp, gp, bp) = (&*rp[0], &mut *gp[0], &*bp[0]);
        crate::parx::each_mut_enum(&mut gp[..rp.len()], |i, gp_at| {
            let avg = (rp[i] + bp[i]) / 2.0;
            if avg < (*gp_at) {
                (*gp_at) = avg;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame with a bright glow on the left and a dark, flat corner on the right.
    fn glow_frame(w: usize, h: usize) -> Vec<f32> {
        let mut v = vec![0.0f32; w * h * 3];
        for j in 0..h {
            for i in 0..w {
                let dx = (i as f64 - 80.0) / 120.0;
                let dy = (j as f64 - 150.0) / 110.0;
                let glow = 0.55 * (-(dx * dx + dy * dy)).exp();
                let base = [0.10, 0.13, 0.19];
                for c in 0..3 {
                    v[(j * w + i) * 3 + c] = (base[c] + glow) as f32;
                }
            }
        }
        v
    }

    fn planes_of(v: &[f32]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let n = v.len() / 3;
        let mut r = vec![0.0f32; n];
        let mut g = vec![0.0f32; n];
        let mut b = vec![0.0f32; n];
        for k in 0..n {
            r[k] = v[k * 3];
            g[k] = v[k * 3 + 1];
            b[k] = v[k * 3 + 2];
        }
        (r, g, b)
    }

    #[test]
    fn the_automatic_box_lies_in_the_darkest_corner() {
        let (w, h) = (400usize, 300usize);
        let data = glow_frame(w, h);
        let (r, g, b) = planes_of(&data);
        let lum = auto_rect_luminance(&[&r, &g, &b]);
        let (x, y, bw, bh) = auto_rect_box(&lum, w, h, 50, 100);
        assert_eq!((bw, bh), (50, 50));
        // The glow sits on the left half, the darkest patch on the right.
        assert!(x >= 200, "x={x}");
        assert!(y >= 50 && y + 50 <= 250, "y={y}");
        // Every margin holds.
        assert!(x >= 100 && (x as usize) + 50 <= w - 100, "x={x}");
    }

    #[test]
    fn the_box_of_a_small_frame_follows_the_clipping_of_the_reference() {
        let (w, h) = (48usize, 48usize);
        let data = glow_frame(w, h);
        let (r, g, b) = planes_of(&data);
        let lum = auto_rect_luminance(&[&r, &g, &b]);
        // With a margin larger than the frame the reference clips to the upper bound, and
        // AstroT repeats that arithmetic rather than inventing a box.
        let (x, y, bw, bh) = auto_rect_box(&lum, w, h, 50, 100);
        assert_eq!((bw, bh), (10, 10));
        assert_eq!((x, y), (-62, -62));
    }

    #[test]
    fn the_box_is_reproducible() {
        let (w, h) = (400usize, 300usize);
        let data = glow_frame(w, h);
        let (r, g, b) = planes_of(&data);
        let lum = auto_rect_luminance(&[&r, &g, &b]);
        let first = auto_rect_box(&lum, w, h, 50, 100);
        for _ in 0..4 {
            assert_eq!(auto_rect_box(&lum, w, h, 50, 100), first);
        }
    }

    /// A frame whose background is a flat grey of a different level per channel, with one bright
    /// star so that the extents of the channels are known.
    fn cast_frame(w: usize, h: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let n = w * h;
        let mut r = vec![0.10f32; n];
        let mut g = vec![0.20f32; n];
        let mut b = vec![0.30f32; n];
        for p in 0..n {
            let v = if p % 17 == 0 { 0.1 } else { 0.0 };
            r[p] += v;
            g[p] += v;
            b[p] += v;
        }
        (r, g, b)
    }

    #[test]
    fn the_medians_of_the_sample_meet_on_their_mean_in_both_modes() {
        let (w, h) = (64usize, 64usize);
        for mode in [NeutralMode::Offset, NeutralMode::Pivot1] {
            let (mut r, mut g, mut b) = cast_frame(w, h);
            background_neutralize(&mut [&mut r, &mut g, &mut b], w, h, (4, 4, 20, 20), mode, false);
            let sample = |p: &[f32]| {
                let mut v = Vec::new();
                for row in 4..24 {
                    v.extend_from_slice(&p[row * w + 4..row * w + 24]);
                }
                median_f32(&v)
            };
            let (mr, mg, mb) = (sample(&r), sample(&g), sample(&b));
            let (max, min) = (mr.max(mg).max(mb), mr.min(mg).min(mb));
            assert!((max - min) < 5e-3, "{mode:?}: the sample is neutral: {mr} {mg} {mb}");
            assert!((max - 0.2).abs() < 1e-2, "{mode:?}: the sample lands on the mean of the three: {max}");
        }
    }

    #[test]
    fn the_offset_never_clips_and_the_pivot_keeps_one_fixed() {
        let (w, h) = (32usize, 32usize);
        // The red channel already touches one, so its offset must be capped at zero.
        let mut r = vec![0.0f32; w * h];
        let (mut g, mut b) = (vec![0.30f32; w * h], vec![0.20f32; w * h]);
        r[0] = 1.0;
        background_neutralize(&mut [&mut r, &mut g, &mut b], w, h, (0, 0, 32, 32), NeutralMode::Offset, false);
        assert!(r.iter().all(|&v| (0.0..=1.0).contains(&v)));
        assert!((r[0] - 1.0).abs() < 1e-6, "the red highlight was already at one, it cannot move up: {}", r[0]);
        // The pivot mode scales around one: a pixel at one stays at one by construction.
        let (mut r2, mut g2, mut b2) = (vec![0.5f32; w * h], vec![0.3f32; w * h], vec![0.2f32; w * h]);
        r2[0] = 1.0;
        background_neutralize(&mut [&mut r2, &mut g2, &mut b2], w, h, (0, 0, 32, 32), NeutralMode::Pivot1, false);
        assert!((r2[0] - 1.0).abs() < 1e-6);
        // Every channel is scaled by (1 - t) / (1 - m), so its median lands on the mean.
        let (mg, mb) = (g2[w * h / 2], b2[w * h / 2]);
        let t = (0.5f32 + 0.3 + 0.2) / 3.0;
        assert!((mg - t).abs() < 1e-4 && (mb - t).abs() < 1e-4, "{mg} {mb} {t}");
    }

    #[test]
    fn the_channel_pedestal_puts_every_minimum_at_zero() {
        let mut r = vec![0.10f32, 0.20, 0.30];
        let mut g = vec![0.05f32, 0.20, 0.30];
        let mut b = vec![0.01f32, 0.20, 0.30];
        let mins = remove_channel_pedestal(&mut [&mut r, &mut g, &mut b]);
        assert!((mins[0] - 0.10).abs() < 1e-6 && (mins[1] - 0.05).abs() < 1e-6 && (mins[2] - 0.01).abs() < 1e-6);
        for p in [&r, &g, &b] {
            assert!(p.iter().copied().fold(f32::INFINITY, f32::min).abs() < 1e-6);
        }
        // A pedestal of half a unit is enough to make the background neutral straight away.
        let mut r2 = vec![0.40f32; 16];
        let mut g2 = vec![0.30f32; 16];
        let mut b2 = vec![0.20f32; 16];
        background_neutralize(&mut [&mut r2, &mut g2, &mut b2], 4, 4, (0, 0, 4, 4), NeutralMode::Offset, true);
        assert!(r2.iter().chain(g2.iter()).chain(b2.iter()).all(|&v| v.abs() < 1e-6), "{}", r2[0]);
    }

    #[test]
    fn the_circular_sample_is_the_median_inside_the_circle() {
        let (w, h) = (8usize, 8usize);
        let mut r = vec![0.10f32; w * h];
        let mut g = vec![0.20f32; w * h];
        let mut b = vec![0.30f32; w * h];
        // A bright pixel on the border of the circle and a red-only pixel in the middle.
        r[4 * 8 + 4] = 0.5;
        g[4 * 8 + 4] = 0.5;
        b[4 * 8 + 4] = 0.5;
        let samples = circular_median_samples(&[&r, &g, &b], w, h, &[(4.2, 4.4), (-10.0, 4.0)], 2);
        assert_eq!(samples.len(), 1, "the star outside the frame is dropped");
        let (idx, med) = samples[0];
        assert_eq!(idx, 0);
        assert!((med[0] - 0.1).abs() < 1e-6 && (med[1] - 0.2).abs() < 1e-6 && (med[2] - 0.3).abs() < 1e-6, "{med:?}");
    }

    #[test]
    fn the_star_gains_neutralize_the_median_of_the_unclipped_stars() {
        // A field with a blue cast: the median star is twice as blue as it is red.
        let samples = [[0.2f32, 0.3, 0.4], [0.21, 0.31, 0.39], [0.19, 0.29, 0.41], [0.99, 0.5, 0.5]];
        let keep = photometric_keep_mask(&samples, 0.95, 0.005);
        assert_eq!(keep, vec![true, true, true, false], "the clipped star is rejected");
        let gains = star_white_balance_gains(&samples, 0.95, 0.005).expect("gains");
        // The median of the three unclipped stars is (0.2, 0.3, 0.4): red is multiplied by two,
        // green by four thirds, blue stays.
        assert!((gains[0] - 2.0).abs() < 1e-4 && (gains[1] - 4.0 / 3.0).abs() < 1e-4 && (gains[2] - 1.0).abs() < 1e-4, "{gains:?}");
        // Applied around a pivot, the median star becomes grey and the pivot never moves.
        let (mut r, mut g, mut b) = (vec![0.2f32], vec![0.3f32], vec![0.4f32]);
        apply_gains_around_pivot(&mut [&mut r, &mut g, &mut b], gains, [0.0; 3]);
        assert!((r[0] - 0.4).abs() < 1e-5 && (g[0] - 0.4).abs() < 1e-5 && (b[0] - 0.4).abs() < 1e-5);
        let (mut r2, mut g2, mut b2) = (vec![0.05f32], vec![0.05f32], vec![0.05f32]);
        apply_gains_around_pivot(&mut [&mut r2, &mut g2, &mut b2], gains, [0.05; 3]);
        assert!((r2[0] - 0.05).abs() < 1e-6 && (g2[0] - 0.05).abs() < 1e-6, "the pivot is a fixed point");
        // No samples at all is no gain at all.
        assert!(star_white_balance_gains(&[], 0.95, 0.005).is_none());
    }

    /// A population of stars scattered along a slope of 0.2 (cooler than the 0.6139 locus of the
    /// reference): the matrix rotates it toward the locus, and a grey stays grey.
    #[test]
    fn the_colour_matrix_rotates_the_stellar_scatter_toward_the_locus() {
        let (w, h) = (16usize, 16usize);
        let mut r = vec![0.2f32; w * h];
        let mut g = vec![0.2f32; w * h];
        let mut b = vec![0.2f32; w * h];
        let mut samples = Vec::new();
        for k in 0..40 {
            let rb = 0.6 + 0.02 * (k % 20) as f32;
            let gb = 0.2 * rb + 0.05 + 0.002 * ((k * 7) % 11) as f32;
            let bl = 0.3 + 0.01 * (k % 10) as f32;
            samples.push([rb * bl, gb * bl, bl]);
        }
        let m = color_matrix_white_balance(&mut [&mut r, &mut g, &mut b], w, h, &samples, LOCUS_TARGET_SLOPE, 1.0)
            .expect("the matrix is solved");
        assert!(m.iter().flatten().all(|v| v.is_finite()));
        let slope_of = |s: &[[f32; 3]]| -> f32 {
            let xs: Vec<f64> = s.iter().map(|p| f64::from(p[0]) / f64::from(p[2])).collect();
            let ys: Vec<f64> = s.iter().map(|p| f64::from(p[1]) / f64::from(p[2])).collect();
            linear_fit(xs, ys).map_or(0.0, |(slope, _)| slope as f32)
        };
        let out: Vec<[f32; 3]> = samples
            .iter()
            .map(|s| {
                let (r, g, b) = (f64::from(s[0]), f64::from(s[1]), f64::from(s[2]));
                [
                    (m[0][0] * r + m[0][1] * g + m[0][2] * b) as f32,
                    (m[1][0] * r + m[1][1] * g + m[1][2] * b) as f32,
                    (m[2][0] * r + m[2][1] * g + m[2][2] * b) as f32,
                ]
            })
            .collect();
        let before = slope_of(&samples);
        let after = slope_of(&out);
        assert!((before - 0.2).abs() < 0.05, "the synthetic population starts at 0.2: {before}");
        assert!(after > before + 0.1, "the scatter rotated toward the locus: {before} -> {after}");
        // A grey in stays grey out, at the locus neutral point.
        let grey = [0.5f64, 0.5, 0.5];
        let out_grey = [
            m[0][0] * grey[0] + m[0][1] * grey[1] + m[0][2] * grey[2],
            m[1][0] * grey[0] + m[1][1] * grey[1] + m[1][2] * grey[2],
            m[2][0] * grey[0] + m[2][1] * grey[1] + m[2][2] * grey[2],
        ];
        let (rb, gb) = (out_grey[0] / out_grey[2], out_grey[1] / out_grey[2]);
        assert!((rb - 1.0).abs() < 0.02 && (gb - LOCUS_NEUTRAL_GB).abs() < 0.02, "{rb} {gb}");
        // Too few stars is no matrix at all.
        assert!(color_matrix_white_balance(&mut [&mut r, &mut g, &mut b], w, h, &samples[..5], 0.6139, 0.7).is_none());
    }

    #[test]
    fn the_luminance_is_the_mean_of_the_channels() {
        let r = [0.1f32, 0.4];
        let g = [0.2f32, 0.4];
        let b = [0.6f32, 0.4];
        let lum = auto_rect_luminance(&[&r, &g, &b]);
        assert!((lum[0] - 0.3).abs() < 1e-6);
        assert!((lum[1] - 0.4).abs() < 1e-6);
    }
}
