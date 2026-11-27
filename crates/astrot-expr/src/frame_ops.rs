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
// This file is derived from or incorporates code from Seti Astro Suite Pro
// (https://github.com/setiastro/setiastrosuitepro), Copyright (C) Franklin
// Marek, licensed under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The functions of Pixel Math that read a whole channel: statistics, normalisations and small
//! filters. Their argument is evaluated over the frame once per channel, and what they return is
//! either one number of the channel or a new plane.

use astrot_cv::fops::{np_mean, np_median, np_var};
use astrot_cv::{guided, smooth};

/// What a frame function computes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFn {
    Med,
    Mean,
    Std,
    Mad,
    Min,
    Max,
    Percentile,
    Normalize01,
    Zscore,
    BoxBlur,
    Gauss,
    Median,
    Unsharp,
}

/// The result of a frame function on one channel.
#[derive(Debug, Clone, PartialEq)]
pub enum Channel {
    Level(f64),
    Plane(Vec<f32>),
}

impl FrameFn {
    /// The function of a name with `n` arguments.
    pub fn resolve(name: &str, n: usize) -> Option<Self> {
        Some(match (name, n) {
            ("med", 1) => Self::Med,
            ("mean", 1) => Self::Mean,
            ("std", 1) => Self::Std,
            ("mad", 1) => Self::Mad,
            ("min", 1) => Self::Min,
            ("max", 1) => Self::Max,
            ("percentile", 2) => Self::Percentile,
            ("normalize01", 1) => Self::Normalize01,
            ("zscore", 1) => Self::Zscore,
            ("boxblur", 1 | 2) => Self::BoxBlur,
            ("gauss", 1 | 2) => Self::Gauss,
            ("median", 1 | 2) => Self::Median,
            ("unsharp", 1..=3) => Self::Unsharp,
            _ => return None,
        })
    }

    /// The function over a plane of `w` columns; `p` are the numbers after the image and
    /// `bottom_up` says that the first row of the plane is the bottom of the image.
    pub fn run(self, a: &[f32], w: usize, h: usize, p: &[f64], bottom_up: bool) -> Channel {
        let arg = |k: usize, d: f64| p.get(k).copied().unwrap_or(d);
        let range = || a.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        if a.is_empty() {
            return Channel::Level(0.0);
        }
        match self {
            Self::Med => Channel::Level(f64::from(np_median(a))),
            Self::Mean => Channel::Level(f64::from(np_mean(a))),
            Self::Std => Channel::Level(f64::from(np_var(a).sqrt())),
            Self::Mad => {
                let m = np_median(a);
                let d: Vec<f32> = crate::parx::map_collect(a, |v| (v - m).abs());
                Channel::Level(f64::from((f64::from(np_median(&d)) * 1.4826) as f32))
            }
            Self::Min => Channel::Level(f64::from(range().0)),
            Self::Max => Channel::Level(f64::from(range().1)),
            Self::Percentile => Channel::Level(f64::from(percentile(&mut a.to_vec(), arg(0, 50.0).clamp(0.0, 100.0)))),
            Self::Normalize01 => {
                let (lo, hi) = range();
                let d = ((f64::from(hi) - f64::from(lo)).max(1e-12)) as f32;
                Channel::Plane(crate::parx::map_collect(a, |v| ((v - lo) / d).clamp(0.0, 1.0)))
            }
            Self::Zscore => {
                let m = np_mean(a);
                let s = f64::from(np_var(a).sqrt()).max(1e-12) as f32;
                Channel::Plane(crate::parx::map_collect(a, |v| (v - m) / s))
            }
            Self::BoxBlur => Channel::Plane(box_blur(a, w, h, arg(0, 3.0).max(1.0) as usize, bottom_up)),
            Self::Gauss => Channel::Plane(gauss(a, w, h, arg(0, 1.0))),
            Self::Median => {
                let k = (arg(0, 3.0).max(1.0) as usize) | 1;
                // The reference has no single precision median above 5x5 and falls back to the box.
                if k > 5 {
                    return Channel::Plane(box_blur(a, w, h, k, bottom_up));
                }
                let mut out = vec![0.0f32; a.len()];
                smooth::median_blur_32f(a, &mut out, w, h, k);
                Channel::Plane(out)
            }
            Self::Unsharp => {
                let blur = gauss(a, w, h, arg(0, 1.5));
                let amount = arg(1, 1.0) as f32;
                let mut out = a.to_vec();
                crate::parx::each_mut_zip(&mut out[..], &blur[..], |v, b| *v = (*v + amount * (*v - b)).clamp(0.0, 1.0));
                Channel::Plane(out)
            }
        }
    }
}

/// `cv2.blur(ch, (k, k))`. The anchor of an even kernel sits one sample to the right, so the rows
/// are read in the order they are looked at.
fn box_blur(a: &[f32], w: usize, h: usize, k: usize, bottom_up: bool) -> Vec<f32> {
    let mut out = vec![0.0f32; a.len()];
    if bottom_up && k % 2 == 0 {
        let turn = |v: &[f32]| v.chunks(w).rev().flatten().copied().collect::<Vec<f32>>();
        guided::box_blur_32f_101(&turn(a), &mut out, w, h, k);
        return turn(&out);
    }
    guided::box_blur_32f_101(a, &mut out, w, h, k);
    out
}

/// `cv2.GaussianBlur(ch, (k, k), sigma)` with `k = 2 int(3 sigma) + 1`.
fn gauss(a: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let k = (2 * (3.0 * sigma).max(0.0) as usize + 1).max(1);
    let mut out = vec![0.0f32; a.len()];
    smooth::gaussian_blur_32f_ksize(a, &mut out, w, h, k, sigma);
    out
}

/// `np.percentile` of a single precision sample: the rank is in single precision too.
fn percentile(v: &mut [f32], q: f64) -> f32 {
    let n = v.len();
    let vi = (n - 1) as f32 * (q as f32 / 100.0);
    let lo = (vi.floor() as usize).min(n - 1);
    let t = (f64::from(vi) - lo as f64) as f32;
    let (_, a, rest) = v.select_nth_unstable_by(lo, f32::total_cmp);
    let a = *a;
    let b = rest.iter().copied().min_by(f32::total_cmp).unwrap_or(a);
    let d = b - a;
    if t >= 0.5 { b - d * (1.0 - t) } else { a + d * t }
}
