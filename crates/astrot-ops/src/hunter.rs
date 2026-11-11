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

use astrot_core::Image;

/// One detected anomaly: the bounding-box keys of the reference (`area` = pixel count).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anomaly {
    pub min_x: usize,
    pub min_y: usize,
    pub max_x: usize,
    pub max_y: usize,
    pub area: usize,
}

// ------------------------------------------------------------------------- helpers

fn median_f32(values: &[f32]) -> f32 {
    let mut v = values.to_vec();
    crate::parx::sort_total(&mut v[..]);
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) * 0.5 }
}

/// `imageops.stretch._sample_flat`: flat stride sampling of at most 400 000 values.
fn sample_flat(x: &[f32]) -> Vec<f32> {
    const MAX_N: usize = 400_000;
    if x.len() <= MAX_N {
        x.to_vec()
    } else {
        let stride = (x.len() / MAX_N).max(1);
        x.iter().step_by(stride).copied().collect()
    }
}

/// `imageops.stretch._robust_sigma_lower_half_fast`: MAD of the lower half of the samples.
fn robust_sigma_lower_half_fast(x: &[f32]) -> f32 {
    let s = sample_flat(x);
    let med = median_f32(&s);
    let lo: Vec<f32> = s.iter().copied().filter(|&v| v <= med).collect();
    let mad = if lo.len() < 16 {
        median_f32(&crate::parx::map_collect(&s[..], |&v| (v - med).abs()))
    } else {
        let med_lo = median_f32(&lo);
        median_f32(&crate::parx::map_collect(&lo[..], |&v| (v - med_lo).abs()))
    };
    1.4826 * mad
}

/// `imageops.stretch._compute_blackpoint_sigma`: robust black point and image median.
fn compute_blackpoint_sigma(plane: &[f32], sigma: f32) -> (f32, f32) {
    let med = median_f32(plane);
    let noise = robust_sigma_lower_half_fast(plane);
    let mut bp = med - sigma * noise;
    let mn = plane.iter().copied().fold(f32::INFINITY, f32::min);
    bp = bp.max(mn).min(0.99);
    (bp, med)
}

/// The engine MTF final formula (`numba_*_final_formula`), with the reference guard.
fn mtf_final(r: f32, med: f32, target: f32) -> f32 {
    let numer = (med - 1.0) * target * r;
    let mut denom = med * (target + r - 1.0) - target * r;
    if denom.abs() < 1e-12 {
        denom = 1e-12;
    }
    numer / denom
}

fn plane_of(img: &Image, c: usize) -> Vec<f32> {
    let np = img.width() * img.height();
    img.data()[c * np..(c + 1) * np].to_vec()
}

fn write_plane(img: &mut Image, c: usize, p: &[f32]) {
    let np = img.width() * img.height();
    img.data_mut()[c * np..(c + 1) * np].copy_from_slice(p);
}

// ------------------------------------------------------------------------- cosmetic

