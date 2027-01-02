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

//! The scale of the continuum from the photometry of the stars.
//!
//! Every star is measured in both frames with an aperture and a local background, after the
//! continuum frame has been laid on the narrowband one to a fraction of a pixel and the sharper of
//! the two blurred to the stars of the other. The median ratio is the scale of the continuum, and
//! each star is then cancelled at the ratio of its own, unless it is too bright in the narrowband
//! frame to be continuum alone: that light is emission and stays.

use astrot_register::sep;
use serde::{Deserialize, Serialize};

/// The stars a detection must find before the next, lower, threshold is not tried.
const MIN_STARS: usize = 300;
const LADDER: [f32; 5] = [100.0, 50.0, 20.0, 10.0, 5.0];
/// The pixels of the radial profile of the stars.
const PROFILE: usize = 120;

/// What the starry pair teaches the starless one.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Calibration {
    /// Narrowband light for a unit of continuum.
    pub k: f64,
    /// The background of the continuum frame.
    pub cont_bg: f64,
    pub blur_nb: f64,
    pub blur_cont: f64,
    /// The continuum position of a narrowband pixel, when the frames are not already aligned.
    pub place: Option<[f64; 6]>,
    /// What is taken off the narrowband frame so that the darkest sky stays just over zero.
    pub shift: f32,
    /// The stars the scale comes from, and how far they scatter around it.
    pub stars: usize,
    pub scatter: f64,
}

struct Star {
    x: f64,
    y: f64,
    flux: f64,
}

/// The stars cancelled at their own ratio: position, continuum flux, ratio over `k`, less one.
struct Terms {
    stars: Vec<(Star, f64)>,
    profile: Vec<f64>,
    noise: f64,
}

fn median(v: &mut [f64]) -> f64 {
    let n = v.len();
    if n == 0 {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) * 0.5 }
}

fn mad_sigma(v: &[f64]) -> f64 {
    let mid = median(&mut v.to_vec());
    1.4826 * median(&mut v.iter().map(|x| (x - mid).abs()).collect::<Vec<_>>())
}

/// The level and the noise of the background: a median clipped at three sigma.
fn background(img: &[f32]) -> (f64, f64) {
    let step = (img.len() / 400_000).max(1);
    let mut s: Vec<f64> = img.iter().step_by(step).filter(|v| v.is_finite()).map(|&v| f64::from(v)).collect();
    for _ in 0..6 {
        let (mid, sigma) = (median(&mut s), mad_sigma(&s));
        if sigma.is_nan() || sigma <= 0.0 {
            break;
        }
        let before = s.len();
        s.retain(|v| (v - mid).abs() < 3.0 * sigma);
        if s.len() == before {
            break;
        }
    }
    (median(&mut s), mad_sigma(&s))
}

fn without_background(img: &[f32], w: usize, h: usize) -> (Vec<f32>, f64) {
    let bkg = sep::Background::new(img, w, h, None, sep::BackgroundOptions::default());
    let mut sub = bkg.back();
    crate::parx::each_mut_zip(&mut sub[..], img, |b, &v| *b = v - *b);
    (sub, f64::from(bkg.globalrms))
}

/// The strictest threshold first: a low one on a nebula splits it in thousands of pieces.
fn detect(sub: &[f32], w: usize, h: usize, rms: f64) -> Vec<sep::Source> {
    let opt = sep::ExtractOptions { minarea: 9, pixstack: (sub.len() / 4).max(3_000_000), ..Default::default() };
    sep::extract::reset_rand();
    let mut found = Vec::new();
    for sigma in LADDER {
        crate::parx::stop::point();
        let Ok(stars) = sep::extract(sub, w, h, sigma, sep::Noise::StdDev(rms), &opt) else { continue };
        found = stars;
        if found.len() >= MIN_STARS {
            break;
        }
    }
    found
}

