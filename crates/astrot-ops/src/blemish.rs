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
// The banding reduction follows CanonBandingReduction.js v0.9.1, Copyright (C)
// 2009-2013 Georg Viehoever, GPL-3.0, as the reference describes it.
// The bilinear sampling of the defect heal reproduces `cv::remap` with
// `INTER_LINEAR` and `BORDER_REFLECT_101`, behaviour of OpenCV, Copyright (C)
// 2000-2021 Intel Corporation, NVIDIA Corporation, Itseez Inc. and
// contributors, Apache-2.0.
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandingAxis {
    /// Correct the medians of the rows: the bands run horizontally.
    Horizontal,
    /// Correct the medians of the columns: the bands run vertically.
    Vertical,
}

/// The options of the banding reducer of the dialog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandingOptions {
    /// How much of the measured offset is removed.
    pub amount: f64,
    /// Whether the bright pixels are kept out of the row medians.
    pub protect_highlights: bool,
    /// How many robust sigmas above the median a pixel may lie before it is excluded.
    pub sigma: f64,
    /// Rows or columns.
    pub axis: BandingAxis,
}

impl Default for BandingOptions {
    fn default() -> Self {
        Self { amount: 1.0, protect_highlights: true, sigma: 3.0, axis: BandingAxis::Horizontal }
    }
}

