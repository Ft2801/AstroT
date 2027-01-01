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
//
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use crate::psf::{self, Matrix, Profile, PsfError, PsfStar, TWO_SQRT_2_LOG2};
use crate::rtgauss;

const SQRT_EXP1: f64 = 1.648_721_270_7;
const KERNEL_SIZE: f64 = 2.0;
const DENSITY_THRESHOLD: f64 = 0.001;
const SAT_THRESHOLD: f64 = 0.7;
const SAT_DETECTION_RANGE: f64 = 0.1;
const MAX_BOX_RADIUS: i32 = 200;
const MAX_RADIUS_RATIO_DUP: f64 = 0.2;
/// `MAX_STARS`.
pub const MAX_STARS: usize = 200_000;
/// `MAX_STARS_FITTED` / `MIN_STARS_FITTED` (bounds of `-maxstars=`).
pub const MAX_STARS_FITTED: usize = 2000;
pub const MIN_STARS_FITTED: usize = 100;

/// `star_finder_params` (`com.pref.starfinder_conf`), the engine defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FinderParams {
    pub radius: i32,
    pub sigma: f64,
    pub roundness: f64,
    pub focal_length: f64,
    pub pixel_size_x: f64,
    pub convergence: usize,
    pub relax_checks: bool,
    pub profile: Profile,
    pub min_beta: f64,
    pub min_a: f64,
    pub max_a: f64,
    pub max_r: f64,
}

impl Default for FinderParams {
    fn default() -> Self {
        Self {
            radius: 5,
            sigma: 1.0,
            roundness: 0.5,
            focal_length: 0.0,
            pixel_size_x: 0.0,
            convergence: 1,
            relax_checks: false,
            profile: Profile::Gaussian,
            min_beta: 1.5,
            min_a: 0.0,
            max_a: 0.0,
            max_r: 1.0,
        }
    }
}

/// The image layer the finder works on, with the statistics the engine computes first
/// (`compute_threshold`: `STATS_BASIC` of the layer).
#[derive(Debug, Clone)]
pub struct Layer<'a> {
    /// Samples in the engine memory order (row 0 = bottom), WORD values as floats for 16-bit data.
    pub data: &'a [f32],
    pub width: usize,
    pub height: usize,
    /// The image has one channel (`naxes[2] == 1`).
    pub mono: bool,
    /// 8 or 16-bit data (`DATA_USHORT`): amplitude bounds are scaled by `norm`.
    pub ushort: bool,
    /// 8-bit data (`BYTE_IMG`).
    pub byte: bool,
    /// `stat->median`, `stat->bgnoise`, `stat->max`, `stat->normValue`.
    pub median: f64,
    pub bgnoise: f64,
    pub max: f64,
    pub norm_value: f64,
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    x: i32,
    y: i32,
    mag_est: f32,
    sat: f32,
    sx: f32,
    sy: f32,
    r: i32,
    iscolor: bool,
}