/// `torch_rejection.cosmetic_correction_gpu` (debayered path, stride 1), CPU port.
/// Per channel: cross median m5 of reflected N/S/W/E/C, an average-deviation hot/cold
/// threshold, a structure gate on m5 against the global background, then flagged pixels
/// are replaced by the median of their clean 8-neighbours (falling back to m5).
pub fn cosmetic_correction(img: &mut Image, hot_sigma: f32, cold_sigma: f32, protect_sigma: f32) {
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let np = w * h;
    for c in 0..ch {
        let mut p = plane_of(img, c);
        let med_val = median_f32(&p);
        let avg_dev = p.iter().map(|v| (v - med_val).abs()).sum::<f32>() / np as f32;
        let gs = (w.min(h) / 100).max(1);
        let mut samp = Vec::new();
        for y in (0..h).step_by(gs) {
            for x in (0..w).step_by(gs) {
                samp.push((p[y * w + x] - med_val).abs());
            }
        }
        let robust_sigma = (1.4826 * median_f32(&samp)).max(1e-8);

        // cross of four neighbours with reflect padding; m5 = median of the five samples
        let at = |px: i32, py: i32| -> f32 {
            let rx = if px < 0 {
                -px
            } else if px >= w as i32 {
                2 * (w as i32) - px - 2
            } else {
                px
            } as usize;
            let ry = if py < 0 {
                -py
            } else if py >= h as i32 {
                2 * (h as i32) - py - 2
            } else {
                py
            } as usize;
            p[ry.min(h - 1) * w + rx.min(w - 1)]
        };
        let scale = (avg_dev * hot_sigma).max(avg_dev);
        let protect_thr = med_val + protect_sigma * robust_sigma;
        let mut flagged = vec![false; np];
        let mut m5_map = vec![0.0f32; np];
        for y in 0..h {
            for x in 0..w {
                let (xi, yi) = (x as i32, y as i32);
                let mut five = [at(xi, yi - 1), at(xi, yi + 1), at(xi - 1, yi), at(xi + 1, yi), at(xi, yi)];
                crate::parx::sort_total(&mut five[..]);
                let m5 = five[2];
                m5_map[y * w + x] = m5;
                let center = p[y * w + x];
                let hot = center > m5 + scale;
                let cold = center < m5 - avg_dev * cold_sigma;
                let structure = m5 > protect_thr;
                flagged[y * w + x] = (hot && !structure) || cold;
            }
        }
        // Dense flagged-neighbour handling is replaced in the reference by a sparse gather;
        // each flagged pixel takes the median of its clean 8-neighbours, equivalent here.
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if !flagged[i] {
                    continue;
                }
                let mut clean = Vec::with_capacity(8);
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        let rx = if nx < 0 {
                            -nx
                        } else if nx >= w as i32 {
                            2 * (w as i32) - nx - 2
                        } else {
                            nx
                        } as usize;
                        let ry = if ny < 0 {
                            -ny
                        } else if ny >= h as i32 {
                            2 * (h as i32) - ny - 2
                        } else {
                            ny
                        } as usize;
                        let (rx, ry) = (rx.min(w - 1), ry.min(h - 1));
                        if !flagged[ry * w + rx] {
                            clean.push(p[ry * w + rx]);
                        }
                    }
                }
                p[i] = if clean.is_empty() {
                    m5_map[i]
                } else {
                    // reference: (lower + upper middle of sorted clean values) / 2
                    median_f32(&clean)
                };
            }
        }
        write_plane(img, c, &p);
    }
}

// ------------------------------------------------------------------------- hunter stretch

/// `imageops.stretch.stretch_mono_image(image, target_median, normalize=False,
/// apply_curves=False)`: black point from the robust sigma of the lower half.
pub fn stretch_mono(plane: &[f32], target_median: f32) -> Vec<f32> {
    let (bp, med_img) = compute_blackpoint_sigma(plane, 5.0);
    let denom = (1.0 - bp).max(1e-12);
    let med_rescaled = (med_img - bp) / denom;
    plane
        .iter()
        .map(|&v| {
            let r = (v - bp) / denom;
            mtf_final(r, med_rescaled, target_median).clamp(0.0, 1.0)
        })
        .collect()
}

/// `imageops.stretch.stretch_color_image(image, target_median, linked=False,
/// normalize=False, apply_curves=False)`: per-channel robust black points.
pub fn stretch_color_unlinked(img: &Image, target_median: f32) -> Vec<Vec<f32>> {
    (0..img.channels())
        .map(|c| {
            let plane = plane_of(img, c);
            let (bp, med) = compute_blackpoint_sigma(&plane, 5.0);
            let denom = (1.0 - bp).max(1e-12);
            let med_rescaled = (med - bp) / denom;
            plane
                .iter()
                .map(|&v| {
                    let r = (v - bp) / denom;
                    mtf_final(r, med_rescaled, target_median).clamp(0.0, 1.0)
                })
                .collect()
        })
        .collect()
}

// ------------------------------------------------------------------------- cv2 resize

/// `cv2.resize(..., INTER_AREA)` for a downscale: each destination pixel is the area
/// weighted mean of the source rectangle `[floor(x*s), ceil((x+1)*s))`.
fn resize_area_small(plane: &[f32], w: usize, h: usize, scale: f32) -> (Vec<f32>, usize, usize) {
    let dw = ((w as f32 / scale) as usize).max(1);
    let dh = ((h as f32 / scale) as usize).max(1);
    let mut out = vec![0.0f32; dw * dh];
    for dy in 0..dh {
        let (fy1, fy2) = (dy as f32 * scale, (dy as f32 + 1.0) * scale);
        let (y1, y2) = (fy1.floor() as usize, fy2.ceil() as usize);
        for dx in 0..dw {
            let (fx1, fx2) = (dx as f32 * scale, (dx as f32 + 1.0) * scale);
            let (x1, x2) = (fx1.floor() as usize, fx2.ceil() as usize);
            let mut sum = 0.0f32;
            let mut wsum = 0.0f32;
            for sy in y1..y2.min(h) {
                for sx in x1..x2.min(w) {
                    let wx = (fx2.min(sx as f32 + 1.0) - fx1.max(sx as f32)).max(0.0);
                    let wy = (fy2.min(sy as f32 + 1.0) - fy1.max(sy as f32)).max(0.0);
                    let wgt = wx * wy;
                    sum += plane[sy * w + sx] * wgt;
                    wsum += wgt;
                }
            }
            out[dy * dw + dx] = if wsum > 0.0 { sum / wsum } else { 0.0 };
        }
    }
    (out, dw, dh)
}

