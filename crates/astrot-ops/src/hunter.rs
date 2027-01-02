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

use astrot_core::Image;

/// One detection of the difference image, the dictionary of the reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detection {
    pub min_x: usize,
    pub min_y: usize,
    pub max_x: usize,
    pub max_y: usize,
    /// Pixels above the threshold (before the connecting dilation).
    pub area: usize,
    pub cx: f64,
    pub cy: f64,
    /// Peak of the matched-filtered difference over its robust sigma.
    pub peak_sigma: f64,
    /// Peak of the raw difference over the sigma of the difference.
    pub raw_sigma: f64,
}

// ------------------------------------------------------------------------- helpers

fn median_f32_inplace(v: &mut [f32]) -> f32 {
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    let mid = n / 2;
    let (left, hi_ref, _) = v.select_nth_unstable_by(mid, f32::total_cmp);
    let hi = *hi_ref;
    if n % 2 == 1 {
        hi
    } else {
        let lo = left.iter().copied().max_by(f32::total_cmp).unwrap_or(hi);
        (lo + hi) * 0.5
    }
}

fn median_f32(values: &[f32]) -> f32 {
    let mut v = values.to_vec();
    median_f32_inplace(&mut v)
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
    let source = &*img;
    let corrected = crate::parx::task_range(ch, |c| {
        let p = plane_of(source, c);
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
        crate::parx::chunks_mut_enum2(&mut m5_map[..], &mut flagged[..], w, |y, m5_row, flag_row| {
            let yi = y as i32;
            let p_row = &p[y * w..y * w + w];
            for x in 0..w {
                let xi = x as i32;
                let mut five = [at(xi, yi - 1), at(xi, yi + 1), at(xi - 1, yi), at(xi + 1, yi), at(xi, yi)];
                five.sort_unstable_by(f32::total_cmp);
                let m5 = five[2];
                m5_row[x] = m5;
                let center = p_row[x];
                let hot = center > m5 + scale;
                let cold = center < m5 - avg_dev * cold_sigma;
                let structure = m5 > protect_thr;
                flag_row[x] = (hot && !structure) || cold;
            }
        });
        // Dense flagged-neighbour handling is replaced in the reference by a sparse gather;
        // each flagged pixel takes the median of its clean 8-neighbours, equivalent here.
        let mut out_p = p.clone();
        crate::parx::chunks_exact_mut_enum(&mut out_p, w, |y, row| {
            for (x, slot) in row.iter_mut().enumerate() {
                let i = y * w + x;
                if !flagged[i] {
                    continue;
                }
                let mut clean = [0.0f32; 8];
                let mut n_clean = 0usize;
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
                            clean[n_clean] = p[ry * w + rx];
                            n_clean += 1;
                        }
                    }
                }
                *slot = if n_clean == 0 {
                    m5_map[i]
                } else {
                    // reference: (lower + upper middle of sorted clean values) / 2
                    median_f32_inplace(&mut clean[..n_clean])
                };
            }
        });
        out_p
    });
    for (c, plane) in corrected.iter().enumerate() {
        write_plane(img, c, plane);
    }
}

// ------------------------------------------------------------------------- hunter stretch

// ------------------------------------------------------------------------- pipeline

/// The knobs of the detection stage, with the defaults of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectParams {
    pub k_sigma: f64,
    pub min_area: usize,
    pub max_dim: usize,
    pub border_frac: f64,
    pub star_grow_px: usize,
    pub psf_sigma: f64,
}

impl Default for DetectParams {
    fn default() -> Self {
        Self { k_sigma: 5.0, min_area: 5, max_dim: 200, border_frac: 0.05, star_grow_px: 4, psf_sigma: 1.5 }
    }
}

/// How a search frame was put on the photometric system of the reference.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchInfo {
    pub gain: f64,
    pub bg_ref: f64,
    pub bg_search: f64,
    pub noise_ref: f64,
    pub noise_search: f64,
    pub n_stars: usize,
    pub method: &'static str,
}

