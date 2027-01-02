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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! Auto Stretch: from a linear image to a finished one in a single step.
//!
//! The background of every channel is levelled and laid on the chosen median. The light is split
//! in three: the stars, the broad shapes of the nebulae and their detail. The broad shapes go
//! through one smooth curve that leaves room up to the brightest diffuse light, the detail keeps
//! its contrast where that curve is flat (the cores), and the stars go through a curve of their
//! own. The colours are the ratios of the linear image, so nothing turns white before its time.

use astrot_core::{Error, Image, Result};
use astrot_cv::guided::box_blur_32f;
use serde::{Deserialize, Serialize};

/// The values of the window, all from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoStretchParams {
    /// Brightness of the background in the result.
    #[serde(alias = "target_median")]
    pub median: f32,
    /// How much the darkest parts stand out from the background.
    pub shadows: f32,
    /// Brightness of what lies between the background and the cores.
    pub midtones: f32,
    /// How much of the bright cores is recovered.
    pub highlights: f32,
    pub contrast: f32,
    /// How much the stars stand out.
    pub stars: f32,
    /// 0 is grey, 0.5 the colours of the linear image, 1 twice as vivid.
    pub color: f32,
}

impl Default for AutoStretchParams {
    fn default() -> Self {
        Self { median: 0.2, shadows: 0.5, midtones: 0.35, highlights: 0.5, contrast: 0.5, stars: 0.5, color: 0.5 }
    }
}

/// The darkest and the brightest background the curve can reach.
pub const MEDIAN_RANGE: (f32, f32) = (0.02, 0.5);
/// Length of the lines that tell a star from a nebula, in pixels.
const STAR_LINE: usize = 17;
/// Exponent of the curve of the stars.
const STAR_POWER: f32 = -0.45;
/// The level the contrast turns around.
const PIVOT: f64 = 0.4;
/// The brightest diffuse light is taken at least this many times the background, so that a field
/// of stars alone does not have its noise raised to the top.
const LEAST_RANGE: f32 = 12.0;

fn nth(v: &mut [f32], k: usize) -> f32 {
    *v.select_nth_unstable_by(k, f32::total_cmp).1
}

fn middle(v: &mut [f32]) -> f32 {
    if v.is_empty() { 0.0 } else { nth(v, v.len() / 2) }
}

/// At most a million samples of `n` pixels, those `keep` leaves in.
fn sample(n: usize, keep: impl Fn(usize) -> Option<f32> + Sync + Send) -> Vec<f32> {
    some(n, 1_000_000, keep)
}

/// At most `most` samples of `n` pixels.
fn some(n: usize, most: usize, keep: impl Fn(usize) -> Option<f32> + Sync + Send) -> Vec<f32> {
    let step = n.div_ceil(most).max(1);
    let at: Vec<Option<f32>> = crate::parx::collect_range(n.div_ceil(step), |i| keep(i * step));
    at.into_iter().flatten().collect()
}

/// Level and noise of the background: the stars and the nebulae are left out round by round.
fn background(mut v: Vec<f32>) -> (f32, f32) {
    let mut level = middle(&mut v);
    let mut noise = 0.0;
    for _ in 0..4 {
        let mut below: Vec<f32> = v.iter().filter(|&&x| x <= level).map(|&x| level - x).collect();
        noise = 1.4826 * middle(&mut below);
        if noise <= 0.0 {
            break;
        }
        v.retain(|&x| (x - level).abs() < 4.0 * noise);
        level = middle(&mut v);
    }
    (level, noise)
}