/// Lanczos kernel at parameter `a`.
fn lanczos_w(d: f32, a: f32) -> f32 {
    if d.abs() < 1e-7 {
        return 1.0;
    }
    if d.abs() >= a {
        return 0.0;
    }
    let px = std::f32::consts::PI * d;
    let pxa = px / a;
    (px.sin() / px) * (pxa.sin() / pxa)
}

/// `cv2.resize(..., INTER_LANCZOS4)` over `(dw, dh)`, separable, normalized weights,
/// OpenCV's scaled kernel when shrinking (support radius 4/scale).
fn resize_lanczos4(plane: &[f32], w: usize, h: usize, dw: usize, dh: usize) -> Vec<f32> {
    let support = 4.0f32;
    let coeffs = |src_n: usize, dst_n: usize| -> Vec<(usize, Vec<(usize, f32)>)> {
        let scale = src_n as f32 / dst_n as f32;
        let cscale = scale.max(1.0);
        (0..dst_n)
            .map(|x| {
                let center = (x as f32 + 0.5) * scale - 0.5;
                let radius = (support * cscale).ceil() as i32;
                let i0 = (center.ceil() as i32) - radius;
                let i1 = i0 + 2 * radius;
                let mut taps = Vec::new();
                let mut sum = 0.0f32;
                for i in i0..=i1 {
                    let wgt = if scale < 1.0 {
                        lanczos_w(i as f32 - center, support)
                    } else {
                        lanczos_w((i as f32 - center) * scale, support * scale)
                    };
                    if wgt != 0.0 {
                        let ci = i.clamp(0, src_n as i32 - 1) as usize;
                        taps.push((ci, wgt));
                        sum += wgt;
                    }
                }
                if sum.abs() > 1e-9 {
                    for t in &mut taps {
                        t.1 /= sum;
                    }
                }
                (x, taps)
            })
            .collect()
    };
    let cx: Vec<(usize, Vec<(usize, f32)>)> = coeffs(w, dw);
    let cy: Vec<(usize, Vec<(usize, f32)>)> = coeffs(h, dh);
    let mut tmp = vec![0.0f32; h * dw];
    crate::parx::chunks_mut_enum(&mut (tmp)[..], dw, |y, row_out| {
        if y >= h {
            return;
        }
        for (x, taps) in &cx {
            let mut v = 0.0;
            for (sx, wgt) in taps {
                v += plane[y * w + sx] * wgt;
            }
            row_out[*x] = v;
        }
    });
    let mut out = vec![0.0f32; dw * dh];
    for (y, taps) in &cy {
        for x in 0..dw {
            let mut v = 0.0;
            for (sy, wgt) in taps {
                v += tmp[sy * dw + x] * wgt;
            }
            out[y * dw + x] = v;
        }
    }
    out
}

// ------------------------------------------------------------------------- PGR ABE

/// Polynomial design rows of `mosaic_master.build_poly_terms` for degree two.
fn poly_terms_deg2(x: f32, y: f32) -> [f32; 6] {
    [1.0, x, y, x * x, x * y, y * y]
}