/// `_bin_image`: the block mean of `factor` x `factor` pixels (the frame trimmed to a multiple of
/// it), with the summation order of NumPy: a mono frame through the reduction of the last axis,
/// every plane of a colour frame summed block row by block row.
pub fn bin_image(img: &Image, factor: usize) -> Image {
    if factor <= 1 {
        return img.clone();
    }
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let (bw, bh) = (w / factor, h / factor);
    if bw == 0 || bh == 0 {
        return img.clone();
    }
    let count = (factor * factor) as f64;
    let mut data = Vec::with_capacity(bw * bh * c);
    for ch in 0..c {
        let plane = plane_of(img, ch);
        if c == 1 {
            data.extend(crate::isophote::downsample_mean(&plane, w, h, factor).0);
        } else {
            data.extend(crate::parx::collect_range(bw * bh, |k| {
                let (i, j) = (k % bw, k / bw);
                let mut s = 0.0f32;
                for dj in 0..factor {
                    for di in 0..factor {
                        s += plane[(j * factor + dj) * w + i * factor + di];
                    }
                }
                (f64::from(s) / count) as f32
            }));
        }
    }
    img.with_data(bw, bh, c, data).unwrap_or_else(|_| img.clone())
}

/// `_to_grayscale`: the mean of the three channels (summed in order, divided in double precision).
pub fn grayscale(img: &Image) -> Vec<f32> {
    if img.channels() < 3 {
        return plane_of(img, 0);
    }
    let (r, g, b) = (plane_of(img, 0), plane_of(img, 1), plane_of(img, 2));
    crate::parx::collect_range(r.len(), |k| (f64::from(r[k] + g[k] + b[k]) / 3.0) as f32)
}

/// `np.median` of a double precision sample.
fn median64(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    let n = s.len();
    let Some((lo, hi)) = crate::parx::mid_pair_total64(&mut s[..]) else { return f64::NAN };
    if n % 2 == 1 { hi } else { (lo + hi) / 2.0 }
}

/// `_sigma_clipped_stats`: median and MAD sigma, the sample thinned to at most `max_samples`
/// values and clipped at `sigma` MAD sigmas `iters` times.
pub fn sigma_clipped_stats(a: &[f32], sigma: f64, iters: usize, max_samples: usize) -> (f64, f64) {
    let mut d: Vec<f32> = a.iter().copied().filter(|v| v.is_finite()).collect();
    if d.is_empty() {
        return (0.0, 1e-6);
    }
    if d.len() > max_samples {
        let step = (d.len() as f64 / max_samples as f64).ceil() as usize;
        d = d.into_iter().step_by(step).collect();
    }
    let mut med = f64::from(astrot_cv::fops::np_median(&d));
    let mut sig = 1e-6;
    let mut dev = Vec::with_capacity(d.len());
    for _ in 0..iters {
        let m32 = astrot_cv::fops::np_median(&d);
        med = f64::from(m32);
        dev.resize(d.len(), 0.0);
        crate::parx::each_mut_zip(&mut dev[..], &d[..], |o, &v| *o = (v - m32).abs());
        sig = f64::from(astrot_cv::fops::np_median(&dev) * 1.4826f32);
        if sig <= 0.0 {
            sig = 1e-6;
            break;
        }
        let lim = (sigma * sig) as f32;
        let kept = crate::parx::count(&dev, |&v| v <= lim);
        if kept == d.len() || kept < 32 {
            break;
        }
        let mut write = 0usize;
        for read in 0..d.len() {
            if dev[read] <= lim {
                d[write] = d[read];
                write += 1;
            }
        }
        d.truncate(write);
    }
    (med, sig.max(1e-6))
}

/// `cv2.dilate` / `cv2.erode` of a mask with the ellipse of side `2 r + 1`.
fn morph_mask(m: &[bool], w: usize, h: usize, r: usize, erode: bool) -> Vec<bool> {
    let src: Vec<f32> = crate::parx::map_collect(m, |&b| if b { 1.0 } else { 0.0 });
    let mut out = vec![0.0f32; m.len()];
    astrot_cv::morph::morph_32f(&src, &mut out, w, h, 1, 2 * r + 1, 1, erode);
    crate::parx::map_collect(&out, |&v| v > 0.5)
}

/// Under this a pixel holds no data: the border an alignment leaves.
const EMPTY: f32 = 1e-7;

/// The samples of `a` where `has` says there is data; all of them when nothing is empty.
fn with_data<'a>(a: &'a [f32], has: &[bool]) -> std::borrow::Cow<'a, [f32]> {
    if has.iter().all(|v| *v) || !has.iter().any(|v| *v) {
        return a.into();
    }
    a.iter().zip(has).filter(|(_, h)| **h).map(|(v, _)| *v).collect::<Vec<f32>>().into()
}

/// `_build_star_mask(ref, k_sigma=10, dilate_px=0)`: the reference above its median plus
/// `k_sigma` clipped sigmas, both of the part that holds data.
pub fn star_mask(gray: &[f32], k_sigma: f64) -> Vec<bool> {
    let has: Vec<bool> = crate::parx::map_collect(gray, |v| v.abs() > EMPTY);
    let (med, sig) = sigma_clipped_stats(&with_data(gray, &has), 3.0, 5, 400_000);
    let t = (med + k_sigma * sig) as f32;
    crate::parx::map_collect(gray, |&v| v > t)
}