/// The median of a slice, as `np.median` returns it for an even count.
pub fn median(values: &[f32]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    crate::parx::sort_stable(&mut v[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let n = v.len();
    if n % 2 == 1 { f64::from(v[n / 2]) } else { 0.5 * (f64::from(v[n / 2 - 1]) + f64::from(v[n / 2])) }
}

fn sort_row(v: &mut [f32]) {
    crate::parx::sort_stable(&mut v[..], |a, b| crate::parx::cmp_nan_last(a, b));
}

/// `np.median` of float32 samples: the middle one, or the two middle ones added and halved in
/// single precision.
fn median32(values: &[f32]) -> f32 {
    let mut v = values.to_vec();
    sort_row(&mut v);
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

/// `_row_medians_masked` (protected) or `np.median(chan, axis=1)` of one sorted row, float32.
fn row_median32(sorted: &[f32], n_below: usize, fallback: f32) -> f32 {
    if n_below == 0 {
        return fallback;
    }
    let w = sorted.len();
    let half = n_below / 2;
    if n_below % 2 == 1 {
        sorted[half.min(w - 1)]
    } else {
        let hi = half.clamp(1, w - 1);
        0.5 * (sorted[hi - 1] + sorted[hi])
    }
}

/// The rows of `plane` (`w` wide) brought to the global median, with the statistics of the
/// whole channel already measured.
fn reduce_rows(plane: &mut [f32], w: usize, h: usize, opt: &BandingOptions, gmed: f32, threshold: Option<f32>) {
    let amount = opt.amount as f32;
    if w == 0 || h == 0 {
        return;
    }
    let run_row = |dst_row: &mut [f32], scratch: &mut Vec<f32>| {
        scratch.clear();
        scratch.extend_from_slice(dst_row);
        sort_row(scratch);
        let med = match threshold {
            Some(t) => row_median32(scratch, dst_row.iter().filter(|v| **v <= t).count(), gmed),
            None => row_median32(scratch, w, gmed),
        };
        let fix = (gmed - med) * amount;
        for v in dst_row.iter_mut() {
            *v = (*v + fix).clamp(0.0, 1.0);
        }
    };
    let slice = &mut plane[..w * h];
    if slice.len() < crate::parx::MIN_LEN {
        let mut row = Vec::with_capacity(w);
        crate::parx::simd(|| {
            for dst_row in slice.chunks_exact_mut(w) {
                run_row(dst_row, &mut row);
            }
        });
    } else {
        use rayon::prelude::*;
        slice.par_chunks_exact_mut(w).for_each_init(
            || Vec::with_capacity(w),
            |row, dst_row| {
                crate::parx::simd(|| run_row(dst_row, row));
            },
        );
    }
}

/// The banding reducer of the Blemish Blaster on one plane of a frame in `0..=1`.
///
/// `_reduce_banding` in float32: the global median, the mean absolute deviation as NumPy sums
/// it (pairwise, in the order of the samples in memory, whatever the axis), the highlight
/// threshold compared in single precision, the row medians and the correction in float32.
pub fn reduce_banding_plane(plane: &mut [f32], w: usize, h: usize, opt: &BandingOptions) {
    if w == 0 || h == 0 || plane.len() < w * h {
        return;
    }
    let n = w * h;
    crate::parx::each_mut(&mut plane[..n], |v| {
        *v = v.clamp(0.0, 1.0);
    });
    let gmed = median32(&plane[..n]);
    let dev: Vec<f32> = crate::parx::map_collect(&plane[..n], |v| (v - gmed).abs());
    let mean = (0.0 + astrot_cv::fops::pairwise_sum(&dev)) / n as f32;
    let robust = f64::from(1.4826f32 * mean);
    let threshold = (opt.protect_highlights && robust > 0.0).then(|| (f64::from(gmed) + opt.sigma * robust) as f32);
    match opt.axis {
        BandingAxis::Horizontal => reduce_rows(plane, w, h, opt, gmed, threshold),
        BandingAxis::Vertical => {
            let mut transposed = vec![0.0f32; n];
            crate::parx::chunks_mut_enum(&mut transposed, h, |x, col_out| {
                for y in 0..h {
                    col_out[y] = plane[y * w + x];
                }
            });
            reduce_rows(&mut transposed, h, w, opt, gmed, threshold);
            crate::parx::chunks_mut_enum(&mut (plane)[..n], w, |y, row_out| {
                for x in 0..w {
                    row_out[x] = transposed[x * h + y];
                }
            });
        }
    }
}

/// The border rule of `BORDER_REFLECT_101`.
fn reflect101(p: i64, len: usize) -> i64 {
    let len = len as i64;
    if len <= 1 {
        return 0;
    }
    let period = 2 * (len - 1);
    let mut q = p % period;
    if q < 0 {
        q += period;
    }
    if q >= len { period - q } else { q }
}

/// One sample of `cv::remap(plane, map_x, map_y, INTER_LINEAR, BORDER_REFLECT_101)` on a
/// float32 plane: the map is rounded to 1/32 of a pixel (`cvRound(x * 32)`, ties to even), the
/// four weights are the float products of the table `(1 - k/32, k/32)`, and the four terms
/// are added in single precision in the order of `remapBilinear`.
pub fn sample_bilinear_reflect101(plane: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let sx = (x * 32.0).round_ties_even() as i32;
    let sy = (y * 32.0).round_ties_even() as i32;
    let (xi, yi) = (i64::from(sx >> 5), i64::from(sy >> 5));
    let tab = |k: i32| -> [f32; 2] {
        let v = k as f32 * (1.0 / 32.0);
        [1.0 - v, v]
    };
    let (vx, vy) = (tab(sx & 31), tab(sy & 31));
    let wt = [vy[0] * vx[0], vy[0] * vx[1], vy[1] * vx[0], vy[1] * vx[1]];
    let x0 = reflect101(xi, w);
    let x1 = reflect101(xi + 1, w);
    let y0 = reflect101(yi, h);
    let y1 = reflect101(yi + 1, h);
    let get = |yy: i64, xx: i64| plane[(yy * w as i64 + xx) as usize];
    get(y0, x0) * wt[0] + get(y0, x1) * wt[1] + get(y1, x0) * wt[2] + get(y1, x1) * wt[3]
}

/// Where the ray `(px, py) + t (dx, dy)`, `t > 0`, leaves the rectangle of the frame.
fn ray_rect_exit(px: f64, py: f64, dx: f64, dy: f64, w: usize, h: usize) -> Option<(f64, f64)> {
    let l = dx.hypot(dy);
    if l < 1e-9 {
        return None;
    }
    let (ux, uy) = (dx / l, dy / l);
    let mut best = f64::INFINITY;
    let mut found = false;
    if ux.abs() > 1e-9 {
        for xb in [0.0, w as f64 - 1.0] {
            let t = (xb - px) / ux;
            let y = py + t * uy;
            if t > 1e-6 && (-1.0..=h as f64).contains(&y) && t < best {
                best = t;
                found = true;
            }
        }
    }
    if uy.abs() > 1e-9 {
        for yb in [0.0, h as f64 - 1.0] {
            let t = (yb - py) / uy;
            let x = px + t * ux;
            if t > 1e-6 && (-1.0..=w as f64).contains(&x) && t < best {
                best = t;
                found = true;
            }
        }
    }
    if found { Some((px + best * ux, py + best * uy)) } else { None }
}

/// The description of the defect: the two ends, an optional handle of the curve, the
/// thickness, the feathering, the opacity and whether the line is extended to the border.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineDefect {
    pub p0: (f64, f64),
    pub p1: (f64, f64),
    pub mid: Option<(f64, f64)>,
    pub thickness: f64,
    pub feather: f64,
    pub opacity: f64,
    pub full_line: bool,
}

impl Default for LineDefect {
    fn default() -> Self {
        Self { p0: (0.0, 0.0), p1: (1.0, 1.0), mid: None, thickness: 6.0, feather: 0.5, opacity: 1.0, full_line: false }
    }
}

/// The three offsets of one column whose median comes closest to the median across the band,
/// in the order of `np.argsort` (a sorting network: ties are not kept in order), float32.
#[allow(clippy::too_many_arguments)]
fn best_offsets(plane: &[f32], w: usize, h: usize, mx: &[f32], my: &[f32], nx: f32, ny: f32, offs: &[f32; 6]) -> [f32; 3] {
    let band: Vec<f32> = mx.iter().zip(my).map(|(x, y)| sample_bilinear_reflect101(plane, w, h, *x, *y)).collect();
    let target = median32(&band);
    let mut diffs = [0.0f32; 6];
    for (oi, off) in offs.iter().enumerate() {
        let (ox, oy) = (off * nx, off * ny);
        let vals: Vec<f32> = mx.iter().zip(my).map(|(x, y)| sample_bilinear_reflect101(plane, w, h, x + ox, y + oy)).collect();
        diffs[oi] = (median32(&vals) - target).abs();
    }
    let idx = astrot_cv::npsort::argsort6(&diffs);
    [offs[idx[0]], offs[idx[1]], offs[idx[2]]]
}

#[allow(clippy::too_many_arguments)]
fn blast_segment(
    source: &[f32],
    corrected: &mut [f32],
    alpha: &mut [f32],
    w: usize,
    h: usize,
    p0: (f64, f64),
    p1: (f64, f64),
    t_thick: f64,
    feather: f64,
    opacity: f64,
    cap_start: bool,
    cap_end: bool,
) {
    let (p0x, p0y) = p0;
    let (p1x, p1y) = p1;
    let (dx, dy) = (p1x - p0x, p1y - p0y);
    let lseg = dx.hypot(dy);
    if lseg < 1e-6 {
        return;
    }
    let (ux, uy) = (dx / lseg, dy / lseg);
    let (nx, ny) = (-uy, ux);
    let hw = (0.5 * t_thick).max(0.5);
    let overlap = hw.max(2.0);

    let pad = hw + overlap + 2.0;
    let x0 = ((p0x.min(p1x) - pad).floor().max(0.0) as usize).min(w);
    let x1 = ((p0x.max(p1x) + pad).ceil() as i64).clamp(0, w as i64) as usize;
    let y0 = ((p0y.min(p1y) - pad).floor().max(0.0) as usize).min(h);
    let y1 = ((p0y.max(p1y) + pad).ceil() as i64).clamp(0, h as i64) as usize;
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    let mut a_seg = vec![0.0f32; bw * bh];
    let mut tpix = vec![0.0f32; bw * bh];
    let mut any = false;
    // The reference builds these coordinates as float32 arrays: the Python floats meet them
    // rounded to single precision, the sums of two Python floats rounded once.
    let (p0x32, p0y32, p1x32, p1y32) = (p0x as f32, p0y as f32, p1x as f32, p1y as f32);
    let (ux32, uy32, nx32, ny32) = (ux as f32, uy as f32, nx as f32, ny as f32);
    let (hw32, ov32, op32) = (hw as f32, overlap as f32, opacity as f32);
    let (lseg32, lseg_ov32, hwfe32) = (lseg as f32, (lseg + overlap) as f32, (hw * feather) as f32);
    for j in 0..bh {
        for i in 0..bw {
            let jj = (x0 + i) as f32;
            let ii = (y0 + j) as f32;
            let rx = jj - p0x32;
            let ry = ii - p0y32;
            let t = rx * ux32 + ry * uy32;
            let s = rx * nx32 + ry * ny32;
            tpix[j * bw + i] = t;
            let d = if t < 0.0 {
                if cap_start {
                    (jj - p0x32).hypot(ii - p0y32)
                } else if t < -ov32 {
                    f32::INFINITY
                } else {
                    s.abs()
                }
            } else if t > lseg32 {
                if cap_end {
                    (jj - p1x32).hypot(ii - p1y32)
                } else if t > lseg_ov32 {
                    f32::INFINITY
                } else {
                    s.abs()
                }
            } else {
                s.abs()
            };
            if d > hw32 {
                continue;
            }
            let weight = if feather <= 0.0 { 1.0f32 } else { ((hw32 - d) / hwfe32).clamp(0.0, 1.0) };
            a_seg[j * bw + i] = op32 * weight;
            any = true;
        }
    }
    if !any {
        return;
    }

    let t_lo = if cap_start { 0.0 } else { -overlap };
    let t_hi = if cap_end { lseg } else { lseg + overlap };
    let nt = (((t_hi - t_lo).ceil() as i64) + 1).max(1) as usize;
    let ns = (((2.0 * hw).round_ties_even() as i64) + 1).max(1) as usize;
    let t_lo32 = t_lo as f32;
    let half_ns = ((ns as f64 - 1.0) * 0.5) as f32;
    let srel: Vec<f32> = (0..ns).map(|k| k as f32 - half_ns).collect();
    let offs32 = [t_thick, 2.0 * t_thick, 3.0 * t_thick, -t_thick, -2.0 * t_thick, -3.0 * t_thick].map(|v| v as f32);
    let per_column: Vec<[f32; 3]> = crate::parx::collect_range(nt, |c| {
        let tc = t_lo32 + c as f32;
        let (cx, cy) = (p0x32 + tc * ux32, p0y32 + tc * uy32);
        let mx: Vec<f32> = srel.iter().map(|s| cx + s * nx32).collect();
        let my: Vec<f32> = srel.iter().map(|s| cy + s * ny32).collect();
        best_offsets(source, w, h, &mx, &my, nx32, ny32, &offs32)
    });

    for j in 0..bh {
        for i in 0..bw {
            let idx = j * bw + i;
            let o = (y0 + j) * w + x0 + i;
            let a = a_seg[idx];
            if a <= alpha[o] {
                continue;
            }
            let jj = (x0 + i) as f32;
            let ii = (y0 + j) as f32;
            let col = ((tpix[idx] - t_lo32).round_ties_even() as i64).clamp(0, nt as i64 - 1) as usize;
            let chosen = per_column[col];
            let mut samples = [0.0f32; 3];
            for (k, sample) in samples.iter_mut().enumerate() {
                *sample = sample_bilinear_reflect101(source, w, h, jj + chosen[k] * nx32, ii + chosen[k] * ny32);
            }
            let healed = median32(&samples);
            let orig = source[o];
            corrected[o] = (1.0 - a) * orig + a * healed;
            alpha[o] = a;
        }
    }
}

/// Heal a straight or bent linear defect on one plane of a frame, in place. Returns the
/// number of pixels whose weight was raised by the heal.
pub fn remove_line_defect_plane(plane: &mut [f32], w: usize, h: usize, line: &LineDefect) -> usize {
    if w == 0 || h == 0 || plane.len() < w * h {
        return 0;
    }
    let (ax, ay) = line.p0;
    let (bx, by) = line.p1;
    if (bx - ax).hypot(by - ay) < 1e-6 {
        return 0;
    }
    let bend = match line.mid {
        Some((mx, my)) => (mx - 0.5 * (ax + bx)).abs() > 0.5 || (my - 0.5 * (ay + by)).abs() > 0.5,
        None => false,
    };
    let (mut verts, tan_a, tan_b) = if bend {
        let (mx, my) = line.mid.unwrap_or((0.5 * (ax + bx), 0.5 * (ay + by)));
        let ctrl = (2.0 * mx - 0.5 * (ax + bx), 2.0 * my - 0.5 * (ay + by));
        let arclen = (ctrl.0 - ax).hypot(ctrl.1 - ay) + (bx - ctrl.0).hypot(by - ctrl.1);
        let n = ((arclen / 24.0) as i64).clamp(4, 64) as usize;
        let mut v = Vec::with_capacity(n + 1);
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let mt = 1.0 - t;
            v.push((mt * mt * ax + 2.0 * mt * t * ctrl.0 + t * t * bx, mt * mt * ay + 2.0 * mt * t * ctrl.1 + t * t * by));
        }
        (v, (ctrl.0 - ax, ctrl.1 - ay), (bx - ctrl.0, by - ctrl.1))
    } else {
        (vec![(ax, ay), (bx, by)], (bx - ax, by - ay), (bx - ax, by - ay))
    };
    if line.full_line {
        if let Some(e) = ray_rect_exit(ax, ay, -tan_a.0, -tan_a.1, w, h) {
            verts.insert(0, e);
        }
        if let Some(e) = ray_rect_exit(bx, by, tan_b.0, tan_b.1, w, h) {
            verts.push(e);
        }
    }

    let source = plane[..w * h].to_vec();
    let mut corrected = source.clone();
    let mut alpha = vec![0.0f32; w * h];
    let nseg = verts.len() - 1;
    for i in 0..nseg {
        blast_segment(
            &source,
            &mut corrected,
            &mut alpha,
            w,
            h,
            verts[i],
            verts[i + 1],
            line.thickness.max(1.0),
            line.feather,
            line.opacity,
            i == 0 && !line.full_line,
            i == nseg - 1 && !line.full_line,
        );
    }
    let touched = alpha.iter().filter(|a| **a > 0.0).count();
    plane[..w * h].copy_from_slice(&corrected);
    touched
}

/// The options of one click of the Blemish Blaster spot heal (`_BlemishWorker`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpotHeal {
    /// Column of the centre of the blemish, in pixels.
    pub x: i64,
    /// Row of the centre of the blemish, in pixels.
    pub y: i64,
    /// Radius of the healed disc, in pixels.
    pub radius: i64,
    /// Width of the soft edge, as a fraction of the radius.
    pub feather: f64,
    /// How much of the healed disc is mixed in, from zero to one.
    pub opacity: f64,
}