/// Householder QR least squares (same solver style as the other the engine ports).
fn least_squares_qr(rows: &[Vec<f64>], values: &[f64]) -> Vec<f64> {
    let n = rows.first().map_or(0, Vec::len);
    let mut a: Vec<Vec<f64>> = rows.to_vec();
    let mut b = values.to_vec();
    for i in 0..n {
        let norm: f64 = a.iter().skip(i).map(|r| r[i] * r[i]).sum::<f64>().sqrt();
        let s = if a[i][i] < 0.0 { -norm } else { norm };
        if s.abs() < 1e-14 {
            continue;
        }
        let v0 = a[i][i] + s;
        let mut v: Vec<f64> = a.iter().skip(i).map(|r| r[i]).collect();
        v[0] = v0;
        let tau: f64 = 2.0 / v.iter().map(|x| x * x).sum::<f64>();
        for j in i..n {
            let dot: f64 = v.iter().zip(a.iter().skip(i)).map(|(vk, r)| vk * r[j]).sum::<f64>() * tau;
            for (k, r) in a.iter_mut().enumerate().skip(i) {
                r[j] -= dot * v[k - i];
            }
        }
        let dotb: f64 = v.iter().zip(b.iter().skip(i)).map(|(vk, bk)| vk * bk).sum::<f64>() * tau;
        for (k, bk) in b.iter_mut().enumerate().skip(i) {
            *bk -= dotb * v[k - i];
        }
    }
    let mut x = vec![0.0f64; n];
    for i in (0..n).rev() {
        let mut s = b[i];
        for j in (i + 1)..n {
            s -= a[i][j] * x[j];
        }
        x[i] = if a[i][i].abs() > 1e-14 { s / a[i][i] } else { 0.0 };
    }
    x
}

/// Seeded selection of the quartile-eligible points: the reference uses an unseeded
/// NumPy default generator (`_generate_sample_points`, rng=None); this port keeps the
/// same eligible set and takes `num_points / 4` of them with a seeded LCG so the port
/// is deterministic (documented deviation of the registry of declared decisions).
struct SeededRng(u64);
impl SeededRng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 11
    }
    fn choose(&mut self, n: usize, k: usize) -> Vec<usize> {
        // partial Fisher-Yates on the index array, as np.random.choice(replace=False)
        let mut idx: Vec<usize> = (0..n).collect();
        let take = k.min(n);
        for i in 0..take {
            let j = i + (self.next() as usize) % (n - i).max(1);
            idx.swap(i, j);
        }
        idx[..take].to_vec()
    }
}

/// `abe._gradient_descent_to_dim_spot` on the luminance of the small image.
fn gradient_descent_to_dim_spot(lum: &[f32], w: usize, h: usize, x: i32, y: i32, patch: i32) -> (i32, i32) {
    let half = patch / 2;
    let patch_median = |px: i32, py: i32| -> f32 {
        let x0 = (px - half).max(0) as usize;
        let x1 = ((px + half + 1) as usize).min(w);
        let y0 = (py - half).max(0) as usize;
        let y1 = ((py + half + 1) as usize).min(h);
        let mut vals = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for yy in y0..y1 {
            vals.extend_from_slice(&lum[yy * w + x0..yy * w + x1]);
        }
        median_f32(&vals)
    };
    let (mut cx, mut cy) = (x.clamp(0, w as i32 - 1), y.clamp(0, h as i32 - 1));
    for _ in 0..500 {
        let cur = patch_median(cx, cy);
        let (mut best, mut best_val) = ((cx, cy), cur);
        for nx in (cx - 1).max(0)..(cx + 2).min(w as i32) {
            for ny in (cy - 1).max(0)..(cy + 2).min(h as i32) {
                if nx == cx && ny == cy {
                    continue;
                }
                let val = patch_median(nx, ny);
                if val < best_val {
                    best_val = val;
                    best = (nx, ny);
                }
            }
        }
        if best == (cx, cy) {
            break;
        }
        let (cxx, cyy) = best;
        cx = cxx;
        cy = cyy;
    }
    (cx, cy)
}