/// True where no star brighter than a twentieth of this one is within `radius`.
fn isolated(stars: &[Star], radius: f64) -> Vec<bool> {
    let cell = |v: f64| (v / radius).floor() as i64;
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (i, s) in stars.iter().enumerate() {
        grid.entry((cell(s.x), cell(s.y))).or_default().push(i);
    }
    stars
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (cx, cy) = (cell(s.x), cell(s.y));
            !(cy - 1..=cy + 1).flat_map(|y| (cx - 1..=cx + 1).map(move |x| (x, y))).filter_map(|c| grid.get(&c)).flatten().any(|&j| {
                let o = &stars[j];
                j != i && o.flux > 0.05 * s.flux && (o.x - s.x).powi(2) + (o.y - s.y).powi(2) <= radius * radius
            })
        })
        .collect()
}

fn half_light(sub: &[f32], w: usize, h: usize, stars: &[&Star]) -> f64 {
    let radii = crate::parx::tasks(stars, |s| sep::flux_radius(sub, w, h, s.x, s.y, 30.0, 0.5, None, 5));
    median(&mut radii.into_iter().filter(|(r, flag)| *flag == 0 && r.is_finite() && *r > 0.5).map(|(r, _)| r).collect::<Vec<_>>())
}

/// The centre of a star under a Gaussian window of `sigma` pixels.
fn centroid(img: &[f32], w: usize, h: usize, s: &Star, sigma: f64) -> Option<(f64, f64)> {
    let (mut x, mut y) = (s.x, s.y);
    let r = 4.0 * sigma;
    for _ in 0..16 {
        let (x0, x1, y0, y1) = ((x - r).ceil(), (x + r).floor(), (y - r).ceil(), (y + r).floor());
        if x0 < 0.0 || y0 < 0.0 || x1 >= w as f64 || y1 >= h as f64 {
            return None;
        }
        let (mut total, mut mx, mut my) = (0.0, 0.0, 0.0);
        for iy in y0 as usize..=y1 as usize {
            for ix in x0 as usize..=x1 as usize {
                let (dx, dy) = (ix as f64 - x, iy as f64 - y);
                let d2 = dx * dx + dy * dy;
                if d2 < r * r {
                    let v = (-d2 / (2.0 * sigma * sigma)).exp() * f64::from(img[iy * w + ix]);
                    total += v;
                    mx += v * dx;
                    my += v * dy;
                }
            }
        }
        if total.is_nan() || total <= 0.0 {
            return None;
        }
        let (dx, dy) = (2.0 * mx / total, 2.0 * my / total);
        x += dx;
        y += dy;
        if (x - s.x).hypot(y - s.y) > 3.0 {
            return None;
        }
        if dx * dx + dy * dy < 1e-8 {
            break;
        }
    }
    Some((x, y))
}

/// The continuum position of a narrowband pixel. None when the frames already agree to 0.03
/// pixels, or are so far apart that they were not registered.
fn placement(nb: &[f32], cont: &[f32], w: usize, h: usize, stars: &[&Star], r50: f64) -> Option<[f64; 6]> {
    let sigma = (r50 / 1.1774).max(1.0);
    let pairs: Vec<_> =
        crate::parx::tasks(stars, |s| centroid(nb, w, h, s, sigma).zip(centroid(cont, w, h, s, sigma))).into_iter().flatten().collect();
    if pairs.len() < 12 {
        return None;
    }
    let point = |p: (f64, f64)| [p.0 as f32, p.1 as f32];
    let (on_nb, on_cont): (Vec<_>, Vec<_>) = pairs.into_iter().map(|(n, c)| (point(n), point(c))).unzip();
    let fit = astrot_cv::ptsetreg::estimate_affine_2d(&on_nb, &on_cont, 0.5, 4000, 0.99, 10)?;
    let m: [f64; 6] = fit.model.get(..6)?.try_into().ok()?;
    let moved = |x: f64, y: f64| (m[0] * x + m[1] * y + m[2] - x).hypot(m[3] * x + m[4] * y + m[5] - y);
    let (fw, fh) = (w as f64, h as f64);
    let most = [(0.0, 0.0), (fw, 0.0), (0.0, fh), (fw, fh), (fw / 2.0, fh / 2.0)].iter().map(|&(x, y)| moved(x, y)).fold(0.0, f64::max);
    let turned = [m[0] - 1.0, m[1], m[3], m[4] - 1.0].iter().fold(0.0_f64, |a, v| a.max(v.abs()));
    let used = fit.mask.iter().filter(|&&v| v != 0).count();
    (used >= 12 && turned < 2e-3 && (0.03..4.0).contains(&most)).then_some(m)
}