fn min_f32(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}
fn max_f32(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

fn is_duplicate(xx: i32, yy: i32, boxradius: i32, c: &[Candidate]) -> bool {
    let matchradius = ((boxradius as f64 * MAX_RADIUS_RATIO_DUP) as i32).max(1);
    for cand in c.iter().rev() {
        if (xx - cand.x).abs() + (yy - cand.y).abs() <= matchradius {
            return true;
        }
        if yy - cand.y > boxradius {
            break;
        }
    }
    false
}

/// `reject_star`; returns the criterion number (0 = accepted).
fn reject_star(s: &PsfStar, sf: &FinderParams, se: &Candidate, dynrange: f64, min_a: f64, max_a: f64) -> i32 {
    if s.fwhmx.is_nan() || s.fwhmy.is_nan() {
        return 11;
    }
    if s.x0.is_nan() || s.y0.is_nan() {
        return 12;
    }
    if s.mag.is_nan() {
        return 13;
    }
    if se.iscolor && (s.fwhmx <= 1.0 || s.fwhmy <= 1.0) {
        return 14;
    }
    if s.fwhmx <= 0.0 || s.fwhmy <= 0.0 {
        return 15;
    }
    let r = s.fwhmy / s.fwhmx;
    if r < sf.roundness || r > sf.max_r {
        return 16;
    }
    let msx = f64::from(max_f32(se.sx, se.sy));
    if s.fwhmx > msx * TWO_SQRT_2_LOG2 * (1.0 + 0.5 * (msx / KERNEL_SIZE).ln()) {
        return 2;
    }
    if (s.rmse * sf.sigma / s.a) > 0.2 && s.a <= dynrange {
        return 3;
    }
    if (min_a > 0.0 || max_a > 0.0) && (s.a < min_a || s.a > max_a) {
        return 18;
    }
    if s.profile != Profile::Gaussian && s.beta < sf.min_beta {
        return 17;
    }
    0
}

/// Result of [`find_stars`].
#[derive(Debug, Clone, PartialEq)]
pub struct FindResult {
    /// Accepted stars sorted by magnitude (brightest first).
    pub stars: Vec<PsfStar>,
    /// Candidates before PSF fitting.
    pub candidates: usize,
    /// More than half of the PSF fits failed (the engine prints a warning).
    pub many_failures: bool,
}

/// How many of the first samples of `line` are not over `threshold`.
fn below(line: &[f32], threshold: f32) -> usize {
    const LANES: usize = 32;
    let quiet = |block: &&[f32; LANES]| !block.iter().fold(false, |any, v| any | (*v > threshold));
    let first = line.as_chunks::<LANES>().0.iter().take_while(quiet).count() * LANES;
    first + line[first..].iter().take_while(|v| v.partial_cmp(&&threshold) != Some(std::cmp::Ordering::Greater)).count()
}

/// `peaker(image, layer, sf, ..., area = NULL, limit_nbstars, maxstars, profile)`.
pub fn find_stars(img: &Layer<'_>, layer_index: usize, sf: &FinderParams, maxstars: Option<usize>) -> FindResult {
    let nx = img.width as i32;
    let ny = img.height as i32;
    let empty = FindResult { stars: Vec::new(), candidates: 0, many_failures: false };
    if nx <= 0 || ny <= 0 || img.data.len() < img.width * img.height {
        return empty;
    }
    // The blur would carry an invalid sample (the border of a mosaic, a dead area) over its whole
    // row and column: the background stands in for it.
    let whole;
    let img = if img.data[..img.width * img.height].iter().all(|v| v.is_finite()) {
        img
    } else {
        whole = crate::parx::map_collect(img.data, |v| if v.is_finite() { *v } else { img.median as f32 });
        &Layer { data: &whole, ..*img }
    };
    // compute_threshold
    let threshold = (img.median * 1.0 + (sf.sigma * 5.0) * img.bgnoise * 1.0) as f32;
    let norm = (img.norm_value * 1.0) as f32;
    let bg = img.median;
    let bgnoise = img.bgnoise;
    let maxi = img.max;
    if norm == 0.0 {
        return empty;
    }
    let mut smooth = img.data[..img.width * img.height].to_vec();
    rtgauss::gaussian_blur(&mut smooth, img.width, img.height, KERNEL_SIZE);
    let w = img.width;
    // display-order accessors (y from the top)
    let sm = |y: i32, x: i32| smooth[(ny - 1 - y) as usize * w + x as usize];
    let im = |y: i32, x: i32| img.data[(ny - 1 - y) as usize * w + x as usize];
    let (area_x0, area_y0, area_x1, area_y1) = (0i32, 0i32, nx, ny);
    let r = sf.radius;
    let boxsize = (2 * r + 1) * (2 * r + 1);
    let locthreshold = sf.sigma * 5.0 * bgnoise;
    let normd = f64::from(norm);
    let dynrange = (if maxi < normd { maxi } else { normd }) - bg;
    let minsatlevel = dynrange * SAT_THRESHOLD;
    let satrange = dynrange * SAT_DETECTION_RANGE;
    let s_factor = (-2.0 * DENSITY_THRESHOLD.ln()).sqrt();
    // the candidates of a row, which no other row changes
    let scan = |y: i32| {
        let mut cands: Vec<Candidate> = Vec::new();
        let mut sat = 0.0f64;
        let line = &smooth[(ny - 1 - y) as usize * w..][..w];
        let mut x = r + area_x0;
        while x < area_x1 - r {
            x += below(&line[x as usize..(area_x1 - r) as usize], threshold) as i32;
            if x >= area_x1 - r {
                break;
            }
            let pixel = sm(y, x);
            let mut pixel0 = 0.0f32;
            if pixel > threshold {
                let mut bingo = true;
                let mut meanhigh = 0.0f64;
                let mut minhigh = f64::MAX;
                let mut count = 0;
                'outer: for yy in (y - r)..=(y + r) {
                    for xx in (x - r)..=(x + r) {
                        if xx == x && yy == y {
                            continue;
                        }
                        let neighbor = sm(yy, xx);
                        if neighbor > pixel || (neighbor == pixel && ((xx <= x && yy <= y) || (xx > x && yy < y))) {
                            bingo = false;
                            break 'outer;
                        }
                        count += 1;
                    }
                }
                if !bingo || count < boxsize - 1 {
                    x += 1;
                    continue;
                }
                x += r;
                count = 0;
                for yy in (y - 1)..=(y + 1) {
                    for xx in (x - r - 1)..=(x - r + 1) {
                        if xx == x - r && yy == y {
                            pixel0 = im(yy, xx);
                            continue;
                        }
                        let neighbor = im(yy, xx);
                        if neighbor >= threshold {
                            let nd = f64::from(neighbor);
                            if nd < minhigh {
                                minhigh = nd;
                            }
                            meanhigh += nd;
                            count += 1;
                        }
                    }
                }
                if count == 0 || (img.mono && count < 3) || (!img.mono && count < 8) {
                    x += 1;
                    continue;
                }
                meanhigh /= f64::from(count);
                let mut xx = x - r;
                let mut yy = y;
                let (mut xr, mut xl, mut yu, mut yd) = (0i32, 0i32, 0i32, 0i32);
                let (r0, c0): (f32, f32);
                let mut has_saturated = false;
                if xx - 2 < area_x0 + 1 || xx + 2 > area_x1 - 1 || yy - 2 < area_y0 + 1 || yy + 2 > area_y1 - 1 {
                    x += 1;
                    continue;
                }
                if meanhigh - bg < minsatlevel || f64::from(pixel0) - minhigh > satrange {
                    let d1rl = pixel - sm(yy, xx - 1);
                    let d1rr = sm(yy, xx + 1) - pixel;
                    let d1cu = pixel - sm(yy - 1, xx);
                    let d1cd = sm(yy + 1, xx) - pixel;
                    r0 = (-0.5 - f64::from(d1rl / (d1rr - d1rl))) as f32;
                    c0 = (-0.5 - f64::from(d1cu / (d1cd - d1cu))) as f32;
                } else {
                    has_saturated = true;
                    sat = f64::from(min_f32(pixel0, norm)) - satrange;
                    let mut i = 0i32;
                    let mut j = 0i32;
                    let gt = |yv: i32, xv: i32| f64::from(sm(yv, xv)) > sat;
                    while (xx + i < area_x1 - 1) && gt(yy, xx + i) {
                        i += 1;
                    }
                    while (xx + i < area_x1 - 1) && (yy + j < area_y1 - 1) && (gt(yy + j + 1, xx + i + 1) || gt(yy + j + 1, xx + i)) {
                        if gt(yy + j + 1, xx + i + 1) {
                            i += 1;
                        }
                        j += 1;
                    }
                    xr = i;
                    while (xx + i > area_x0 + 1) && (yy + j < area_y1 - 1) && (gt(yy + j + 1, xx + i - 1) || gt(yy + j, xx + i - 1)) {
                        if gt(yy + j + 1, xx + i - 1) {
                            j += 1;
                        }
                        i -= 1;
                    }
                    yd = j;
                    while (xx + i > area_x0 + 1) && (yy + j > area_y0 + 1) && (gt(yy + j - 1, xx + i - 1) || gt(yy + j - 1, xx + i)) {
                        if gt(yy + j - 1, xx + i - 1) {
                            i -= 1;
                        }
                        j -= 1;
                    }
                    xl = i;
                    while (xx + i < area_x1 - 1) && (yy + j > area_y0 + 1) && (gt(yy + j - 1, xx + i + 1) || gt(yy + j, xx + i + 1)) {
                        if gt(yy + j - 1, xx + i + 1) {
                            j -= 1;
                        }
                        i += 1;
                    }
                    yu = j;
                    while (xx + i < area_x1 - 1) && (yy + j < area_y1 - 1) && (gt(yy + j + 1, xx + i + 1) || gt(yy + j + 1, xx + i)) {
                        if gt(yy + j + 1, xx + i + 1) {
                            i += 1;
                        }
                        j += 1;
                    }
                    if i > xr {
                        xr = i;
                    }
                    xx += (xr + xl) / 2;
                    yy += (yu + yd) / 2;
                    r0 = -0.5;
                    c0 = -0.5;
                    x += xr;
                }
                let gt_sat = |v: f32| f64::from(v) > sat;
                // second derivative zero up-crossings
                let mut i = 0i32;
                if has_saturated {
                    while xx + i < nx && gt_sat(sm(yy, xx + i)) {
                        i += 1;
                    }
                }
                if xx + i >= nx - 2 {
                    x += 1;
                    continue;
                }
                let mut d2rr = sm(yy, xx + i + 1) + sm(yy, xx + i - 1) - 2.0 * sm(yy, xx + i);
                let mut d2rrr = sm(yy, xx + i + 2) + sm(yy, xx + i) - 2.0 * sm(yy, xx + i + 1);
                while d2rrr < 0.0 && (xx + i + 2) < area_x1 - 1 {
                    i += 1;
                    d2rr = d2rrr;
                    d2rrr = sm(yy, xx + i + 2) + sm(yy, xx + i) - 2.0 * sm(yy, xx + i + 1);
                }
                let srr = i as f32 - d2rr / (d2rrr - d2rr) - r0;
                let d1rr = sm(yy, xx + i) - sm(yy, xx + i - 1);
                let arr = (f64::from(-d1rr * srr) * SQRT_EXP1) as f32;

                let mut i = 0i32;
                if has_saturated {
                    while xx - i > 0 && gt_sat(sm(yy, xx - i)) {
                        i += 1;
                    }
                }
                if xx - i <= 2 {
                    x += 1;
                    continue;
                }
                let mut d2rl = sm(yy, xx - i - 1) + sm(yy, xx - i + 1) - 2.0 * sm(yy, xx - i);
                let mut d2rll = sm(yy, xx - i - 2) + sm(yy, xx - i) - 2.0 * sm(yy, xx - i - 1);
                while d2rll < 0.0 && (xx - i - 2) > area_x0 + 1 {
                    i += 1;
                    d2rl = d2rll;
                    d2rll = sm(yy, xx - i - 2) + sm(yy, xx - i) - 2.0 * sm(yy, xx - i - 1);
                }
                let srl = -(i as f32 - d2rl / (d2rll - d2rl)) - r0;
                let d1rl = sm(yy, xx - i) - sm(yy, xx - i + 1);
                let arl = (f64::from(d1rl * srl) * SQRT_EXP1) as f32;

                let mut i = 0i32;
                if has_saturated {
                    while yy + i < ny && gt_sat(sm(yy + i, xx)) {
                        i += 1;
                    }
                }
                if yy + i >= ny - 2 {
                    x += 1;
                    continue;
                }
                let mut d2cd = sm(yy + i + 1, xx) + sm(yy + i - 1, xx) - 2.0 * sm(yy + i, xx);
                let mut d2cdd = sm(yy + i + 2, xx) + sm(yy + i, xx) - 2.0 * sm(yy + i + 1, xx);
                while d2cdd < 0.0 && (yy + i + 2) < area_y1 - 1 {
                    i += 1;
                    d2cd = d2cdd;
                    d2cdd = sm(yy + i + 2, xx) + sm(yy + i, xx) - 2.0 * sm(yy + i + 1, xx);
                }
                let scd = i as f32 - d2cd / (d2cdd - d2cd) - c0;
                let d1cd = sm(yy + i, xx) - sm(yy + i - 1, xx);
                let acd = (f64::from(-d1cd * scd) * SQRT_EXP1) as f32;

                let mut i = 0i32;
                if has_saturated {
                    while yy - i > 0 && gt_sat(sm(yy - i, xx)) {
                        i += 1;
                    }
                }
                if yy - i <= 2 {
                    x += 1;
                    continue;
                }
                let mut d2cu = sm(yy - i - 1, xx) + sm(yy - i + 1, xx) - 2.0 * sm(yy - i, xx);
                let mut d2cuu = sm(yy - i - 2, xx) + sm(yy - i, xx) - 2.0 * sm(yy - i - 1, xx);
                while d2cuu < 0.0 && (yy - i - 2) > area_y0 + 1 {
                    i += 1;
                    d2cu = d2cuu;
                    d2cuu = sm(yy - i - 2, xx) + sm(yy - i, xx) - 2.0 * sm(yy - i - 1, xx);
                }
                let scu = -(i as f32 - d2cu / (d2cuu - d2cu)) - c0;
                let d1cu = sm(yy - i, xx) - sm(yy - i + 1, xx);
                let acu = (f64::from(d1cu * scu) * SQRT_EXP1) as f32;

                let sr = (0.5 * f64::from(-srl + srr)) as f32;
                let ar = (0.5 * f64::from(arl + arr)) as f32;
                let sc = (0.5 * f64::from(-scu + scd)) as f32;
                let ac = (0.5 * f64::from(acu + acd)) as f32;
                let rr = (s_factor * f64::from(sr)).ceil() as i32;
                let rc = (s_factor * f64::from(sc)).ceil() as i32;
                let mut rm = rr.max(rc);
                rm = rm.min(MAX_BOX_RADIUS);
                let mut rbox = rm.max(r);
                if xx - rbox < 0 {
                    rbox = xx;
                }
                if xx + rbox >= nx {
                    rbox = nx - xx - 1;
                }
                if yy - rbox < 0 {
                    rbox = yy;
                }
                if yy + rbox >= ny {
                    rbox = ny - yy - 1;
                }
                let da = max_f32(ar, ac) / min_f32(ar, ac);
                let dsr = max_f32(-srl, srr) / min_f32(-srl, srr);
                let dsc = max_f32(-scu, scd) / min_f32(-scu, scd);
                if !sf.relax_checks
                    && (f64::from(da) > 2.0 || f64::from(dsr) > 2.0 || f64::from(dsc) > 2.0 || f64::from(max_f32(ar, ac)) < locthreshold)
                {
                    bingo = false;
                }
                if bingo {
                    cands.push(Candidate {
                        x: xx,
                        y: yy,
                        mag_est: meanhigh as f32,
                        sat: if has_saturated { sat as f32 } else { norm },
                        sx: sr,
                        sy: sc,
                        r: rbox,
                        iscolor: !img.mono,
                    });
                }
                let _ = (xr, xl, yu, yd);
            }
            x += 1;
        }
        cands
    };
    let found =
        crate::parx::task_range((area_y1 - area_y0 - 2 * r).max(0) as usize, |i| crate::parx::simd(|| scan(r + area_y0 + i as i32)));
    let mut cands: Vec<Candidate> = Vec::new();
    for c in found.into_iter().flatten() {
        if cands.len() == MAX_STARS {
            break;
        }
        if cands.is_empty() || !is_duplicate(c.x, c.y, c.r, &cands) {
            cands.push(c);
        }
    }
    let ncand = cands.len();
    let (stars, many_failures) = minimize_candidates(img, layer_index, sf, &mut cands, bg, dynrange, maxstars);
    FindResult { stars, candidates: ncand, many_failures }
}