/// `abe._generate_sample_points(small_image, num_points=100, exclusion_mask=None,
/// patch_size=15)` on the luminance plane of the small image (mask skipped by the hunter).
fn generate_sample_points(small: &[Vec<f32>], w: usize, h: usize, num_points: usize, patch: i32, rng: &mut SeededRng) -> Vec<(i32, i32)> {
    let np = w * h;
    let ch = small.len();
    // _to_luminance: mean of the three channels with the Rec.601 weights of the reference
    let lum: Vec<f32> = if ch >= 3 {
        crate::parx::collect_range(np, |i| 0.2989 * small[0][i] + 0.5870 * small[1][i] + 0.1140 * small[2][i])
    } else {
        small[0].clone()
    };
    let border = 10i32;
    let mut pts: Vec<(i32, i32)> = Vec::new();

    // corners
    for (x, y) in
        [(border, border), (w as i32 - border - 1, border), (border, h as i32 - border - 1), (w as i32 - border - 1, h as i32 - border - 1)]
    {
        pts.push(gradient_descent_to_dim_spot(&lum, w, h, x, y, patch));
    }
    // borders: five points on each edge through the descent
    let step = |lo: i32, hi: i32| -> Vec<i32> {
        // np.linspace(lo, hi, 5, dtype=int): cast happens per value

        crate::parx::collect_range(5, |i| (lo as f32 + (hi - lo) as f32 * i as f32 / 4.0) as i32)
    };
    for x in step(border, w as i32 - border - 1) {
        pts.push(gradient_descent_to_dim_spot(&lum, w, h, x, border, patch));
        pts.push(gradient_descent_to_dim_spot(&lum, w, h, x, h as i32 - border - 1, patch));
    }
    for y in step(border, h as i32 - border - 1) {
        pts.push(gradient_descent_to_dim_spot(&lum, w, h, border, y, patch));
        pts.push(gradient_descent_to_dim_spot(&lum, w, h, w as i32 - border - 1, y, patch));
    }

    // quartiles with bright-region avoidance and descent
    for (ys0, ys1, xs0, xs1) in [(0, h / 2, 0, w / 2), (0, h / 2, w / 2, w), (h / 2, h, 0, w / 2), (h / 2, h, w / 2, w)] {
        // _exclude_bright_regions: below the median percentile (exclusion_fraction=0.5)
        let mut sub_vals = Vec::with_capacity((ys1 - ys0) * (xs1 - xs0));
        for y in ys0..ys1 {
            for x in xs0..xs1 {
                sub_vals.push(lum[y * w + x]);
            }
        }
        // np.percentile(flat, 50): the median of the sub-quartile
        let thresh = median_f32(&sub_vals);
        let mut elig: Vec<(i32, i32)> = Vec::new();
        for y in ys0..ys1 {
            for x in xs0..xs1 {
                if lum[y * w + x] < thresh {
                    elig.push((x as i32, y as i32));
                }
            }
        }
        if elig.is_empty() {
            continue;
        }
        let k = (num_points / 4).max(1).min(elig.len());
        let sel = rng.choose(elig.len(), k);
        for si in sel {
            let (gx, gy) = elig[si];
            pts.push(gradient_descent_to_dim_spot(&lum, w, h, gx, gy, patch));
        }
    }

    if pts.is_empty() {
        for y in step(border, h as i32 - border - 1) {
            for x in step(border, w as i32 - border - 1) {
                pts.push((x, y));
            }
        }
    }
    pts
}