/// The frame read at the positions of `m`, with bicubic interpolation.
fn placed(img: &[f32], w: usize, h: usize, m: &[f64; 6]) -> Vec<f32> {
    const A: f64 = -0.75;
    let weights = |t: f64| {
        let near = |t: f64| ((A + 2.0) * t - (A + 3.0)) * t * t + 1.0;
        let far = |t: f64| ((A * t - 5.0 * A) * t + 8.0 * A) * t - 4.0 * A;
        [far(1.0 + t), near(t), near(1.0 - t), far(2.0 - t)]
    };
    let mut out = vec![0.0_f32; img.len()];
    crate::parx::chunks_mut_enum(&mut out, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let (fx, fy) = (x as f64, y as f64);
            let (sx, sy) = (m[0] * fx + m[1] * fy + m[2], m[3] * fx + m[4] * fy + m[5]);
            let (x0, y0) = (sx.floor(), sy.floor());
            let (kx, ky) = (weights(sx - x0), weights(sy - y0));
            let mut sum = 0.0;
            for (j, wy) in ky.iter().enumerate() {
                let line = (y0 as i64 + j as i64 - 1).clamp(0, h as i64 - 1) as usize * w;
                for (i, wx) in kx.iter().enumerate() {
                    sum += wy * wx * f64::from(img[line + (x0 as i64 + i as i64 - 1).clamp(0, w as i64 - 1) as usize]);
                }
            }
            *v = sum as f32;
        }
    });
    out
}

fn blurred(img: Vec<f32>, w: usize, h: usize, sigma: f64) -> Vec<f32> {
    if sigma <= 0.0 {
        return img;
    }
    let mut out = vec![0.0; img.len()];
    astrot_cv::smooth::gaussian_blur_32f(&img, &mut out, w, h, sigma);
    out
}

/// The flux of a star over the mean of the ring around it, and whether all of it is in the frame.
fn flux(img: &[f32], w: usize, h: usize, s: &Star, r: f64, ring: (f64, f64)) -> (f64, bool) {
    let (sum, flag) = sep::sum_circle(img, w, h, s.x, s.y, r, 5);
    let (mut total, mut count) = (0.0, 0.0);
    for iy in (s.y - ring.1).floor().max(0.0) as usize..=((s.y + ring.1).ceil() as usize).min(h - 1) {
        for ix in (s.x - ring.1).floor().max(0.0) as usize..=((s.x + ring.1).ceil() as usize).min(w - 1) {
            let d2 = (ix as f64 - s.x).powi(2) + (iy as f64 - s.y).powi(2);
            if d2 >= ring.0 * ring.0 && d2 < ring.1 * ring.1 {
                total += f64::from(img[iy * w + ix]);
                count += 1.0;
            }
        }
    }
    (sum - total / f64::max(count, 1.0) * std::f64::consts::PI * r * r, flag == 0 && count > 0.0)
}

/// The brightest pixel of the core of a star.
fn peak(img: &[f32], w: usize, h: usize, s: &Star) -> f32 {
    let (x, y) = (s.x.round() as usize, s.y.round() as usize);
    (y.saturating_sub(2)..(y + 3).min(h))
        .flat_map(|j| &img[j * w + x.saturating_sub(2)..j * w + (x + 3).min(w)])
        .fold(f32::MIN, |a, &v| a.max(v))
}