/// `_find_photometry_sources`: compact, unsaturated blobs of the reference, largest first.
fn photometry_sources(img: &[f32], w: usize, h: usize, bg: f64, noise: f64) -> Vec<(f64, f64)> {
    let t = (bg + 15.0 * noise) as f32;
    let m: Vec<bool> = crate::parx::map_collect(img, |&v| v > t);
    if !m.iter().any(|b| *b) {
        return Vec::new();
    }
    let edge = 12.0;
    let mut out: Vec<(f64, f64, usize)> = astrot_cv::ocv::connected_components_stats_8(&m, w, h)
        .into_iter()
        .filter(|c| (4..=2000).contains(&c.area) && c.width <= 40 && c.height <= 40)
        .filter(|c| edge <= c.cx && c.cx < w as f64 - edge && edge <= c.cy && c.cy < h as f64 - edge)
        .map(|c| (c.cx, c.cy, c.area))
        .collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.2));
    out.truncate(400);
    out.into_iter().map(|(x, y, _)| (x, y)).collect()
}

/// `_aperture_flux`: the background-subtracted sum over the square of half side `r`.
#[allow(clippy::too_many_arguments)]
fn aperture_flux(img: &[f32], w: usize, h: usize, cx: f64, cy: f64, bg: f64, r: i64) -> f64 {
    let (rx, ry) = (cx.round_ties_even() as i64, cy.round_ties_even() as i64);
    let (x0, x1) = ((rx - r).max(0), (rx + r + 1).min(w as i64));
    let (y0, y1) = ((ry - r).max(0), (ry + r + 1).min(h as i64));
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    // `img[y0:y1, x0:x1] - bg` is a new contiguous array: `np.sum` adds it in one pairwise pass.
    let b = bg as f32;
    let patch: Vec<f32> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| img[y as usize * w + x as usize] - b)).collect();
    f64::from(0.0 + astrot_cv::fops::pairwise_sum(&patch))
}

/// `_photometric_match`: the search frame rescaled to the reference by the clipped median of the
/// flux ratios of the reference stars (the ratio of the noises when too few stars qualify). Only
/// the part of the field that both frames hold is looked at.
pub fn photometric_match(search: &[f32], reference: &[f32], w: usize, h: usize, aperture: i64) -> (Vec<f32>, MatchInfo) {
    let both: Vec<bool> = crate::parx::collect_range(w * h, |k| search[k].abs() > EMPTY && reference[k].abs() > EMPTY);
    let whole = both.iter().all(|v| *v);
    let (bg_r, nz_r) = sigma_clipped_stats(&with_data(reference, &both), 3.0, 5, 400_000);
    let (bg_s, nz_s) = sigma_clipped_stats(&with_data(search, &both), 3.0, 5, 400_000);
    let mut info = MatchInfo { gain: 1.0, bg_ref: bg_r, bg_search: bg_s, noise_ref: nz_r, noise_search: nz_s, n_stars: 0, method: "none" };
    let npix = ((2 * aperture + 1) * (2 * aperture + 1)) as f64;
    let mut ratios = Vec::new();
    for (cx, cy) in photometry_sources(reference, w, h, bg_r, nz_r) {
        // the whole square of the star, in both frames
        let inside = |y: i64| {
            let row = (cy.round_ties_even() as i64 + y) * w as i64 + cx.round_ties_even() as i64;
            both.get((row - aperture).max(0) as usize..=(row + aperture).max(0) as usize).is_some_and(|r| r.iter().all(|v| *v))
        };
        if !whole && !(-aperture..=aperture).all(inside) {
            continue;
        }
        let f_r = aperture_flux(reference, w, h, cx, cy, bg_r, aperture);
        let f_s = aperture_flux(search, w, h, cx, cy, bg_s, aperture);
        if f_r <= 0.0 || f_s <= 0.0 || f_r < 10.0 * nz_r * npix.sqrt() || f_s < 10.0 * nz_s * npix.sqrt() {
            continue;
        }
        ratios.push(f_r / f_s);
    }
    let gain = if ratios.len() >= 5 {
        let mut r = ratios;
        for _ in 0..2 {
            let m = median64(&r);
            let dev: Vec<f64> = r.iter().map(|v| (v - m).abs()).collect();
            let s = median64(&dev) * 1.4826;
            if s <= 0.0 {
                break;
            }
            let keep: Vec<bool> = dev.iter().map(|d| *d <= 3.0 * s).collect();
            let kept = keep.iter().filter(|k| **k).count();
            if kept == r.len() || kept < 5 {
                break;
            }
            r = r.iter().zip(&keep).filter(|(_, k)| **k).map(|(v, _)| *v).collect();
        }
        let g = median64(&r);
        info.n_stars = r.len();
        if !g.is_finite() || g <= 0.0 {
            info.method = "fallback-unity";
            1.0
        } else {
            info.method = "stars";
            g
        }
    } else {
        info.method = "noise-ratio-fallback";
        info.n_stars = ratios.len();
        nz_r / nz_s.max(1e-9)
    };
    info.gain = gain;
    let (bs, g32, br) = (bg_s as f32, gain as f32, bg_r as f32);
    (crate::parx::map_collect(search, |&v| (v - bs) * g32 + br), info)
}