/// `mosaic_master.PolyGradientRemoval.process()` with the hunter's parameters
/// (degree 2, downsample 4, 100 samples, patch 15). Returns the corrected planes.
fn poly_gradient_removal(planes: &[Vec<f32>], w: usize, h: usize, downsample: i32, num_samples: usize) -> Vec<Vec<f32>> {
    let np = w * h;
    let ch = planes.len();
    // pixel_math_stretch: min-subtraction per channel + final formula at target 0.25
    let mut stretched: Vec<Vec<f32>> = Vec::with_capacity(ch);
    let mut mins = Vec::with_capacity(ch);
    let mut meds = Vec::with_capacity(ch);
    for p in planes.iter().take(ch) {
        let mn = p.iter().copied().fold(f32::INFINITY, f32::min);
        let mut q: Vec<f32> = crate::parx::map_collect(&p[..], |v| v - mn);
        let med = median_f32(&q);
        crate::parx::each_mut(&mut (q)[..], |v| {
            *v = mtf_final(*v, med, 0.25);
        });
        stretched.push(q);
        mins.push(mn);
        meds.push(med);
    }

    // downsample every channel with INTER_AREA at the given scale
    let scale = downsample.max(1) as f32;
    let mut small: Vec<Vec<f32>> = Vec::with_capacity(ch);
    let (mut dw, mut dh) = (0usize, 0usize);
    for p in stretched.iter().take(ch) {
        let (s, xw, xh) = resize_area_small(p, w, h, scale);
        small.push(s);
        dw = xw;
        dh = xh;
    }

    // sample points + per-channel patch medians + polynomial fit on the small image
    let mut rng = SeededRng(0x5EED_u64);
    let pts = generate_sample_points(&small, dw, dh, num_samples, 15, &mut rng);
    let rows: Vec<Vec<f64>> = crate::parx::map_collect(&pts[..], |p| poly_terms_deg2(p.0 as f32, p.1 as f32).map(|v| v as f64).to_vec());
    let half = 7i32;
    let mut out: Vec<Vec<f32>> = Vec::with_capacity(ch);
    for c in 0..ch {
        let z: Vec<f64> = pts
            .iter()
            .map(|p| {
                let x0 = (p.0 - half).max(0) as usize;
                let x1 = ((p.0 + half + 1) as usize).min(dw);
                let y0 = (p.1 - half).max(0) as usize;
                let y1 = ((p.1 + half + 1) as usize).min(dh);
                let mut vals = Vec::with_capacity((x1 - x0) * (y1 - y0));
                for yy in y0..y1 {
                    vals.extend_from_slice(&small[c][yy * dw + x0..yy * dw + x1]);
                }
                median_f32(&vals) as f64
            })
            .collect();
        let coeffs = least_squares_qr(&rows, &z);
        let mut bg_small = vec![0.0f32; dw * dh];
        crate::parx::chunks_mut_enum(&mut (bg_small)[..], dw, |y, row_out| {
            if y >= dh {
                return;
            }
            for x in 0..dw {
                let t = poly_terms_deg2(x as f32, y as f32);
                row_out[x] = (0..6).map(|k| t[k] as f64 * coeffs[k]).sum::<f64>() as f32;
            }
        });
        // upscale to the full size with INTER_LANCZOS4 and subtract
        let bg = resize_lanczos4(&bg_small, dw, dh, w, h);
        let mut after: Vec<f32> = crate::parx::collect_range(np, |i| stretched[c][i] - bg[i]);
        // re-normalize the median to the stretched median (global, as np.median on 3ch too
        // in the reference; per channel here keeps the same behaviour on RGB: the reference
        // computes np.median(after_poly) over the WHOLE array and shifts)
        let orig_median = median_f32(&stretched[c]);
        let cmed = median_f32(&after);
        let diff = orig_median - cmed;
        crate::parx::each_mut(&mut (after)[..], |v| {
            *v = (*v + diff).clamp(0.0, 1.0);
        });
        // unstretch_image: per-channel inverse formula, plus the original min
        let med_stretched = median_f32(&after);
        let orig_med = meds[c];
        let orig_min = mins[c];
        let mut done = after.clone();
        if med_stretched != 0.0 && orig_med != 0.0 {
            crate::parx::each_mut(&mut (done)[..], |v| {
                let numerator = (med_stretched - 1.0) * orig_med * *v;
                let mut denominator = med_stretched * (orig_med + *v - 1.0) - orig_med * *v;
                if denominator == 0.0 {
                    denominator = 1e-6;
                }
                *v = numerator / denominator;
            });
            crate::parx::each_mut(&mut (done)[..], |v| {
                *v += orig_min;
            });
        }
        crate::parx::each_mut(&mut (done)[..], |v| {
            *v = v.clamp(0.0, 1.0);
        });
        out.push(done);
    }
    // mono reference note: the channel was replicated to 3 and averaged back (identity)
    out
}

// ------------------------------------------------------------------------- pipeline

/// Background neutralization of `preprocessImage` (RGB inputs only): a centred 10%
/// sample region, per-channel medians shifted so their means coincide.
fn neutralize_rgb(planes: &mut [Vec<f32>], w: usize, h: usize) {
    if planes.len() < 3 {
        return;
    }
    let (sx, sy) = ((w as f32 * 0.45) as usize, (h as f32 * 0.45) as usize);
    let (sw, shh) = (((w as f32 * 0.1) as usize).max(1), ((h as f32 * 0.1) as usize).max(1));
    let mut meds = [0.0f32; 3];
    for c in 0..3 {
        let mut vals = Vec::with_capacity(sw * shh);
        for y in sy..sy + shh {
            for x in sx..sx + sw {
                vals.push(planes[c][y * w + x]);
            }
        }
        meds[c] = median_f32(&vals);
    }
    let avg = (meds[0] + meds[1] + meds[2]) / 3.0;
    for c in 0..3 {
        let diff = meds[c] - avg;
        let mut denominator = 1.0 - diff;
        if denominator.abs() < 1e-8 {
            denominator = 1e-8;
        }
        crate::parx::each_mut(&mut (planes[c])[..], |v| {
            *v = ((*v - diff) / denominator).clamp(0.0, 1.0);
        });
    }
}

/// `preprocessImage(img)`: neutralize (RGB only), ABE (PolyGradientRemoval 2/4/100),
/// then the engine MTF stretch at target median 0.25.
pub fn hunter_preprocess(img: &Image) -> Vec<Vec<f32>> {
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let mut planes: Vec<Vec<f32>> = crate::parx::collect_range(ch, |c| plane_of(img, c));
    neutralize_rgb(&mut planes, w, h);
    let abe = poly_gradient_removal(&planes, w, h, 4, 100);
    // the hunter stretches with imageops.stretch (mono replicated to 3 channels)
    if abe.len() >= 3 {
        stretch_color_unlinked_planes(&abe)
    } else {
        let s = stretch_mono(&abe[0], 0.25);
        vec![s.clone(), s.clone(), s]
    }
}