/// The median radial profile of the bright stars, for a unit of flux, cut where it meets its noise.
fn radial_profile(cont: &[f32], w: usize, h: usize, stars: &[&Star], fwhm: f64) -> Option<Vec<f64>> {
    let bright = &stars[..stars.len().min(60)];
    let profiles: Vec<Vec<f64>> = crate::parx::tasks(bright, |s| {
        let (x, y) = (s.x.round() as usize, s.y.round() as usize);
        if x < PROFILE + 2 || y < PROFILE + 2 || x + PROFILE + 3 > w || y + PROFILE + 3 > h {
            return None;
        }
        let (mut sum, mut count) = (vec![0.0; PROFILE + 1], vec![0.0; PROFILE + 1]);
        for j in y - PROFILE..=y + PROFILE {
            for i in x - PROFILE..=x + PROFILE {
                let bin = ((i as f64 - s.x).hypot(j as f64 - s.y).round() as usize).min(PROFILE);
                sum[bin] += f64::from(cont[j * w + i]);
                count[bin] += 1.0;
            }
        }
        let mut p: Vec<f64> = sum.iter().zip(&count).map(|(s, c)| s / f64::max(*c, 1.0)).collect();
        let (total, _) = flux(cont, w, h, s, 2.5 * fwhm, (4.0 * fwhm, 6.5 * fwhm));
        let sky = median(&mut p[PROFILE - 19..].to_vec());
        p.iter_mut().for_each(|v| *v = (*v - sky) / total);
        (total > 0.0).then_some(p)
    })
    .into_iter()
    .flatten()
    .collect();
    if profiles.len() < 5 {
        return None;
    }
    let mut p: Vec<f64> = (0..=PROFILE).map(|r| median(&mut profiles.iter().map(|p| p[r]).collect::<Vec<_>>()).max(0.0)).collect();
    let noise = 1.4826 * median(&mut p[PROFILE - 39..].windows(2).map(|v| (v[1] - v[0]).abs()).collect::<Vec<_>>()) + 1e-15;
    let cut = p.iter().position(|&v| v < 3.0 * noise).unwrap_or(PROFILE).max((3.0 * fwhm) as usize) as f64;
    for (r, v) in p.iter_mut().enumerate() {
        *v *= ((cut - r as f64) / (cut * 0.25).max(1.0)).clamp(0.0, 1.0);
    }
    Some(p)
}

/// The continuum frame on the grid and with the stars of the narrowband one, each star brought to
/// the ratio of its own.
fn model(cal: &Calibration, cont: &[f32], w: usize, h: usize, terms: Option<&Terms>) -> Vec<f32> {
    let img = match &cal.place {
        Some(m) => placed(cont, w, h, m),
        None => cont.to_vec(),
    };
    let mut out = blurred(img, w, h, cal.blur_cont);
    let Some(t) = terms else { return out };
    let reach = t.profile.iter().rposition(|&v| v > 0.0).map_or(PROFILE, |r| r + 1);
    // the most the profile holds from each radius outwards
    let mut beyond = t.profile.clone();
    for r in (0..PROFILE).rev() {
        beyond[r] = beyond[r].max(beyond[r + 1]);
    }
    for (s, rel) in t.stars.iter().filter(|(_, rel)| rel.abs() >= 1e-4) {
        let least = 0.1 * t.noise / (rel * s.flux).abs().max(1e-30);
        let r = beyond.iter().position(|&v| v < least).map_or(reach, |r| (r + 1).max(4).min(reach)) as i64;
        let (x, y) = (s.x.round() as i64, s.y.round() as i64);
        for j in (y - r).max(0)..(y + r + 1).min(h as i64) {
            for i in (x - r).max(0)..(x + r + 1).min(w as i64) {
                let d = (i as f64 - s.x).hypot(j as f64 - s.y);
                let at = d as usize;
                if at < PROFILE {
                    let p = t.profile[at] + (t.profile[at + 1] - t.profile[at]) * (d - at as f64);
                    out[j as usize * w + i as usize] += (rel * s.flux * p) as f32;
                }
            }
        }
    }
    out
}

/// `NB - q k (continuum - its background)`, the darkest sky just over zero.
fn line(cal: &Calibration, nb: &[f32], cont: &[f32], q: f64) -> Vec<f32> {
    let (scale, sky) = ((q * cal.k) as f32, cal.cont_bg as f32);
    crate::parx::collect_range(nb.len(), |i| nb[i] - scale * (cont[i] - sky) - cal.shift)
}

fn clamped(mut v: Vec<f32>) -> Vec<f32> {
    crate::parx::each_mut(&mut v[..], |x| *x = x.clamp(0.0, 1.0));
    v
}

