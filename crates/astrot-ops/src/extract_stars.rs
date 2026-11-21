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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! `ImageBuffer::extractStars` of TStar: the stars of a monochrome frame as connected regions
//! above `median + sigma * MAD`, measured by their second moments (the Star Analysis dialog).

/// One star of [`extract_stars`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectedStar {
    /// Centroid column.
    pub x: f32,
    /// Centroid row.
    pub y: f32,
    /// Background-subtracted flux of the region.
    pub flux: f32,
    /// Largest value of the region.
    pub peak: f32,
    /// Semi-major axis, from the second moments.
    pub a: f32,
    /// Semi-minor axis.
    pub b: f32,
    /// Orientation of the major axis, radians.
    pub theta: f32,
    /// Half flux radius, `2 a`.
    pub hfr: f32,
}

impl DetectedStar {
    /// `sqrt(1 - (b / a)^2)`, zero for a point without extent.
    pub fn eccentricity(&self) -> f32 {
        if self.a > 1e-5 { (1.0 - (self.b / self.a) * (self.b / self.a)).max(0.0).sqrt() } else { 0.0 }
    }
}

/// `computeStatsHighPrecision` on a monochrome frame: the median and `1.4826 MAD` of the samples
/// in `[0, 1]`, read on a grid when the frame holds more than four million pixels.
fn median_and_mad(src: &[f32], w: usize, h: usize) -> (f32, f32) {
    let total = w * h;
    if total == 0 {
        return (0.0, 0.0);
    }
    let step = if total > 4_000_000 { ((total as f64 / 4_000_000.0).sqrt() as usize).max(1) } else { 1 };
    let mut samples: Vec<f32> = Vec::with_capacity(total / (step * step) + 1000);
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            if let Some(&v) = src.get(y * w + x)
                && (0.0..=1.0).contains(&v)
            {
                samples.push(v);
            }
        }
    }
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mid = samples.len() / 2;
    let cmp = |a: &f32, b: &f32| a.total_cmp(b);
    samples.select_nth_unstable_by(mid, cmp);
    let median = samples[mid];
    crate::parx::each_mut(&mut samples[..], |v| {
        *v = (*v - median).abs();
    });
    samples.select_nth_unstable_by(mid, cmp);
    (median, samples[mid] * 1.4826)
}

/// The stars of `src` (`w` x `h`, one plane): 4-connected regions above `median + sigma * MAD`
/// holding at least `min_area` pixels and some flux, measured on the background-subtracted values.
pub fn extract_stars(src: &[f32], w: usize, h: usize, sigma: f32, min_area: usize) -> Vec<DetectedStar> {
    let mut stars = Vec::new();
    if src.len() < w * h || w == 0 || h == 0 {
        return stars;
    }
    let (bg, rms) = median_and_mad(src, w, h);
    let threshold = bg + sigma * rms;
    let mut visited = vec![false; w * h];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                if visited[idx] || src[idx] <= threshold {
                    continue;
                }
                stack.clear();
                stack.push((x, y));
                visited[idx] = true;
                let (mut flux, mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
                let mut peak = src[idx];
                let mut count = 0usize;
                while let Some((cx, cy)) = stack.pop() {
                    let v = src[cy * w + cx];
                    let val = f64::from((v - bg).max(0.0));
                    peak = peak.max(v);
                    let (fx, fy) = (cx as f64, cy as f64);
                    flux += val;
                    sx += fx * val;
                    sy += fy * val;
                    sxx += fx * fx * val;
                    syy += fy * fy * val;
                    sxy += fx * fy * val;
                    count += 1;
                    let mut visit = |nx: usize, ny: usize| {
                        let n = ny * w + nx;
                        if !visited[n] && src[n] > threshold {
                            visited[n] = true;
                            stack.push((nx, ny));
                        }
                    };
                    if cx + 1 < w {
                        visit(cx + 1, cy);
                    }
                    if cx > 0 {
                        visit(cx - 1, cy);
                    }
                    if cy + 1 < h {
                        visit(cx, cy + 1);
                    }
                    if cy > 0 {
                        visit(cx, cy - 1);
                    }
                }
                if count >= min_area && flux > 0.0 {
                    let (mx, my) = (sx / flux, sy / flux);
                    let u20 = sxx / flux - mx * mx;
                    let u02 = syy / flux - my * my;
                    let u11 = sxy / flux - mx * my;
                    let delta = ((u20 - u02) * (u20 - u02) + 4.0 * u11 * u11).abs().sqrt();
                    let lam1 = (u20 + u02 + delta) / 2.0;
                    let lam2 = (u20 + u02 - delta) / 2.0;
                    let a = lam1.max(0.0).sqrt() as f32;
                    let b = lam2.max(0.0).sqrt() as f32;
                    stars.push(DetectedStar {
                        x: mx as f32,
                        y: my as f32,
                        flux: flux as f32,
                        peak,
                        a,
                        b,
                        theta: (0.5 * (2.0 * u11).atan2(u20 - u02)) as f32,
                        hfr: 2.0 * a,
                    });
                }
            }
        }
    });
    stars
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn blob(w: usize, h: usize, cx: f32, cy: f32, sx: f32, sy: f32) -> Vec<f32> {
        let mut d = vec![0.1_f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let e = ((x as f32 - cx) / sx).powi(2) + ((y as f32 - cy) / sy).powi(2);
                d[y * w + x] += 0.8 * (-e / 2.0).exp();
            }
        }
        d
    }

    #[test]
    fn a_round_star_is_found_at_its_centre_with_equal_axes() {
        let d = blob(64, 64, 30.0, 20.0, 2.0, 2.0);
        let stars = extract_stars(&d, 64, 64, 3.0, 5);
        assert_eq!(stars.len(), 1);
        let s = stars[0];
        assert!((s.x - 30.0).abs() < 0.2 && (s.y - 20.0).abs() < 0.2, "{s:?}");
        assert!((s.a - s.b).abs() < 0.2, "{s:?}");
        assert!(s.eccentricity() < 0.35, "{}", s.eccentricity());
        assert!((s.hfr - 2.0 * s.a).abs() < 1e-6);
    }

    #[test]
    fn an_elongated_star_has_a_larger_major_axis_along_x() {
        let d = blob(64, 64, 32.0, 32.0, 4.0, 2.0);
        let s = extract_stars(&d, 64, 64, 3.0, 5)[0];
        assert!(s.a > 1.5 * s.b, "{s:?}");
        assert!(s.theta.abs() < 0.2, "{}", s.theta);
        assert!(s.eccentricity() > 0.7);
    }

    #[test]
    fn a_higher_sigma_keeps_fewer_stars_and_a_flat_frame_none() {
        let mut d = blob(96, 64, 20.0, 20.0, 2.0, 2.0);
        let faint = blob(96, 64, 70.0, 40.0, 2.0, 2.0);
        for (a, b) in d.iter_mut().zip(&faint) {
            *a += (b - 0.1) * 0.05;
        }
        let low = extract_stars(&d, 96, 64, 3.0, 5).len();
        let high = extract_stars(&d, 96, 64, 20.0, 5).len();
        assert!(low >= high);
        assert!(extract_stars(&vec![0.3; 64 * 64], 64, 64, 3.0, 5).is_empty());
        assert!(extract_stars(&[], 0, 0, 3.0, 5).is_empty());
    }
}