/// `_worker_make_diff`: the matched search frame minus the reference, zero where either frame is
/// empty or not finite (eroded by a 9x9 ellipse), with the clipped sigma of the valid pixels.
pub fn make_diff(search: &[f32], reference: &[f32], w: usize, h: usize, aperture: i64) -> (Vec<f32>, Vec<bool>, f64, MatchInfo) {
    let (matched, info) = photometric_match(search, reference, w, h, aperture);
    let raw: Vec<f32> = crate::parx::collect_range(w * h, |k| matched[k] - reference[k]);
    let mut valid: Vec<bool> = crate::parx::collect_range(w * h, |k| {
        raw[k].is_finite() && search[k].is_finite() && reference[k].is_finite() && search[k].abs() > EMPTY && reference[k].abs() > EMPTY
    });
    if !valid.iter().all(|v| *v) {
        valid = morph_mask(&valid, w, h, 4, true);
    }
    let diff: Vec<f32> = crate::parx::collect_range(w * h, |k| if valid[k] { raw[k] } else { 0.0 });
    let sample: Vec<f32> =
        if valid.iter().any(|v| *v) { diff.iter().zip(&valid).filter(|(_, v)| **v).map(|(d, _)| *d).collect() } else { diff.clone() };
    let (_, sigma) = sigma_clipped_stats(&sample, 3.0, 5, 400_000);
    (diff, valid, sigma, info)
}