/// The pixels around the pair where one of the two frames is empty.
fn empty_pixels(nb: &[f32], cont: &[f32], w: usize, h: usize) -> Option<Vec<bool>> {
    astrot_core::empty_border(w, h, |i| nb[i] == 0.0 || cont[i] == 0.0)
}

/// The difference between 0 and 1, with the empty pixels still empty.
fn finished(v: Vec<f32>, empty: Option<&[bool]>) -> Vec<f32> {
    let mut v = clamped(v);
    if let Some(empty) = empty {
        crate::parx::each_mut_enum(&mut v[..], |i, x| {
            if empty[i] {
                *x = 0.0;
            }
        });
    }
    v
}

/// The darkest sky of `img`: the second percentile of its means over blocks, without the blocks
/// that hold empty pixels.
fn floor_of(img: &[f32], empty: Option<&[bool]>, w: usize, h: usize) -> f64 {
    let n = w.max(h).div_ceil(1024);
    let (bw, bh) = ((w / n).max(1), (h / n).max(1));
    let (nx, ny) = (n.min(w), n.min(h));
    let mut means = crate::parx::task_range(bh, |by| {
        (0..bw)
            .filter(|bx| !empty.is_some_and(|e| (0..ny).any(|j| e[(by * n + j) * w + bx * n..][..nx].contains(&true))))
            .map(|bx| (0..ny).flat_map(|j| &img[(by * n + j) * w + bx * n..][..nx]).map(|&v| f64::from(v)).sum::<f64>() / (nx * ny) as f64)
            .filter(|v| v.is_finite())
            .collect::<Vec<_>>()
    })
    .concat();
    means.sort_by(f64::total_cmp);
    means.get(means.len() / 50).copied().unwrap_or(0.0)
}