impl Default for SpotHeal {
    fn default() -> Self {
        Self { x: 0, y: 0, radius: 12, feather: 0.5, opacity: 1.0 }
    }
}

/// The middle of three samples, which is `np.median` across the three gathered patches.
fn median_of_three(a: f32, b: f32, c: f32) -> f32 {
    let lo = if a < b { a } else { b };
    let hi = if a < b { b } else { a };
    lo.max(if hi < c { hi } else { c })
}

/// `_median_circle`: the median of the samples of the selected channels that fall in the disc of
/// `radius` around `(cx, cy)`, the samples of all the channels pooled together.
#[allow(clippy::too_many_arguments)]
fn disc_median(data: &[f32], w: usize, h: usize, channels: usize, sel: &[usize], cx: i64, cy: i64, radius: i64) -> f32 {
    let y0 = (cy - radius).max(0);
    let y1 = (cy + radius + 1).min(h as i64);
    let x0 = (cx - radius).max(0);
    let x1 = (cx + radius + 1).min(w as i64);
    if y0 >= y1 || x0 >= x1 {
        return 0.0;
    }
    let mut vals: Vec<f32> = Vec::new();
    let plane_len = w * h;
    for &c in sel {
        if c >= channels {
            continue;
        }
        let base = c * plane_len;
        for yy in y0..y1 {
            let dyc = yy - cy;
            for xx in x0..x1 {
                let dxc = xx - cx;
                if dxc * dxc + dyc * dyc <= radius * radius {
                    vals.push(data[base + (yy as usize) * w + xx as usize]);
                }
            }
        }
    }
    if vals.is_empty() {
        return 0.0;
    }
    crate::parx::sort_stable(&mut vals[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let n = vals.len();
    if n % 2 == 1 { vals[n / 2] } else { (vals[n / 2 - 1] + vals[n / 2]) * 0.5 }
}

/// One healed spot of the Blemish Blaster of the reference: six candidate neighbour centres at
/// one and a half radii, the three whose disc median is closest to the median of the blemish, and
/// the per pixel median of those three patches mixed in through a feathered disc.
///
/// The frame is planar, `channels` planes of `w * h` samples; only the planes listed in `sel`
/// are healed, but the disc median pools the samples of all of them. Samples that fall outside
/// the frame are replicate clipped, as the reference does. Returns how many pixels of the disc
/// the blend touched.
pub fn remove_spot(data: &mut [f32], w: usize, h: usize, channels: usize, sel: &[usize], p: &SpotHeal) -> usize {
    if w == 0 || h == 0 || channels == 0 || p.radius < 1 || sel.is_empty() {
        return 0;
    }
    if p.x < 0 || p.y < 0 || p.x >= w as i64 || p.y >= h as i64 {
        return 0;
    }
    if data.len() < w * h * channels {
        return 0;
    }
    let (x, y, radius) = (p.x, p.y, p.radius);
    let mut centers = [(0i64, 0i64); 6];
    for (k, slot) in centers.iter_mut().enumerate() {
        let angle = (k as f64 * 60.0).to_radians();
        let dxo = (angle.cos() * (radius as f64 * 1.5)) as i64;
        let dyo = (angle.sin() * (radius as f64 * 1.5)) as i64;
        *slot = (x + dxo, y + dyo);
    }
    let target = disc_median(data, w, h, channels, sel, x, y, radius);
    let mut order: Vec<(f64, usize)> = centers
        .iter()
        .enumerate()
        .map(|(i, (cx, cy))| {
            let m = disc_median(data, w, h, channels, sel, *cx, *cy, radius);
            ((m - target).abs() as f64, i)
        })
        .collect();
    crate::parx::sort_stable(&mut order[..], |a, b| crate::parx::cmp_nan_last(a.0, b.0).then(a.1.cmp(&b.1)));
    let picked: Vec<(i64, i64)> = order.iter().take(3).map(|(_, i)| centers[*i]).collect();
    if picked.len() < 3 {
        return 0;
    }
    let y0 = (y - radius).max(0);
    let y1 = (y + radius + 1).min(h as i64);
    let x0 = (x - radius).max(0);
    let x1 = (x + radius + 1).min(w as i64);
    if y1 <= y0 || x1 <= x0 {
        return 0;
    }
    let (ph, pw) = ((y1 - y0) as usize, (x1 - x0) as usize);
    let mut alpha = vec![0.0f32; ph * pw];
    let r = radius as f32;
    let feather = p.feather as f32;
    crate::parx::chunks_mut_enum(&mut (alpha)[..], pw, |i, row_out| {
        if i >= ph {
            return;
        }
        let dy = (y0 + i as i64 - y) as f32;
        for j in 0..pw {
            let dx = (x0 + j as i64 - x) as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            let weight = if dist <= r { if p.feather <= 0.0 { 1.0 } else { ((r - dist) / (r * feather)).clamp(0.0, 1.0) } } else { 0.0 };
            row_out[j] = p.opacity as f32 * weight;
        }
    });
    let plane_len = w * h;
    let mut healed = vec![0.0f32; ph * pw];
    for &c in sel {
        if c >= channels {
            continue;
        }
        let base = c * plane_len;
        for i in 0..ph {
            let mut sy = [0usize; 3];
            for (k, (_, cy)) in picked.iter().enumerate() {
                sy[k] = (y0 + i as i64 + (*cy - y)).clamp(0, h as i64 - 1) as usize;
            }
            for j in 0..pw {
                let mut sx = [0usize; 3];
                for (k, (cx, _)) in picked.iter().enumerate() {
                    sx[k] = (x0 + j as i64 + (*cx - x)).clamp(0, w as i64 - 1) as usize;
                }
                healed[i * pw + j] =
                    median_of_three(data[base + sy[0] * w + sx[0]], data[base + sy[1] * w + sx[1]], data[base + sy[2] * w + sx[2]]);
            }
        }
        for i in 0..ph {
            for j in 0..pw {
                let idx = base + (y0 as usize + i) * w + x0 as usize + j;
                let a = alpha[i * pw + j];
                data[idx] = (1.0 - a) * data[idx] + a * healed[i * pw + j];
            }
        }
    }
    alpha.iter().filter(|a| **a > 0.0).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_medians(plane: &[f32], w: usize, h: usize) -> Vec<f64> {
        (0..h).map(|y| median(&plane[y * w..(y + 1) * w])).collect()
    }

    #[test]
    fn the_banding_of_the_rows_is_removed() {
        let (w, h) = (64, 32);
        let mut plane = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                plane[y * w + x] = 0.2 + 0.01 * y as f32 + 0.0005 * x as f32;
            }
        }
        let before = row_medians(&plane, w, h);
        reduce_banding_plane(&mut plane, w, h, &BandingOptions { protect_highlights: false, ..Default::default() });
        let after = row_medians(&plane, w, h);
        let spread_before = before.last().unwrap_or(&0.0) - before.first().unwrap_or(&0.0);
        let spread_after = after.last().unwrap_or(&0.0) - after.first().unwrap_or(&0.0);
        assert!(spread_before.abs() > 0.3, "the frame must show banding, {spread_before}");
        assert!(spread_after.abs() < 1e-5, "the bands must be gone, {spread_after}");
        assert!(plane.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn a_flat_frame_is_left_alone() {
        let (w, h) = (16, 16);
        let mut plane = vec![0.4f32; w * h];
        reduce_banding_plane(&mut plane, w, h, &BandingOptions::default());
        assert!(plane.iter().all(|v| (*v - 0.4).abs() < 1e-6));
    }

    #[test]
    fn half_the_offset_leaves_half_the_banding() {
        let (w, h) = (16, 8);
        let mut plane = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                plane[y * w + x] = 0.2 + 0.02 * y as f32;
            }
        }
        reduce_banding_plane(&mut plane, w, h, &BandingOptions { amount: 0.5, protect_highlights: false, ..Default::default() });
        let meds = row_medians(&plane, w, h);
        let spread = meds.last().copied().unwrap_or(0.0) - meds.first().copied().unwrap_or(0.0);
        let expected = 0.02 * (h - 1) as f64 * 0.5;
        assert!((spread - expected).abs() < 1e-5, "spread {spread} expected {expected}");
    }

    #[test]
    fn a_vertical_band_is_removed_on_the_columns() {
        let (w, h) = (32, 32);
        let mut plane = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                plane[y * w + x] = 0.3 + 0.008 * x as f32;
            }
        }
        reduce_banding_plane(
            &mut plane,
            w,
            h,
            &BandingOptions { protect_highlights: false, axis: BandingAxis::Vertical, ..Default::default() },
        );
        let cols: Vec<f64> = (0..w).map(|x| median(&(0..h).map(|y| plane[y * w + x]).collect::<Vec<_>>())).collect();
        let spread = cols.last().copied().unwrap_or(0.0) - cols.first().copied().unwrap_or(0.0);
        assert!(spread.abs() < 1e-5, "the columns must be flat, {spread}");
    }

    #[test]
    fn the_heal_replaces_the_defect_with_the_neighbours() {
        let (w, h) = (64, 64);
        let mut plane = vec![0.2f32; w * h];
        for x in 0..w {
            plane[32 * w + x] = 0.95;
        }
        let line = LineDefect { p0: (0.0, 32.0), p1: (63.0, 32.0), thickness: 6.0, feather: 0.5, ..Default::default() };
        let touched = remove_line_defect_plane(&mut plane, w, h, &line);
        assert!(touched > 0);
        for x in 8..56 {
            let v = plane[32 * w + x];
            assert!((v - 0.2).abs() < 0.02, "x {x} value {v}");
        }
    }

    #[test]
    fn the_bilinear_sample_follows_the_border_of_opencv() {
        let plane = vec![0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        assert!((sample_bilinear_reflect101(&plane, 3, 3, 0.0, 0.0) - 0.0).abs() < 1e-6);
        assert!((sample_bilinear_reflect101(&plane, 3, 3, -0.5, 0.0) - 0.5).abs() < 1e-6);
        assert!((sample_bilinear_reflect101(&plane, 3, 3, 1.5, 1.5) - 6.0).abs() < 1e-6);
        assert!((sample_bilinear_reflect101(&plane, 3, 3, 2.5, 0.0) - 1.5).abs() < 1e-6);
    }

    #[test]
    fn a_defect_of_zero_length_changes_nothing() {
        let (w, h) = (8, 8);
        let mut plane = vec![0.3f32; w * h];
        let touched = remove_line_defect_plane(&mut plane, w, h, &LineDefect { p0: (2.0, 2.0), p1: (2.0, 2.0), ..Default::default() });
        assert_eq!(touched, 0);
        assert!(plane.iter().all(|v| (*v - 0.3).abs() < 1e-9));
    }

    fn dotted_disc(w: usize, h: usize, cx: i64, cy: i64, radius: i64, clean: f32) -> Vec<f32> {
        let mut plane = vec![clean; w * h];
        for y in (cy - 2)..=(cy + 2) {
            for x in (cx - 2)..=(cx + 2) {
                plane[y as usize * w + x as usize] = 0.95;
            }
        }
        let _ = radius;
        plane
    }

    #[test]
    fn the_spot_heal_replaces_the_blemish_with_its_surroundings() {
        let (w, h) = (64, 64);
        let mut data = dotted_disc(w, h, 32, 32, 8, 0.2);
        let spot = SpotHeal { x: 32, y: 32, radius: 8, feather: 0.5, opacity: 1.0 };
        let touched = remove_spot(&mut data, w, h, 1, &[0], &spot);
        assert!(touched > 0);
        let centre = data[32 * w + 32];
        assert!((centre - 0.2).abs() < 1e-6, "centre {centre}");
        assert!((data[0] - 0.2).abs() < 1e-9);
    }

    #[test]
    fn the_spot_heal_with_no_opacity_changes_nothing() {
        let (w, h) = (32, 32);
        let original = dotted_disc(w, h, 16, 16, 6, 0.3);
        let mut data = original.clone();
        let spot = SpotHeal { x: 16, y: 16, radius: 6, feather: 0.5, opacity: 0.0 };
        assert_eq!(remove_spot(&mut data, w, h, 1, &[0], &spot), 0);
        assert!(data.iter().zip(&original).all(|(a, b)| (*a - *b).abs() < 1e-9));
    }

    #[test]
    fn the_spot_heal_touches_only_the_selected_plane() {
        let (w, h) = (24, 24);
        let planes = [0.1f32, 0.2, 0.3];
        let mut data: Vec<f32> = planes.iter().flat_map(|v| vec![*v; w * h]).collect();
        let centre = 12 * w + 12;
        for c in 0..3usize {
            data[c * w * h + centre] = 0.9;
        }
        let spot = SpotHeal { x: 12, y: 12, radius: 5, feather: 0.0, opacity: 1.0 };
        remove_spot(&mut data, w, h, 3, &[1], &spot);
        assert!((data[centre] - 0.9).abs() < 1e-9, "red {}", data[centre]);
        assert!((data[w * h + centre] - 0.2).abs() < 1e-6, "green {}", data[w * h + centre]);
        assert!((data[2 * w * h + centre] - 0.9).abs() < 1e-9, "blue {}", data[2 * w * h + centre]);
    }

    #[test]
    fn a_spot_outside_the_frame_is_refused() {
        let (w, h) = (16, 16);
        let mut data = vec![0.4f32; w * h];
        assert_eq!(remove_spot(&mut data, w, h, 1, &[0], &SpotHeal { x: 20, y: 4, radius: 4, feather: 0.5, opacity: 1.0 }), 0);
        assert_eq!(remove_spot(&mut data, w, h, 1, &[0], &SpotHeal { x: 4, y: 4, radius: 0, feather: 0.5, opacity: 1.0 }), 0);
    }
}