/// The lowest (or the highest) of the `STAR_LINE` pixels on a line centred on each one. The pixels
/// past an edge are the one on the edge.
///
/// Each pass joins two runs of pixels into one twice as long (1, 2, 4, 8, 16), and the last one
/// adds the seventeenth.
fn along(src: &[f32], out: &mut [f32], w: usize, h: usize, (dy, dx): (i64, i64), pick: impl Fn(f32, f32) -> f32 + Copy + Sync + Send) {
    const HALF: usize = STAR_LINE / 2;
    const BAND: usize = 48;
    const RUNS: [usize; 5] = [1, 2, 4, 8, 1];
    let wide = w + 2 * HALF;
    let reach = if dy == 0 { 0 } else { HALF };
    crate::parx::chunks_mut_enum_init(
        out,
        w * BAND,
        || vec![0.0f32; wide * (BAND + 2 * HALF)],
        |at, part, rows| {
            crate::parx::simd(|| {
                let count = part.len() / w;
                let lines = count + 2 * reach;
                for (k, row) in rows.chunks_exact_mut(wide).take(lines).enumerate() {
                    let y = (at * BAND + k).saturating_sub(reach).min(h - 1);
                    let line = &src[y * w..][..w];
                    row[..HALF].fill(line[0]);
                    row[HALF..HALF + w].copy_from_slice(line);
                    row[HALF + w..].fill(line[w - 1]);
                }
                if dy == 0 {
                    let mut next = vec![0.0f32; wide];
                    for (row, to) in rows.chunks_exact_mut(wide).zip(part.chunks_exact_mut(w)) {
                        let mut n = wide;
                        for run in RUNS {
                            n -= run;
                            for ((v, &a), &b) in next[..n].iter_mut().zip(&row[..n]).zip(&row[run..run + n]) {
                                *v = pick(a, b);
                            }
                            row[..n].copy_from_slice(&next[..n]);
                        }
                        to.copy_from_slice(&row[..w]);
                    }
                    return;
                }
                // On a slope the run of a row starts at its own column: `x` for the first row,
                // `x + dx` for the one below.
                let mut left = lines;
                for run in RUNS {
                    left -= run;
                    let shift = run as i64 * dx;
                    for k in 0..left {
                        let (above, below) = rows.split_at_mut((k + run) * wide);
                        let row = &mut above[k * wide..][..wide];
                        let other = &below[..wide];
                        let from = (-shift).max(0) as usize;
                        let to = wide - shift.max(0) as usize;
                        for (v, &o) in row[from..to].iter_mut().zip(&other[(from as i64 + shift) as usize..]) {
                            *v = pick(*v, o);
                        }
                    }
                }
                for (row, to) in rows.chunks_exact(wide).zip(part.chunks_exact_mut(w)) {
                    let first = (HALF as i64 - HALF as i64 * dx) as usize;
                    to.copy_from_slice(&row[first..first + w]);
                }
            });
        },
    );
}

/// The mean of the 9 x 9 pixels around each one; the pixels past an edge are the one on the edge.
fn mean9(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    const HALF: usize = 4;
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum_init(
        &mut out,
        w,
        || vec![0.0f32; w + 2 * HALF],
        |y, to, sums| {
            sums.fill(0.0);
            for k in 0..=2 * HALF {
                let line = &src[(y + k).saturating_sub(HALF).min(h - 1) * w..][..w];
                for (v, &a) in sums[HALF..HALF + w].iter_mut().zip(line) {
                    *v += a;
                }
            }
            let (first, last) = (sums[HALF], sums[HALF + w - 1]);
            sums[..HALF].fill(first);
            sums[HALF + w..].fill(last);
            to.copy_from_slice(&sums[..w]);
            for k in 1..=2 * HALF {
                for (v, &a) in to.iter_mut().zip(&sums[k..k + w]) {
                    *v += a;
                }
            }
            for v in to {
                *v /= 81.0;
            }
        },
    );
    out
}

/// The image without what is shorter than [`STAR_LINE`] in every direction: the stars go, the
/// filaments and the edges stay.
fn without_stars(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let low = |a: f32, b: f32| if b < a { b } else { a };
    let high = |a: f32, b: f32| if b > a { b } else { a };
    let (mut out, mut least) = (vec![0.0f32; w * h], vec![0.0f32; w * h]);
    along(src, &mut least, w, h, (0, 1), low);
    along(&least, &mut out, w, h, (0, 1), high);
    let mut open = vec![0.0f32; w * h];
    for way in [(1, 0), (1, 1), (1, -1)] {
        along(src, &mut least, w, h, way, low);
        along(&least, &mut open, w, h, way, high);
        crate::parx::each_mut_zip(&mut out, &open, |a, &b| *a = high(*a, b));
    }
    crate::parx::each_mut_zip(&mut out, src, |a, &b| *a = low(*a, b));
    out
}