/// Measures the pair and subtracts it. The error says why the stars cannot give the scale.
pub fn subtract(nb: &[f32], cont: &[f32], w: usize, h: usize, q: f64) -> Result<(Vec<f32>, Calibration), String> {
    let (_, noise_nb) = background(nb);
    let (cont_bg, noise_cont) = background(cont);
    let (cont_sub, rms) = without_background(cont, w, h);
    let found = detect(&cont_sub, w, h, rms);
    if found.len() < 10 {
        return Err(format!("{} stars in the continuum frame", found.len()));
    }
    let (nb_sub, _) = without_background(nb, w, h);
    let stars: Vec<Star> = found.iter().map(|s| Star { x: s.x, y: s.y, flux: f64::from(s.flux) }).collect();

    // the stars that show their shape: bright, alone, not burnt and away from the edges
    let burnt = 0.5 * crate::parx::extremes(&cont_sub).1.max(1e-6);
    let alone = isolated(&stars, 30.0);
    let inside = |s: &Star, edge: f64| s.x > edge && s.x < w as f64 - edge && s.y > edge && s.y < h as f64 - edge;
    let mut shapes: Vec<&Star> = found
        .iter()
        .zip(&stars)
        .zip(&alone)
        .filter(|((f, s), a)| f.peak < burnt && f.flag == 0 && **a && inside(s, 40.0))
        .map(|((_, s), _)| s)
        .collect();
    shapes.sort_by(|a, b| b.flux.total_cmp(&a.flux));
    shapes.truncate(400);
    let (r_nb, r_cont) = (half_light(&nb_sub, w, h, &shapes), half_light(&cont_sub, w, h, &shapes));
    let widest = r_nb.max(r_cont);
    let place = placement(&nb_sub, &cont_sub, w, h, &shapes, widest);
    drop((nb_sub, cont_sub));
    let blur = |r: f64| {
        let sigma = (widest * widest - r * r).max(0.0).sqrt() / 1.1774;
        if sigma > 0.3 { sigma } else { 0.0 }
    };
    let mut cal = Calibration { k: 1.0, cont_bg, blur_nb: blur(r_nb), blur_cont: blur(r_cont), place, shift: 0.0, stars: 0, scatter: 0.0 };
    let nb_matched = blurred(nb.to_vec(), w, h, cal.blur_nb);
    let cont_matched = model(&cal, cont, w, h, None);

    // the photometry of every star on the matched frames
    let fwhm = if widest.is_finite() { 2.0 * widest / 1.1774 } else { 6.0 };
    let (radius, ring) = (2.5 * fwhm, (4.0 * fwhm, 6.5 * fwhm));
    let lone = isolated(&stars, radius);
    let (full_nb, full_cont) = (0.9 * crate::parx::extremes(nb).1, 0.9 * crate::parx::extremes(cont).1);
    let area = (std::f64::consts::PI * radius * radius * 1.6).sqrt();
    let (err_nb, err_cont) = (noise_nb * area, noise_cont * area);
    struct Measure {
        star: Star,
        ratio: f64,
        burnt: bool,
        usable: bool,
        error: f64,
    }
    let measured: Vec<Measure> = crate::parx::task_range(stars.len(), |i| {
        let s = &stars[i];
        if !inside(s, ring.1 + 2.0) {
            return None;
        }
        let ((a, a_whole), (b, b_whole)) = (flux(&nb_matched, w, h, s, radius, ring), flux(&cont_matched, w, h, s, radius, ring));
        let ratio = if a > 0.0 && b > 0.0 { a / b } else { f64::NAN };
        let burnt = peak(nb, w, h, s) >= full_nb || peak(cont, w, h, s) >= full_cont;
        let usable = !burnt && lone[i] && ratio.is_finite() && a > 20.0 * err_nb && b > 20.0 * err_cont && a_whole && b_whole;
        let error = (err_nb / a.max(1e-12)).hypot(err_cont / b.max(1e-12));
        Some(Measure { star: Star { x: s.x, y: s.y, flux: b }, ratio, burnt, usable, error })
    })
    .into_iter()
    .flatten()
    .collect();
    let usable: Vec<f64> = measured.iter().filter(|m| m.usable).map(|m| m.ratio.ln()).collect();
    if usable.len() < 8 {
        return Err(format!("{} stars can be measured in both frames", usable.len()));
    }
    let mut kept = usable.clone();
    for _ in 0..8 {
        let (mid, sigma) = (median(&mut kept), mad_sigma(&kept));
        let next: Vec<f64> = usable.iter().copied().filter(|v| (v - mid).abs() < 2.5 * sigma.max(1e-4)).collect();
        let same = next.len() == kept.len();
        kept = next;
        if same {
            break;
        }
    }
    cal.k = median(&mut kept).exp();
    cal.stars = kept.len();
    cal.scatter = mad_sigma(&kept);

    // over the ratios the stars of the field span, the light is emission
    let mut all = usable;
    all.sort_by(f64::total_cmp);
    let at = 0.99 * (all.len() - 1) as f64;
    let top = all[at as usize] + (all[at.ceil() as usize] - all[at as usize]) * at.fract();
    let ceiling = if all.len() > 20 { top.exp() / cal.k * 1.03 } else { 1.4 }.clamp(1.1, 1.6);
    let terms = radial_profile(&cont_matched, w, h, &shapes, fwhm).map(|profile| Terms {
        stars: measured
            .into_iter()
            .filter(|m| !m.burnt && m.ratio.is_finite() && m.error < 0.05)
            .map(|m| {
                let rel = m.ratio / cal.k;
                (m.star, if rel > ceiling { 0.0 } else { rel - 1.0 })
            })
            .collect(),
        profile,
        noise: noise_cont,
    });
    let cont_matched = if terms.is_some() { model(&cal, cont, w, h, terms.as_ref()) } else { cont_matched };
    let empty = empty_pixels(nb, cont, w, h);
    cal.shift =
        (floor_of(&line(&cal, &nb_matched, &cont_matched, 1.0), empty.as_deref(), w, h) - (5.0 * noise_nb).clamp(1e-4, 0.05)) as f32;
    Ok((finished(line(&cal, &nb_matched, &cont_matched, q), empty.as_deref()), cal))
}

/// The starless pair, with what its starry one measured.
pub fn apply(cal: &Calibration, nb: &[f32], cont: &[f32], w: usize, h: usize, q: f64) -> Vec<f32> {
    let difference = line(cal, &blurred(nb.to_vec(), w, h, cal.blur_nb), &model(cal, cont, w, h, None), q);
    finished(difference, empty_pixels(nb, cont, w, h).as_deref())
}