fn stretch_color_unlinked_planes(planes: &[Vec<f32>]) -> Vec<Vec<f32>> {
    planes
        .iter()
        .map(|p| {
            let (bp, med) = compute_blackpoint_sigma(p, 5.0);
            let denom = (1.0 - bp).max(1e-12);
            let med_rescaled = (med - bp) / denom;
            p.iter()
                .map(|&v| {
                    let r = (v - bp) / denom;
                    mtf_final(r, med_rescaled, 0.25).clamp(0.0, 1.0)
                })
                .collect()
        })
        .collect()
}

/// Reference grayscale (`to_grayscale`): the mean of the three channels.
fn to_grayscale(planes: &[Vec<f32>]) -> Vec<f32> {
    let np = planes[0].len();
    if planes.len() >= 3 {
        crate::parx::collect_range(np, |i| (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0)
    } else {
        planes[0].clone()
    }
}

/// `detectAnomaliesConnected`: threshold mask, 5% border suppression, 8-way connected
/// components, keep `area >= 25` and `width, height <= 200`.
pub fn detect_anomalies(diff: &[f32], w: usize, h: usize, threshold: f32) -> Vec<Anomaly> {
    let (bx, by) = ((0.05 * w as f32) as usize, (0.05 * h as f32) as usize);
    let mut mask = vec![false; w * h];
    crate::parx::chunks_mut_enum(&mut (mask)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            if x < bx || x >= w - bx || y < by || y >= h - by {
                continue;
            }
            row_out[x] = diff[y * w + x] > threshold;
        }
    });
    // iterative 8-way label propagation onto a f32 label image (two-pass union-find)
    let mut labels = vec![0usize; w * h];
    let mut next_label = 1usize;
    let mut parent = vec![0usize; w * h + 1];
    for y in 0..h {
        for x in 0..w {
            if !mask[y * w + x] {
                continue;
            }
            let mut nb = Vec::with_capacity(4);
            if x > 0 && labels[y * w + x - 1] != 0 {
                nb.push(labels[y * w + x - 1]);
            }
            if y > 0 {
                if x > 0 && labels[(y - 1) * w + x - 1] != 0 {
                    nb.push(labels[(y - 1) * w + x - 1]);
                }
                if labels[(y - 1) * w + x] != 0 {
                    nb.push(labels[(y - 1) * w + x]);
                }
                if x + 1 < w && labels[(y - 1) * w + x + 1] != 0 {
                    nb.push(labels[(y - 1) * w + x + 1]);
                }
            }
            if nb.is_empty() {
                labels[y * w + x] = next_label;
                parent[next_label] = next_label;
                next_label += 1;
            } else {
                // `nb` is non-empty on this branch by construction.
                let root_min = nb.iter().map(|&l| find_root(&mut parent, l)).min().unwrap_or_default();
                labels[y * w + x] = root_min;
                for &l in &nb {
                    let r = find_root(&mut parent, l);
                    if r != root_min {
                        parent[r] = root_min;
                    }
                }
            }
        }
    }
    // gather stats per root label
    let mut stats: std::collections::BTreeMap<usize, (usize, usize, usize, usize, usize)> = Default::default();
    for y in 0..h {
        for x in 0..w {
            let l = labels[y * w + x];
            if l == 0 {
                continue;
            }
            let r = find_root(&mut parent, l);
            let e = stats.entry(r).or_insert((usize::MAX, usize::MAX, 0, 0, 0));
            e.0 = e.0.min(x);
            e.1 = e.1.min(y);
            e.2 = e.2.max(x);
            e.3 = e.3.max(y);
            e.4 += 1;
        }
    }
    stats
        .values()
        .filter(|(min_x, min_y, max_x, max_y, area)| *area >= 25 && (max_x - min_x + 1) <= 200 && (max_y - min_y + 1) <= 200)
        .map(|(min_x, min_y, max_x, max_y, area)| Anomaly { min_x: *min_x, min_y: *min_y, max_x: *max_x, max_y: *max_y, area: *area })
        .collect()
}