/// The light under the stars. Noise and fine texture are not stars: they stay with the nebula, and
/// a star goes whole, from its core to its wings.
fn under_stars(light: &[f32], w: usize, h: usize, grain: f32, off: f32) -> Vec<f32> {
    let n = w * h;
    let high = |a: f32, b: f32| if b > a { b } else { a };
    let low = without_stars(light, w, h);
    // The lowest level of a noisy sky is under its middle by this much.
    let usual = middle(&mut sample(n, |i| Some(light[i] - low[i])));
    // Where the stars are, with a margin around them.
    let mut found = crate::parx::collect_range(n, |i| ((light[i] - low[i]) / (0.15 * low[i] + grain) - 1.0).clamp(0.0, 1.0));
    let mut wide = vec![0.0f32; n];
    along(&found, &mut wide, w, h, (0, 1), high);
    along(&wide, &mut found, w, h, (1, 0), high);
    drop(wide);
    let near = mean9(&found, w, h);
    drop(found);
    let smooth = mean9(&low, w, h);
    crate::parx::collect_range(n, |i| {
        let nebula = light[i].min(low[i] * 1.15 + grain);
        // over a bright nebula what stands out is mostly its own detail
        let star = near[i] * (off / low[i].max(off)).sqrt();
        (nebula + star * (smooth[i] + usual - nebula)).min(light[i])
    })
}

/// The two factors of the guided filter of a plane on itself: the broad shapes are `a * u + b`,
/// with their edges kept.
fn guide(u: &[f32], w: usize, h: usize, radius: usize, eps: f32) -> (Vec<f32>, Vec<f32>) {
    let k = 2 * radius + 1;
    let blur = |src: &[f32]| {
        let mut out = vec![0.0f32; w * h];
        box_blur_32f(src, &mut out, w, h, k);
        out
    };
    let mean = blur(u);
    let mut a = blur(&crate::parx::map_collect(u, |v| v * v));
    crate::parx::each_mut_zip(&mut a, &mean, |v, &m| {
        let var = (*v - m * m).max(0.0);
        *v = var / (var + eps);
    });
    let b = blur(&crate::parx::collect_range(w * h, |i| mean[i] * (1.0 - a[i])));
    (blur(&a), b)
}