/// `_detect_on_diff`: the difference filtered by the Gaussian of the PSF, thresholded at
/// `k_sigma` clipped sigmas, the grown star mask and the border removed, the pixels joined by a
/// 3x3 ellipse into components, the components kept by area and size, brightest first.
pub fn detect_on_diff(diff: &[f32], valid: &[bool], sigma: f64, stars: &[bool], w: usize, h: usize, p: &DetectParams) -> Vec<Detection> {
    let det = if p.psf_sigma > 0.0 {
        let ks = 2 * ((3.0 * p.psf_sigma).round_ties_even() as usize).max(1) + 1;
        let k = astrot_cv::smooth::gaussian_kernel(ks, p.psf_sigma);
        astrot_cv::smooth::sep_filter_32f_border(diff, w, h, &k, astrot_cv::smooth::SepBorder::Replicate)
    } else {
        diff.to_vec()
    };
    let has_valid = valid.len() == det.len() && valid.iter().any(|v| *v);
    let sample: Vec<f32> = if has_valid { det.iter().zip(valid).filter(|(_, v)| **v).map(|(d, _)| *d).collect() } else { det.clone() };
    let (med_d, sig_d) = sigma_clipped_stats(&sample, 3.0, 5, 400_000);
    let t = (med_d + p.k_sigma * sig_d) as f32;
    let use_stars = stars.len() == det.len();
    let grown = if use_stars && p.star_grow_px > 0 { morph_mask(stars, w, h, p.star_grow_px, false) } else { stars.to_vec() };
    let (bx, by) = ((p.border_frac * w as f64) as usize, (p.border_frac * h as f64) as usize);
    let mut raw = vec![false; w * h];
    crate::parx::chunks_mut_enum(&mut raw[..], w, |y, row| {
        if by > 0 && (y < by || y >= h - by) {
            return;
        }
        let base = y * w;
        for (x, slot) in row.iter_mut().enumerate() {
            let k = base + x;
            *slot = det[k] > t && (!has_valid || valid[k]) && !(use_stars && grown[k]) && !(bx > 0 && (x < bx || x >= w - bx));
        }
    });
    if !raw.iter().any(|v| *v) {
        return Vec::new();
    }
    let conn = morph_mask(&raw, w, h, 1, false);
    let (labels, comps) = astrot_cv::ocv::connected_components_labels_8(&conn, w, h);
    let mut counts = vec![0usize; comps.len() + 1];
    for (k, &r) in raw.iter().enumerate() {
        if r {
            counts[labels[k]] += 1;
        }
    }
    let mut out = Vec::new();
    for (i, c) in comps.iter().enumerate() {
        let area = counts[i + 1];
        if area < p.min_area || c.width > p.max_dim || c.height > p.max_dim {
            continue;
        }
        let (mut peak_f, mut peak_r) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        for y in c.top..(c.top + c.height).min(h) {
            for x in c.left..(c.left + c.width).min(w) {
                peak_f = peak_f.max(det[y * w + x]);
                peak_r = peak_r.max(diff[y * w + x]);
            }
        }
        out.push(Detection {
            min_x: c.left,
            min_y: c.top,
            max_x: c.left + c.width - 1,
            max_y: c.top + c.height - 1,
            area,
            cx: c.cx,
            cy: c.cy,
            peak_sigma: f64::from(peak_f) / sig_d.max(1e-12),
            raw_sigma: f64::from(peak_r) / sigma.max(1e-12),
        });
    }
    out.sort_by(|a, b| b.peak_sigma.total_cmp(&a.peak_sigma));
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn field(w: usize, h: usize, extra: Option<(f64, f64)>) -> Vec<f32> {
        let mut v = vec![0.0f32; w * h];
        let stars = [(30.0, 40.0), (90.0, 25.0), (60.0, 80.0), (120.0, 100.0), (20.0, 110.0), (100.0, 60.0)];
        for j in 0..h {
            for i in 0..w {
                let n = (((i * 7919 + j * 104_729) % 1000) as f32 / 1000.0 - 0.5) * 0.004;
                let mut s = 0.1f32 + n;
                for &(sx, sy) in stars.iter().chain(extra.iter()) {
                    let d2 = (i as f64 - sx).powi(2) + (j as f64 - sy).powi(2);
                    s += (0.6 * (-d2 / 4.5).exp()) as f32;
                }
                v[j * w + i] = s;
            }
        }
        v
    }

    #[test]
    fn a_new_point_source_is_the_one_detection() {
        let (w, h) = (150usize, 130usize);
        let reference = field(w, h, None);
        let search = field(w, h, Some((75.0, 50.0)));
        let stars = star_mask(&reference, 10.0);
        let (diff, valid, sigma, _) = make_diff(&search, &reference, w, h, 3);
        let found = detect_on_diff(&diff, &valid, sigma, &stars, w, h, &DetectParams::default());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].cx - 75.0).abs() < 1.5 && (found[0].cy - 50.0).abs() < 1.5);
    }

    #[test]
    fn the_part_without_data_does_not_count() {
        let (w, h) = (150usize, 130usize);
        let mut reference = field(w, h, None);
        let mut search: Vec<f32> = field(w, h, Some((75.0, 50.0))).iter().map(|v| v * 0.5 + 0.02).collect();
        for y in 0..h {
            reference[y * w..y * w + 55].fill(0.0);
            search[y * w + 110..(y + 1) * w].fill(0.0);
        }
        let stars = star_mask(&reference, 10.0);
        let (diff, valid, sigma, info) = make_diff(&search, &reference, w, h, 3);
        assert!((info.gain - 2.0).abs() < 0.1, "{info:?}");
        let found = detect_on_diff(&diff, &valid, sigma, &stars, w, h, &DetectParams::default());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].cx - 75.0).abs() < 1.5 && (found[0].cy - 50.0).abs() < 1.5);
    }

    #[test]
    fn no_change_means_no_detection() {
        let (w, h) = (150usize, 130usize);
        let reference = field(w, h, None);
        let stars = star_mask(&reference, 10.0);
        let (diff, valid, sigma, _) = make_diff(&reference, &reference, w, h, 3);
        assert!(detect_on_diff(&diff, &valid, sigma, &stars, w, h, &DetectParams::default()).is_empty());
    }

    #[test]
    fn cosmetic_replaces_only_the_spike() {
        let (w, h) = (40usize, 30usize);
        let data = field(w, h, None);
        let mut spiked = data.clone();
        spiked[15 * w + 20] = 5.0;
        let mut img = Image::from_planar(w, h, 1, spiked.clone()).unwrap();
        cosmetic_correction(&mut img, 5.0, 5.0, 5.0);
        let out = img.data();
        assert!(out[15 * w + 20] < 1.0);
        let changed = out.iter().zip(&spiked).filter(|(a, b)| a != b).count();
        assert_eq!(changed, 1);
    }
}