fn find_root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The whole search of `runSearch` for one search image against the reference:
/// optional cosmetic correction on the search image, the full preprocessing of both,
/// `subtractImagesOnce` (positive differences only) and the connected-component scan.
pub fn supernova_hunt(reference: &Image, search: &Image, threshold: f32, cosmetic: bool) -> Vec<Anomaly> {
    let mut search_img = search.clone();
    if cosmetic {
        cosmetic_correction(&mut search_img, 5.0, 5.0, 5.0);
    }
    let ref_planes = hunter_preprocess(reference);
    let sea_planes = hunter_preprocess(&search_img);
    // reference dimension guard: the two frames must match, as the Python subtraction would
    if search_img.width() != reference.width() || search_img.height() != reference.height() {
        return Vec::new();
    }
    let ref_gray = to_grayscale(&ref_planes);
    let sea_gray = to_grayscale(&sea_planes);
    let diff: Vec<f32> = ref_gray.iter().zip(&sea_gray).map(|(&r, &s)| (s - r).clamp(0.0, 1.0)).collect();
    detect_anomalies(&diff, search_img.width(), search_img.height(), threshold)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn synthetic_field(w: usize, h: usize) -> Image {
        // smooth gradient + deterministic faint stars, flat-ish after ABE
        let mut d = vec![0.0f32; w * h * 3];
        let np = w * h;
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let g1 = 0.02 * (x as f32 / w as f32) + 0.02 * (y as f32 / h as f32);
                d[i] = 0.05 + g1;
                d[np + i] = 0.05 + g1 * 0.8;
                d[2 * np + i] = 0.05 + g1 * 0.6;
            }
        }
        for i in 0..np {
            // faint stars at fixed positions (value ~0.6, radius 2)
            let stars = [(w / 4, h / 4), (w * 3 / 5, h / 3), (w / 2, h * 2 / 3)];
            for (sx, sy) in stars {
                let (dx, dy) = ((i % w) as i32 - sx as i32, (i / w) as i32 - sy as i32);
                if dx * dx + dy * dy <= 4 {
                    let v = 0.6 - (dx * dx + dy * dy) as f32 * 0.05;
                    d[i] = v;
                    d[np + i] = v;
                    d[2 * np + i] = v;
                }
            }
        }
        Image::from_planar(w, h, 3, d).unwrap()
    }

    #[test]
    fn no_change_means_no_anomalies() {
        let f = synthetic_field(160, 120);
        let anomalies = supernova_hunt(&f, &f, 0.1, false);
        assert!(anomalies.is_empty(), "identical frames must yield no anomaly: {anomalies:?}");
    }

    #[test]
    fn finds_an_added_point_source() {
        let (w, h) = (160, 120);
        let f = synthetic_field(w, h);
        let mut g = f.clone();
        // new 5x5 bright spot (25 pixels, the reference area floor) inside the border band
        let np = w * h;
        let (cx, cy) = (w / 2, h / 2);
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let i = ((cy as i32 + dy) as usize) * w + (cx as i32 + dx) as usize;
                for c in 0..3 {
                    g.data_mut()[c * np + i] = (g.data_mut()[c * np + i] + 0.8).clamp(0.0, 1.0);
                }
            }
        }
        let anomalies = supernova_hunt(&f, &g, 0.1, false);
        assert_eq!(anomalies.len(), 1, "expected the added spot, got {anomalies:?}");
        let a = anomalies[0];
        assert!(a.min_x <= cx && cx <= a.max_x);
        assert!(a.min_y <= cy && cy <= a.max_y);
        assert!(a.area >= 25);
    }

    #[test]
    fn cosmetic_replaces_only_the_spike() {
        let (w, h) = (40, 40);
        let mut d = vec![0.5f32; w * h];
        d[12 * w + 12] = 1.0; // hot spike
        d[20 * w + 25] = 0.0; // cold pixel
        let mut img = Image::from_planar(w, h, 1, d).unwrap();
        cosmetic_correction(&mut img, 5.0, 5.0, 5.0);
        let p = img.data();
        assert!(p[12 * w + 12] < 0.9);
        assert!(p[20 * w + 25] > 0.1);
        assert!((p[5 * w + 5] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn stretch_mono_maps_median_to_target() {
        let plane: Vec<f32> = (0..1000).map(|i| 0.005 * (i % 50) as f32 + 0.05).collect();
        let out = stretch_mono(&plane, 0.25);
        let med = median_f32(&out);
        assert!((med - 0.25).abs() < 0.03, "stretched median {med}");
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
    }
}