/// The broad shapes of `u`: a wide guided filter, then a narrower one on what it leaves. The
/// factors change slowly, so they are found on an image `1 / step` the size and read between
/// its pixels.
fn broad(u: &[f32], w: usize, h: usize) -> Vec<f32> {
    let radius = (w.min(h) / 38).max(2);
    let narrow = (radius / 3).max(1);
    let step = (narrow / 4).clamp(1, 4);
    let (sw, sh) = (w.div_ceil(step), h.div_ceil(step));
    let mut small = vec![0.0f32; sw * sh];
    crate::parx::chunks_mut_enum(&mut small, sw, |sy, row| {
        let ys = sy * step..((sy + 1) * step).min(h);
        for (sx, v) in row.iter_mut().enumerate() {
            let xs = sx * step..((sx + 1) * step).min(w);
            let count = (ys.len() * xs.len()) as f32;
            *v = ys.clone().map(|y| u[y * w + xs.start..y * w + xs.end].iter().sum::<f32>()).sum::<f32>() / count;
        }
    });
    let (a1, b1) = guide(&small, sw, sh, (radius / step).max(1), 0.15);
    crate::parx::each_mut_enum(&mut small, |i, v| *v = *v * a1[i] + b1[i]);
    let (a2, b2) = guide(&small, sw, sh, (narrow / step).max(1), 0.05);
    // both filters in one: a2 * (a1 * u + b1) + b2
    let gain = crate::parx::collect_range(sw * sh, |i| a1[i] * a2[i]);
    let add = crate::parx::collect_range(sw * sh, |i| b1[i] * a2[i] + b2[i]);
    let place = |x: usize, n: usize| {
        let p = ((x as f32 + 0.5) / step as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        let at = (p as usize).min(n.saturating_sub(2));
        (at, p - at as f32)
    };
    let columns: Vec<(usize, f32)> = (0..w).map(|x| place(x, sw)).collect();
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum_init(
        &mut out,
        w,
        || (vec![0.0f32; sw + 1], vec![0.0f32; sw + 1]),
        |y, row, (ga, ad)| {
            let (sy, fy) = place(y, sh);
            let below = (sy + 1).min(sh - 1);
            for (line, plane) in [(&mut *ga, &gain), (&mut *ad, &add)] {
                for (x, v) in line[..sw].iter_mut().enumerate() {
                    let (p, q) = (plane[sy * sw + x], plane[below * sw + x]);
                    *v = p + fy * (q - p);
                }
                line[sw] = line[sw - 1];
            }
            for ((v, &src), &(x, fx)) in row.iter_mut().zip(&u[y * w..]).zip(&columns) {
                let g = ga[x] + fx * (ga[x + 1] - ga[x]);
                let a = ad[x] + fx * (ad[x + 1] - ad[x]);
                *v = src * g + a;
            }
        },
    );
    out
}

/// `((1 + x)^p - 1) / p`: from a curve that flattens at once (`p` = -1) to a logarithm (0).
fn power(x: f64, p: f64) -> f64 {
    let q = libm::log1p(x);
    if p.abs() < 1e-6 { q } else { libm::expm1(p * q) / p }
}

/// The scale at which the curve `power(x / s) / power(1 / s)` brings `x` to `y`.
fn scale_for(x: f64, y: f64, p: f64) -> f64 {
    let (mut low, mut high) = (-60.0f64, 6.0f64);
    for _ in 0..90 {
        let mid = (low + high) / 2.0;
        let s = libm::exp(mid);
        if power(x / s, p) / power(1.0 / s, p) > y {
            low = mid;
        } else {
            high = mid;
        }
    }
    libm::exp((low + high) / 2.0)
}

/// How far the midtones move at the ends of their range: under 3 the levels keep their order.
const MIDTONES: f64 = 2.4;

/// Moves the levels `u`, from 0 (the background) to 1 (the top), by the midtones `m`: 0.5 leaves
/// them, less darkens them and more brightens them. Both ends and the levels next to the
/// background, where the noise is, stay where they are.
fn midtones(u: f64, m: f64) -> f64 {
    let down = |u: f64, k: f64| u - k * u * u * (1.0 - u);
    let k = MIDTONES * 2.0 * (m - 0.5).abs();
    if m <= 0.5 {
        return down(u, k);
    }
    // the same curve turned over
    let (mut low, mut high) = (0.0f64, 1.0f64);
    for _ in 0..50 {
        let mid = (low + high) / 2.0;
        if down(mid, k) < u {
            low = mid;
        } else {
            high = mid;
        }
    }
    (low + high) / 2.0
}

/// The curve of the broad shapes over the logarithm of their level above the background.
struct Tone {
    from: f32,
    step: f32,
    table: Vec<f32>,
    /// The curve before darker midtones: the detail keeps the contrast it has there.
    before: Option<Vec<f32>>,
}

impl Tone {
    /// `anchor` is the logarithm of the background, `top` that of the brightest diffuse light.
    fn new(p: &AutoStretchParams, anchor: f32, top: f32) -> Self {
        let high = f64::from(p.highlights);
        let bend = -1.0 + 0.9 * high;
        let cap = 0.76 + 0.16 * (1.0 - high);
        let turn = 1.0 + 0.8 * f64::from(p.contrast);
        let k = libm::pow((1.0 - PIVOT) / PIVOT, 1.0 - turn);
        let contrast = |t: f64| {
            let q = libm::pow(t, turn);
            q / (q + libm::pow(1.0 - t, turn) / k)
        };
        let (mut low, mut up) = (0.0f64, 1.0f64);
        for _ in 0..60 {
            let mid = (low + up) / 2.0;
            if contrast(mid) * cap < f64::from(p.median) {
                low = mid;
            } else {
                up = mid;
            }
        }
        let s = scale_for(libm::exp(f64::from(anchor - top)), low, bend);
        let whole = power(1.0 / s, bend);
        let (ground, mid) = (contrast(low), f64::from(p.midtones));
        const N: usize = 16384;
        let from = anchor.min(0.0) - 8.0;
        let step = (top - from) / (N - 1) as f32;
        let curve = |bent: bool| -> Vec<f32> {
            let level = |i: usize| {
                let x = libm::exp(f64::from(from + i as f32 * step - top)).min(1.0);
                let t = contrast((power(x / s, bend) / whole).clamp(0.0, 1.0));
                let t = if bent && t > ground { ground + (1.0 - ground) * midtones((t - ground) / (1.0 - ground), mid) } else { t };
                (cap * t) as f32
            };
            (0..N).map(level).collect()
        };
        Self { from, step, table: curve(mid != 0.5), before: (mid < 0.5).then(|| curve(false)) }
    }

    /// The level at `v` and how fast it grows there.
    fn at(&self, v: f32) -> (f32, f32) {
        let x = ((v - self.from) / self.step).clamp(0.0, (self.table.len() - 1) as f32);
        let i = (x as usize).min(self.table.len() - 2);
        let (a, b) = (self.table[i], self.table[i + 1]);
        let level = a + (x - i as f32) * (b - a);
        if x >= (self.table.len() - 1) as f32 {
            return (level, 0.0);
        }
        let mut grows = (b - a) / self.step;
        if let Some(t) = &self.before {
            grows = grows.max((t[i + 1] - t[i]) / self.step * level / t[i].max(1e-6));
        }
        (level, grows)
    }
}

impl AutoStretchParams {
    /// An error when a value is out of its range.
    pub fn check(&self) -> Result<()> {
        let p = self;
        if !(MEDIAN_RANGE.0..=MEDIAN_RANGE.1).contains(&p.median) {
            return Err(Error::param("median", format!("must be between {} and {}", MEDIAN_RANGE.0, MEDIAN_RANGE.1)));
        }
        for (name, v) in [
            ("shadows", p.shadows),
            ("midtones", p.midtones),
            ("highlights", p.highlights),
            ("contrast", p.contrast),
            ("stars", p.stars),
            ("color", p.color),
        ] {
            if !(0.0..=1.0).contains(&v) {
                return Err(Error::param(name, "must be between 0 and 1"));
            }
        }
        Ok(())
    }
}

/// Stretch `img` in place.
pub fn apply(img: &mut Image, p: &AutoStretchParams) -> Result<()> {
    p.check()?;
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if n == 0 {
        return Ok(());
    }
    let planes: Vec<&[f32]> = img.planes().collect();
    let colour = channels == 3;
    // The borders no frame covers are zero in every channel: they are not background.
    let empty = |v: f32| v == 0.0 || !v.is_finite();
    let blank = |i: usize| planes.iter().all(|c| empty(c[i]));
    let ground: Vec<(f32, f32)> =
        crate::parx::tasks(&planes, |c| background(some(n, 250_000, |i| (!blank(i) && c[i].is_finite()).then(|| c[i]))));
    let white = planes.iter().map(|c| crate::parx::extremes(c).1).fold(f32::MIN, f32::max);
    let lowest = ground.iter().map(|g| g.0).fold(f32::MAX, f32::min);
    let noise = ground.iter().map(|g| g.1).fold(0.0, f32::max);
    let range = (white - lowest).max(1e-6);
    // The background stays this far above black, the same in every channel: its colour is taken off.
    let lift = ((6.0 - 4.0 * p.shadows) * noise).max(range * 1e-6);
    let whole = range + lift;
    let off = lift / whole;
    let level = |c: usize, v: f32| {
        if v.is_finite() { ((v - ground[c].0 + lift) / whole).max(off * 0.02) } else { off * 0.02 }
    };
    let weights = astrot_core::LUMA_REC709;
    let light: Vec<f32> = crate::parx::collect_range(n, |i| {
        if colour {
            weights[0] * level(0, planes[0][i]) + weights[1] * level(1, planes[1][i]) + weights[2] * level(2, planes[2][i])
        } else {
            level(0, planes[0][i])
        }
    });

    let plain = under_stars(&light, w, h, 3.0 * noise / whole, off);

    let fine = crate::parx::map_collect(&plain, |v| libm::logf(v / off));
    let base = broad(&fine, w, h);

    let anchor = middle(&mut sample(n, |i| (!blank(i)).then(|| fine[i])));
    let mut shapes = sample(n, |i| (!blank(i)).then(|| base[i]));
    let top = if shapes.is_empty() {
        0.0
    } else {
        let k = ((shapes.len() - 1) as f64 * 0.9997) as usize;
        nth(&mut shapes, k)
    }
    .max(anchor + libm::logf(LEAST_RANGE));
    let tone = Tone::new(p, anchor, top);

    // A star over a bright nebula counts for what it adds to it.
    let star = |i: usize| (light[i] - plain[i]).max(0.0) * libm::expf(-0.65 * base[i].max(0.0));
    // the texture of a nebula rises a little over what is around it, a star much more
    let mut bright = sample(n, |i| (light[i] > 2.0 * plain[i]).then(|| star(i)).filter(|&s| s > off));
    let typical = if bright.is_empty() { off } else { middle(&mut bright) };
    let wanted = 0.02 + 0.6 * libm::pow(f64::from(p.stars), 1.3);
    let star_power = f64::from(STAR_POWER);
    let star_scale = scale_for(f64::from(typical).min(0.5), wanted, star_power);
    let star_whole = power(1.0 / star_scale, star_power) as f32;
    let star_scale = star_scale as f32;

    let shine = |i: usize| {
        let (y, grows) = tone.at(base[i]);
        let cores = ((base[i] - 1.0) / 3.0).clamp(0.0, 1.0) * p.highlights;
        let keep = grows.max(cores * y * 0.9) * (1.0 + 0.5 * p.contrast);
        let mut v = (y + (fine[i] - base[i]) * keep).max(0.0);
        if v > 0.7 {
            v = 0.7 + 0.3 * libm::tanhf((v - 0.7) / 0.3);
        }
        let s = star(i);
        if s > 0.0 {
            let z = (libm::expm1f(STAR_POWER * libm::log1pf(s / star_scale)) / STAR_POWER / star_whole).clamp(0.0, 1.0);
            v = 1.0 - (1.0 - v) * (1.0 - z);
        }
        v
    };
    drop(planes);
    // Each pixel is read, then written in its place.
    let data = img.data_mut();
    if colour {
        let (red, rest) = data.split_at_mut(n);
        let (green, blue) = rest.split_at_mut(n);
        crate::parx::each_mut_enum3(red, green, blue, |i, r, g, b| {
            let was = [*r, *g, *b];
            if was.iter().all(|&v| empty(v)) {
                (*r, *g, *b) = (0.0, 0.0, 0.0);
                return;
            }
            let v = shine(i);
            let l = light[i];
            // the background keeps its own colour noise, whatever the strength of the colours
            let above = if l == plain[i] { fine[i] } else { libm::logf(l / off) };
            let signal = (above / 1.2).clamp(0.0, 1.0);
            let vivid = 1.0 + (2.0 * p.color - 1.0) * signal;
            let d = [0, 1, 2].map(|c| (level(c, was[c]) / l - 1.0) * vivid);
            let (up, down) = (d[0].max(d[1]).max(d[2]), d[0].min(d[1]).min(d[2]));
            // the colour that would leave the range is reduced, not cut channel by channel
            let mut part = 1.0f32;
            if v * (1.0 + up) > 1.0 {
                part = part.min((1.0 / v - 1.0) / up);
            }
            if down < -1.0 {
                part = part.min(-1.0 / down);
            }
            for (o, d) in [r, g, b].into_iter().zip(d) {
                *o = (v * (1.0 + d * part.max(0.0))).clamp(0.0, 1.0);
            }
        });
    } else {
        let (first, rest) = data.split_at_mut(n);
        crate::parx::each_mut_enum(first, |i, o| {
            *o = if empty(*o) { 0.0 } else { shine(i).clamp(0.0, 1.0) };
        });
        for other in rest.chunks_exact_mut(n) {
            other.copy_from_slice(first);
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A noisy sky with its own colour, a bright nebula with ripples and some stars.
    fn field(w: usize, h: usize, channels: usize) -> Image {
        let mut seed = 5u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 40) as f32) / ((1u64 << 24) as f32)
        };
        let tint = [1.0f32, 0.7, 0.5];
        let mut data = vec![0.0f32; w * h * channels];
        for c in 0..channels {
            for y in 0..h {
                for x in 0..w {
                    let noise = (0..12).map(|_| next()).sum::<f32>() - 6.0;
                    let (dx, dy) = (x as f32 - w as f32 / 2.0, y as f32 - h as f32 / 2.0);
                    let r2 = (dx * dx + dy * dy) / (h * h) as f32;
                    let ripple = 1.0 + 0.2 * (x as f32 / 6.0).sin();
                    let star = if x % 97 < 3 && y % 89 < 3 { 0.01 } else { 0.0 };
                    data[c * w * h + y * w + x] =
                        0.002 + 0.0004 * c as f32 + 0.00002 * noise + 0.2 * tint[c] * ripple * (-r2 * 90.0).exp() + star;
                }
            }
        }
        Image::from_planar(w, h, channels, data).unwrap()
    }

    #[test]
    fn the_background_lands_on_the_median_and_loses_its_tint() {
        for channels in [1, 3] {
            for median in [0.1, 0.2, 0.35] {
                for (shadows, contrast, highlights) in [(0.5, 0.5, 0.5), (0.0, 1.0, 0.0), (1.0, 0.0, 1.0)] {
                    let mut img = field(400, 300, channels);
                    apply(&mut img, &AutoStretchParams { median, shadows, contrast, highlights, ..Default::default() }).unwrap();
                    // a corner, away from the nebula
                    for c in 0..channels {
                        let plane = img.plane(c).unwrap();
                        let corner: Vec<f32> = (0..60).flat_map(|y| plane[y * 400..y * 400 + 60].to_vec()).collect();
                        let m = astrot_stats::median(&corner).unwrap() as f32;
                        assert!((m - median).abs() < 0.04, "{channels} channels, {median} {shadows} {contrast} {highlights}: {c} at {m}");
                    }
                    assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
                }
            }
        }
    }

    #[test]
    fn the_core_keeps_its_detail_and_its_colour() {
        let core = |highlights: f32| {
            let mut img = field(400, 300, 3);
            apply(&mut img, &AutoStretchParams { highlights, ..Default::default() }).unwrap();
            let row = |c: usize| img.plane(c).unwrap()[150 * 400 + 185..150 * 400 + 215].to_vec();
            let (red, blue) = (row(0), row(2));
            let span = |v: &[f32]| v.iter().copied().fold(0.0, f32::max) - v.iter().copied().fold(1.0, f32::min);
            assert!(red.iter().zip(&blue).all(|(r, b)| *r > b * 1.1), "the color stays: {red:?} {blue:?}");
            assert!(blue.iter().all(|v| *v < 0.95), "nothing burns: {blue:?}");
            span(&blue)
        };
        assert!(core(1.0) > 1.5 * core(0.0), "{} {}", core(1.0), core(0.0));
    }

    /// The midtones move, the background and the brightest light stay, and no level passes another.
    #[test]
    fn the_midtones_move_alone() {
        let tone = |m: f32| Tone::new(&AutoStretchParams { midtones: m, ..Default::default() }, 0.0, 4.0);
        let (dark, plain, light) = (tone(0.0), tone(0.5), tone(1.0));
        for t in [&dark, &light] {
            assert!((t.at(0.0).0 - plain.at(0.0).0).abs() < 1e-3 && (t.at(4.0).0 - plain.at(4.0).0).abs() < 1e-4);
            assert!(t.table.windows(2).all(|w| w[1] >= w[0]), "the levels keep their order");
        }
        assert!(dark.at(1.5).0 < plain.at(1.5).0 - 0.05 && light.at(1.5).0 > plain.at(1.5).0 + 0.05);
    }

    #[test]
    fn the_stars_follow_their_own_control() {
        let peak = |stars: f32| {
            let mut img = field(400, 300, 1);
            apply(&mut img, &AutoStretchParams { stars, ..Default::default() }).unwrap();
            (img.data()[90 * 400 + 98], astrot_stats::median(img.data()).unwrap())
        };
        let (low, high) = (peak(0.1), peak(0.9));
        assert!(high.0 > low.0 + 0.1, "{low:?} {high:?}");
        assert!((high.1 - low.1).abs() < 0.01, "the background does not move");
    }

    #[test]
    fn empty_borders_stay_black_and_odd_images_do_not_fail() {
        let mut img = field(200, 150, 3);
        for c in 0..3 {
            img.plane_mut(c).unwrap()[..200 * 40].fill(0.0);
        }
        apply(&mut img, &AutoStretchParams::default()).unwrap();
        assert!(img.plane(1).unwrap()[..200 * 40].iter().all(|v| *v == 0.0));
        let below: Vec<f32> = img.plane(1).unwrap()[200 * 40..].to_vec();
        assert!((astrot_stats::median(&below).unwrap() - 0.2).abs() < 0.04);
        for (w, h) in [(1, 1), (3, 2), (1, 40), (40, 1), (20, 20)] {
            for v in [0.0, 0.3, 1.0, f32::NAN] {
                for c in [1, 3] {
                    let mut img = Image::from_planar(w, h, c, vec![v; w * h * c]).unwrap();
                    apply(&mut img, &AutoStretchParams::default()).unwrap();
                    assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)), "{w}x{h}x{c} of {v}");
                }
            }
        }
        for bad in [f32::NAN, -0.1, 0.8] {
            assert!(apply(&mut field(20, 20, 1), &AutoStretchParams { median: bad, ..Default::default() }).is_err());
        }
    }

    #[test]
    fn the_lines_keep_the_lowest_and_the_highest_of_their_pixels() {
        let (w, h) = (61, 57);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 7919 + i * i * 31) % 1009) as f32).collect();
        let low = |a: f32, b: f32| if b < a { b } else { a };
        let high = |a: f32, b: f32| if b > a { b } else { a };
        for way in [(0, 1), (1, 0), (1, 1), (1, -1)] {
            let (mut least, mut most) = (vec![0.0; w * h], vec![0.0; w * h]);
            along(&src, &mut least, w, h, way, low);
            along(&src, &mut most, w, h, way, high);
            for (i, (l, m)) in least.iter().zip(&most).enumerate() {
                let line: Vec<f32> = (-8i64..=8)
                    .map(|k| {
                        let y = ((i / w) as i64 + k * way.0).clamp(0, h as i64 - 1) as usize;
                        let x = ((i % w) as i64 + k * way.1).clamp(0, w as i64 - 1) as usize;
                        src[y * w + x]
                    })
                    .collect();
                assert_eq!(*l, line.iter().copied().fold(f32::MAX, f32::min), "{way:?} at {i}");
                assert_eq!(*m, line.iter().copied().fold(f32::MIN, f32::max), "{way:?} at {i}");
            }
        }
    }

    #[test]
    fn the_mean_counts_the_pixels_around() {
        let (w, h) = (23, 19);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 7919) % 101) as f32).collect();
        for (i, v) in mean9(&src, w, h).iter().enumerate() {
            let at = |p: usize, k: usize, n: usize| (p + k).saturating_sub(4).min(n - 1);
            let sum: f32 = (0..81).map(|k| src[at(i / w, k / 9, h) * w + at(i % w, k % 9, w)]).sum();
            assert!((v - sum / 81.0).abs() < 1e-3, "{i}: {v}");
        }
    }
}