fn minimize_candidates(
    img: &Layer<'_>,
    layer_index: usize,
    sf: &FinderParams,
    cands: &mut [Candidate],
    bg: f64,
    dynrange: f64,
    maxstars: Option<usize>,
) -> (Vec<PsfStar>, bool) {
    let nx = img.width;
    let ny = img.height;
    let accepted_level = if sf.relax_checks { 3 } else { 0 };
    let (mut min_a, mut max_a) = (0.0, 0.0);
    if sf.min_a > 0.0 || sf.max_a > 0.0 {
        if img.ushort {
            let mult = if img.byte { 255.0 } else { 65535.0 };
            min_a = sf.min_a * mult;
            max_a = sf.max_a * mult;
        } else {
            min_a = sf.min_a;
            max_a = sf.max_a;
        }
    }
    // qsort(star_cmp_by_mag_est): glibc's merge sort is stable, as is sort_by.
    crate::parx::sort_stable(&mut cands[..], |a, b| {
        if a.mag_est > b.mag_est {
            std::cmp::Ordering::Less
        } else if a.mag_est < b.mag_est {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let nb_candidates = cands.len();
    let limit = maxstars.is_some();
    let maxstars = maxstars.unwrap_or(0);
    let number_per_round = if limit { maxstars + maxstars / 4 } else { nb_candidates };
    let mut results: Vec<PsfStar> = Vec::new();
    let mut psf_failure = 0usize;
    let mut round = 0usize;
    let mut upper_limit;
    loop {
        let lower = round * number_per_round;
        upper_limit = ((round + 1) * number_per_round).min(nb_candidates);
        // `#pragma omp parallel for`: the candidates of the round are fitted at once and kept at
        // their index, then compacted in order up to the star limit.
        use rayon::prelude::*;
        let fitted: Vec<(Option<PsfStar>, bool)> = cands[lower.min(upper_limit)..upper_limit]
            .par_iter()
            .map(|c| {
                crate::parx::simd(|| {
                    let (x, y, rb) = (c.x as usize, c.y as usize, c.r as usize);
                    let n = 2 * rb + 1;
                    let mut data = Vec::with_capacity(n * n);
                    for j in (y - rb)..=(y + rb) {
                        let row = (ny - 1 - j) * nx;
                        for i in (x - rb)..=(x + rb) {
                            data.push(f64::from(img.data[row + i]));
                        }
                    }
                    let z = Matrix { rows: n, cols: n, data };
                    let (star, error) = psf::global_minimisation(&z, bg, f64::from(c.sat), sf.convergence, sf.profile, true);
                    match star {
                        Some(mut s) => {
                            let crit = reject_star(&s, sf, c, dynrange, min_a, max_a);
                            if error != PsfError::Diverged && crit <= accepted_level {
                                s.layer = layer_index;
                                s.xpos = (c.x - c.r) as f64 + s.x0;
                                s.ypos = (c.y - c.r) as f64 + s.y0;
                                s.sat = f64::from(c.sat);
                                s.r = i64::from(c.r);
                                s.has_saturated = s.a > dynrange;
                                (Some(s), false)
                            } else {
                                (None, false)
                            }
                        }
                        None => (None, true),
                    }
                })
            })
            .collect();
        for (star, failed) in fitted {
            if failed {
                psf_failure += 1;
            }
            if limit && results.len() >= maxstars {
                continue;
            }
            if let Some(s) = star {
                results.push(s);
            }
        }
        round += 1;
        if !(limit && results.len() < maxstars && upper_limit < nb_candidates) {
            break;
        }
    }
    let many = upper_limit > 0 && (psf_failure as f32 / upper_limit as f32) > 0.5;
    // sort_stars_by_mag: stable merge sort, ascending magnitude
    crate::parx::sort_stable(&mut results[..], |a, b| {
        if a.mag < b.mag {
            std::cmp::Ordering::Less
        } else if a.mag > b.mag {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    (results, many)
}

/// `fwhm_to_arcsec_if_needed` with the image keywords (`binning_update` on). the engine's defaults
/// for absent keywords apply: focal length and pixel sizes -999 (no conversion), binning
/// `INT_MAX` (so a file with optics but no binning keyword gets enormous values, as in the engine).
pub fn fwhm_to_arcsec(star: &mut PsfStar, focal_length: f64, pixel_size_x: f64, pixel_size_y: f64, binning_x: u32, binning_y: u32) {
    if focal_length <= 0.0 || pixel_size_x <= 0.0 || pixel_size_y <= 0.0 || binning_x == 0 || binning_y == 0 {
        star.fwhmx_arcsec = -1.0;
        star.fwhmy_arcsec = -1.0;
        return;
    }
    let radian_conversion = ((3600.0 * 180.0) / std::f64::consts::PI) / 1.0e3;
    star.fwhmx_arcsec = star.fwhmx * (radian_conversion * pixel_size_x / focal_length) * f64::from(binning_x);
    star.fwhmy_arcsec = star.fwhmy * (radian_conversion * pixel_size_y / focal_length) * f64::from(binning_y);
}

/// `save_list`: the `.lst` text, one line per star (the caller writes it with the line ends of
/// the platform, the end of line of the engine). With `exact` the numbers keep all their digits,
/// for a list read again in place of a new detection.
pub fn star_list_text(stars: &[PsfStar], sf: &FinderParams, max_stars_fitted: usize, layer: usize, mag_offset: f64, exact: bool) -> String {
    let number = |v: f64, digits: usize| if exact { format!("{v:>10?}") } else { format!("{v:10.digits$}") };
    let mut out = String::new();
    out.push_str(&format!("# {} stars found using the following parameters:\n", stars.len()));
    out.push_str(&format!(
        "# sigma={:3.2} roundness={:3.2} radius={} relax={} profile={} minbeta={:3.1} max_stars={} layer={} minA={:3.2} maxA={:3.2} maxR={:3.2}\n",
        sf.sigma,
        sf.roundness,
        sf.radius,
        i32::from(sf.relax_checks),
        if sf.profile == Profile::Gaussian { 0 } else { 1 },
        sf.min_beta,
        max_stars_fitted,
        layer,
        sf.min_a,
        sf.max_a,
        sf.max_r
    ));
    out.push_str(
        "# star#\tlayer\tB\tA\tbeta\tX\tY\tFWHMx [px]\tFWHMy [px]\tFWHMx [\"]\tFWHMy [\"]\tangle\tRMSE\tmag\tSat\tProfile\tRA\tDec\n",
    );
    for (i, s) in stars.iter().enumerate() {
        let (beta, prof) = if s.profile == Profile::Gaussian { (-1.0, "Gaussian") } else { (s.beta, "Moffat") };
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.6}\t{:.6}\n",
            i + 1,
            s.layer,
            number(s.b, 6),
            number(s.a, 6),
            number(beta, 2),
            number(s.xpos, 2),
            number(s.ypos, 2),
            number(s.fwhmx, 2),
            number(s.fwhmy, 2),
            number(s.fwhmx_arcsec, 2),
            number(s.fwhmy_arcsec, 2),
            if exact { number(s.angle, 2) } else { format!("{:3.2}", s.angle) },
            if exact { number(s.rmse, 3) } else { c_exp_width(s.rmse, 3, 10) },
            number(s.mag + mag_offset, 2),
            i32::from(s.has_saturated),
            prof,
            s.ra,
            s.dec
        ));
    }
    out
}

/// C `%{width}.{prec}e` of the runtime of the reference (three exponent digits on Windows).
fn c_exp_width(v: f64, prec: usize, width: usize) -> String {
    let s = if v.is_finite() {
        astrot_core::cfmt::fmt_e(v, prec)
    } else if v.is_nan() {
        if v.is_sign_negative() { "-nan".into() } else { "nan".into() }
    } else if v < 0.0 {
        "-inf".into()
    } else {
        "inf".into()
    };
    format!("{s:>width$}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn exponent_format_matches_c() {
        // the C library of the Windows builds of the reference writes three digits
        let (small, large) = if cfg!(windows) { ("1.235e-004", "1.234e+004") } else { (" 1.235e-04", " 1.234e+04") };
        assert_eq!(c_exp_width(0.000_123_456, 3, 10), small);
        assert_eq!(c_exp_width(12345.0, 3, 10), large);
    }

    #[test]
    fn finds_synthetic_stars() {
        let (w, h) = (96usize, 80usize);
        let mut data = vec![0.1f32; w * h];
        let stars = [(20.3f64, 30.7f64, 0.5f64), (60.6, 20.2, 0.3), (70.1, 60.4, 0.6)];
        for (y, row) in data.chunks_mut(w).enumerate() {
            for (x, v) in row.iter_mut().enumerate() {
                let mut add = 0.0f64;
                for &(sx, sy, a) in &stars {
                    let dx = x as f64 + 0.5 - sx;
                    let dy = y as f64 + 0.5 - sy;
                    add += a * (-(dx * dx + dy * dy) / (2.0 * 1.5 * 1.5)).exp();
                }
                let noise = ((x * 7 + y * 13) % 17) as f64 * 0.0005;
                *v = (0.1 + add + noise) as f32;
            }
        }
        let st =
            astrot_stats::imstats::stats_float(&data, w, h, astrot_stats::imstats::STATS_BASIC, None, astrot_stats::imstats::Depth::Float)
                .unwrap();
        let layer = Layer {
            data: &data,
            width: w,
            height: h,
            mono: true,
            ushort: false,
            byte: false,
            median: st.median,
            bgnoise: st.bgnoise,
            max: st.max,
            norm_value: st.norm_value,
        };
        let res = find_stars(&layer, 0, &FinderParams::default(), None);
        assert_eq!(res.stars.len(), 3, "{res:?}");
        // brightest first; positions in display coordinates (y from the top)
        let s0 = &res.stars[0];
        assert!((s0.xpos - 70.1).abs() < 0.05 && (s0.ypos - (h as f64 - 60.4)).abs() < 0.05, "{s0:?}");
        // an area without data does not hide the stars of its rows and columns
        let mut holed = data.clone();
        for y in 15..40 {
            holed[y * w + 36..y * w + 44].fill(f32::NAN);
        }
        let res = find_stars(&Layer { data: &holed, ..layer }, 0, &FinderParams::default(), None);
        assert_eq!(res.stars.len(), 3, "{res:?}");
    }
}
