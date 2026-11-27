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

pub type Affine = [[f64; 3]; 2];

/// What a `.sasd` file holds.
#[derive(Debug, Clone, Default)]
pub struct DitherSet {
    /// The file names of the frames, without their directory.
    pub files: Vec<String>,
    /// The transform of every frame, `None` where the registration failed.
    pub transforms: Vec<Option<Affine>>,
    /// The shape of the reference frame, `(height, width)`; zero when the file does not say.
    pub ref_shape: (usize, usize),
}

/// Parse the matrix rows of one frame.
fn parse_matrix(kind: &str, rows: &[String]) -> Option<Affine> {
    let mut values: Vec<f64> = Vec::new();
    for row in rows {
        for word in row.replace(',', " ").split_whitespace() {
            values.push(word.parse().ok()?);
        }
    }
    match kind {
        "affine" | "similarity" if values.len() >= 6 => Some([[values[0], values[1], values[2]], [values[3], values[4], values[5]]]),
        "homography" if values.len() >= 9 => Some([[values[0], values[1], values[2]], [values[3], values[4], values[5]]]),
        _ => None,
    }
}

/// Parse the text of a `.sasd` alignment file.
pub fn parse_dither_set(text: &str) -> DitherSet {
    let mut out = DitherSet::default();
    let mut current: Option<String> = None;
    let mut kind = String::from("affine");
    let mut rows: Vec<String> = Vec::new();
    let mut in_matrix = false;
    let flush = |current: &mut Option<String>, kind: &str, rows: &mut Vec<String>, out: &mut DitherSet| {
        if let Some(file) = current.take() {
            let name = std::path::Path::new(&file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(file);
            out.files.push(name);
            out.transforms.push(parse_matrix(kind, rows));
        }
    };
    for line in text.lines() {
        let s = line.trim();
        if let Some(rest) = s.strip_prefix("REF_SHAPE:") {
            let parts: Vec<&str> = rest.trim().split(',').collect();
            if parts.len() >= 2
                && let (Ok(h), Ok(w)) = (parts[0].trim().parse::<usize>(), parts[1].trim().parse::<usize>())
            {
                out.ref_shape = (h, w);
            }
        } else if let Some(rest) = s.strip_prefix("FILE:") {
            flush(&mut current, &kind, &mut rows, &mut out);
            current = Some(rest.trim().to_string());
            kind = String::from("affine");
            rows.clear();
            in_matrix = false;
        } else if let Some(rest) = s.strip_prefix("KIND:") {
            kind = rest.trim().to_ascii_lowercase();
        } else if let Some(rest) = s.strip_prefix("MATRIX:") {
            in_matrix = true;
            let rest = rest.trim();
            if !rest.is_empty() && rest != "UNSUPPORTED" {
                rows.push(rest.to_string());
            }
        } else if in_matrix && !s.is_empty() && !s.starts_with('#') {
            if s == "UNSUPPORTED" {
                in_matrix = false;
            } else {
                rows.push(s.to_string());
            }
        }
    }
    flush(&mut current, &kind, &mut rows, &mut out);
    out
}

/// The rotation of the linear part of a transform, in degrees in (-180, 180].
fn rotation_deg(m: &Affine) -> f64 {
    m[1][0].atan2(m[0][0]).to_degrees()
}

/// The smallest signed difference of two angles in degrees, in (-180, 180].
fn angular_diff(a: f64, b: f64) -> f64 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

/// The steps between the frames that cross a meridian flip.
fn detect_flips(transforms: &[Option<Affine>]) -> Vec<bool> {
    let angles: Vec<Option<f64>> = crate::parx::map_collect(transforms, |m| m.as_ref().map(rotation_deg));
    let n = angles.len();
    if n < 2 {
        return Vec::new();
    }
    let reference = angles.iter().flatten().copied().next().unwrap_or(0.0);
    let flipped = |a: f64| angular_diff(a, reference).abs() > 90.0;
    (0..n - 1)
        .map(|i| match (angles[i], angles[i + 1]) {
            (Some(a0), Some(a1)) => flipped(a0) != flipped(a1),
            _ => false,
        })
        .collect()
}

/// Apply a transform to a point.
fn apply(m: &Affine, x: f64, y: f64) -> (f64, f64) {
    (m[0][0] * x + m[0][1] * y + m[0][2], m[1][0] * x + m[1][1] * y + m[1][2])
}

/// Where the centre of the frame went, relative to the first valid frame.
pub fn center_offsets(transforms: &[Option<Affine>], ref_shape: (usize, usize)) -> (Vec<f64>, Vec<f64>, Vec<bool>) {
    let (h, w) = ref_shape;
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let flips = detect_flips(transforms);
    let points: Vec<Option<(f64, f64)>> = crate::parx::map_collect(transforms, |m| m.as_ref().map(|m| apply(m, cx, cy)));
    let origin = points.iter().flatten().copied().next().unwrap_or((cx, cy));
    let dx = crate::parx::map_collect(&points[..], |p| p.map_or(f64::NAN, |(x, _)| x - origin.0));
    let dy = crate::parx::map_collect(&points[..], |p| p.map_or(f64::NAN, |(_, y)| y - origin.1));
    (dx, dy, flips)
}

/// The area of the convex hull of a point cloud, zero when the points do not span an area.
fn hull_area(points: &[(f64, f64)]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut p = points.to_vec();
    crate::parx::sort_stable(&mut p[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let mut lower: Vec<(f64, f64)> = Vec::new();
    for &pt in &p {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], pt) <= 0.0 {
            lower.pop();
        }
        lower.push(pt);
    }
    let mut upper: Vec<(f64, f64)> = Vec::new();
    for &pt in p.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], pt) <= 0.0 {
            upper.pop();
        }
        upper.push(pt);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    if lower.len() < 3 {
        return 0.0;
    }
    let mut area = 0.0;
    for i in 0..lower.len() {
        let a = lower[i];
        let b = lower[(i + 1) % lower.len()];
        area += a.0 * b.1 - b.0 * a.1;
    }
    (area / 2.0).abs()
}

/// The singular values of a point cloud, through the eigenvalues of its covariance.
fn singular_values(dx: &[f64], dy: &[f64]) -> (f64, f64) {
    let n = dx.len() as f64;
    if n == 0.0 {
        return (0.0, 0.0);
    }
    let mx = dx.iter().sum::<f64>() / n;
    let my = dy.iter().sum::<f64>() / n;
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for (x, y) in dx.iter().zip(dy) {
        let (u, v) = (x - mx, y - my);
        sxx += u * u;
        syy += v * v;
        sxy += u * v;
    }
    let trace = sxx + syy;
    let diff = ((sxx - syy) * (sxx - syy) + 4.0 * sxy * sxy).sqrt();
    let l1 = (trace + diff) / 2.0;
    let l2 = (trace - diff) / 2.0;
    (l1.max(0.0).sqrt(), l2.max(0.0).sqrt())
}

/// Pearson correlation of two series; zero when one of them is constant.
fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len()) as f64;
    if n < 2.0 {
        return 0.0;
    }
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut cov, mut va, mut vb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        cov += (x - ma) * (y - mb);
        va += (x - ma) * (x - ma);
        vb += (y - mb) * (y - mb);
    }
    if va <= 0.0 || vb <= 0.0 {
        return f64::NAN;
    }
    cov / (va.sqrt() * vb.sqrt())
}

/// The statistics of a dither pattern.
#[derive(Debug, Clone, Default)]
pub struct DitherStats {
    pub n: usize,
    pub rms_offset: f64,
    pub mean_radius: f64,
    pub max_radius: f64,
    pub mean_step: f64,
    pub max_step: f64,
    pub std_dx: f64,
    pub std_dy: f64,
    pub coverage_px: f64,
    pub pref_dir: f64,
    pub span_x: f64,
    pub span_y: f64,
    pub n_flip_transitions: usize,
    pub linearity_ratio: f64,
    pub temporal_drift_corr: f64,
    pub dir_consistency: f64,
    pub is_walking: bool,
    pub n_clusters: usize,
    pub mean_cluster_size: f64,
    pub max_cluster_size: usize,
    pub clustered_frac: f64,
    pub step_threshold: f64,
    pub is_clustered: bool,
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() { 0.0 } else { astrot_cv::fops::pairwise_sum64(values) / values.len() as f64 }
}

fn std(values: &[f64]) -> f64 {
    let m = mean(values);
    let squares: Vec<f64> = values.iter().map(|v| (v - m) * (v - m)).collect();
    mean(&squares).sqrt()
}

/// The clustering of the pointing positions: how many frames stayed on the same position.
fn cluster_stats(dx: &[f64], steps: &[f64]) -> (usize, f64, usize, f64, f64, bool) {
    if steps.is_empty() {
        return (1, 1.0, 1, 0.0, 0.0, false);
    }
    let n_frames = dx.len();
    let mut sorted = steps.to_vec();
    crate::parx::sort_total64(&mut sorted[..]);
    let threshold = if sorted.len() > 2 {
        let mut best_gap = 0.0f64;
        let mut gap_idx = 0usize;
        let upper = (sorted.len() as f64 * 0.85) as usize;
        // the gaps under the top fifteen per cent of the steps
        for i in 0..upper.min(sorted.len() - 1) {
            let gap = sorted[i + 1] - sorted[i];
            if gap > best_gap {
                best_gap = gap;
                gap_idx = i;
            }
        }
        if best_gap > 0.0 { (sorted[gap_idx] + sorted[gap_idx + 1]) / 2.0 } else { sorted[sorted.len() - 1] * 0.2 }
    } else {
        sorted[0] * 1.5
    };
    let max_step = steps.iter().copied().fold(f64::MIN, f64::max);
    // `min(max(0.5, min(t, max_step * 0.5)), 5.0)`, in that order as the reference.
    let threshold = threshold.min(max_step * 0.5).clamp(0.5, 5.0);
    let mut sizes: Vec<usize> = Vec::new();
    let mut run = 1usize;
    for s in steps {
        if *s <= threshold {
            run += 1;
        } else {
            sizes.push(run);
            run = 1;
        }
    }
    sizes.push(run);
    let n_clusters = sizes.len();
    let mean_size = sizes.iter().sum::<usize>() as f64 / n_clusters as f64;
    let max_size = sizes.iter().copied().max().unwrap_or(1);
    let problem: usize = sizes.iter().filter(|s| **s >= 3).sum();
    let clustered_frac = problem as f64 / n_frames.max(1) as f64;
    let is_clustered = mean_size > 3.0 && max_size > 4 && clustered_frac > 0.3;
    (n_clusters, mean_size, max_size, clustered_frac, threshold, is_clustered)
}

/// The statistics of the offsets of a sequence, with the reference rules for the walking noise
/// and for the flipped steps.
pub fn stats(dx: &[f64], dy: &[f64], flips: &[bool]) -> DitherStats {
    let n = dx.len();
    if n == 0 {
        return DitherStats::default();
    }
    let radii: Vec<f64> = dx.iter().zip(dy).map(|(x, y)| (x * x + y * y).sqrt()).collect();
    let steps: Vec<f64> =
        if n > 1 { (1..n).map(|i| ((dx[i] - dx[i - 1]).powi(2) + (dy[i] - dy[i - 1]).powi(2)).sqrt()).collect() } else { vec![0.0] };
    let flips = &flips[..flips.len().min(steps.len())];
    let mut valid_steps: Vec<f64> = steps.iter().zip(flips).filter(|(_, f)| !**f).map(|(s, _)| *s).collect();
    if valid_steps.is_empty() {
        valid_steps = steps.clone();
    }
    let points: Vec<(f64, f64)> = dx.iter().zip(dy).map(|(x, y)| (*x, *y)).collect();
    let coverage_px = if n >= 3 { hull_area(&points) } else { 0.0 };
    let (mut pref_dir, mut dir_consistency) = (0.0, 0.0);
    let step_angles: Vec<f64> = if n > 1 {
        (1..n)
            .zip(flips.iter())
            .filter(|(_, f)| !**f)
            .map(|(i, _)| (dy[i] - dy[i - 1]).atan2(dx[i] - dx[i - 1]).to_degrees().rem_euclid(360.0))
            .collect()
    } else {
        vec![0.0]
    };
    if n > 1 && !step_angles.is_empty() {
        let (s, c): (f64, f64) = step_angles.iter().fold((0.0, 0.0), |(s, c), a| {
            let r = a.to_radians();
            (s + r.sin(), c + r.cos())
        });
        pref_dir = s.atan2(c).to_degrees().rem_euclid(360.0);
        if step_angles.len() > 3 {
            let near = step_angles.iter().filter(|a| ((*a - pref_dir + 180.0).rem_euclid(360.0) - 180.0).abs() < 45.0).count();
            dir_consistency = near as f64 / step_angles.len() as f64;
        }
    }
    let linearity_ratio = if n >= 3 {
        let (s1, s2) = singular_values(dx, dy);
        s1 / (s2 + 1e-9)
    } else {
        1.0
    };
    let temporal_drift_corr = if n > 3 {
        let idx: Vec<f64> = crate::parx::collect_range(n, |i| i as f64);
        pearson(&idx, &radii)
    } else {
        0.0
    };
    let lin_fired = linearity_ratio > 4.0;
    let tdc_fired = temporal_drift_corr.abs() > 0.85;
    let dir_fired = dir_consistency > 0.65;
    let is_walking = lin_fired || (tdc_fired && (lin_fired || dir_fired));
    let (n_clusters, mean_cluster_size, max_cluster_size, clustered_frac, step_threshold, is_clustered) = cluster_stats(dx, &valid_steps);
    DitherStats {
        n,
        rms_offset: (dx.iter().zip(dy).map(|(x, y)| x * x + y * y).sum::<f64>() / n as f64).sqrt(),
        mean_radius: mean(&radii),
        max_radius: radii.iter().copied().fold(f64::MIN, f64::max),
        mean_step: mean(&valid_steps),
        max_step: valid_steps.iter().copied().fold(f64::MIN, f64::max),
        std_dx: std(dx),
        std_dy: std(dy),
        coverage_px,
        pref_dir,
        span_x: dx.iter().copied().fold(f64::MIN, f64::max) - dx.iter().copied().fold(f64::MAX, f64::min),
        span_y: dy.iter().copied().fold(f64::MIN, f64::max) - dy.iter().copied().fold(f64::MAX, f64::min),
        n_flip_transitions: flips.iter().filter(|f| **f).count(),
        linearity_ratio,
        temporal_drift_corr,
        dir_consistency,
        is_walking,
        n_clusters,
        mean_cluster_size,
        max_cluster_size,
        clustered_frac,
        step_threshold,
        is_clustered,
    }
}

/// The analysis of a set of frames: the statistics of the ones that were registered, with their
/// offsets and their steps.
#[derive(Debug, Clone, Default)]
pub struct DitherAnalysis {
    pub stats: DitherStats,
    /// The registered frames, as places in the set.
    pub index: Vec<usize>,
    pub dx: Vec<f64>,
    pub dy: Vec<f64>,
    /// Whether the step after each registered frame crosses a meridian flip.
    pub flips: Vec<bool>,
    pub steps: Vec<f64>,
    /// The directions of the steps, degrees.
    pub angles: Vec<f64>,
    pub n_total: usize,
    pub n_failed: usize,
}

/// The whole analysis of a set of frames; nothing under two registered frames. Without the size of
/// the reference the offsets are the translations of the transforms.
pub fn analyze(set: &DitherSet) -> Option<DitherAnalysis> {
    let (dx, dy, flips) = if set.ref_shape == (0, 0) {
        let t = |k: usize| set.transforms.iter().map(|m| m.map_or(f64::NAN, |m| m[k][2])).collect::<Vec<f64>>();
        (t(0), t(1), detect_flips(&set.transforms))
    } else {
        center_offsets(&set.transforms, set.ref_shape)
    };
    let index: Vec<usize> = (0..dx.len()).filter(|&i| !dx[i].is_nan() && !dy[i].is_nan()).collect();
    if index.len() < 2 {
        return None;
    }
    let pick = |v: &[f64]| index.iter().map(|&i| v[i]).collect::<Vec<f64>>();
    let (x, y) = (pick(&dx), pick(&dy));
    let flips: Vec<bool> = flips.into_iter().take(index.len() - 1).collect();
    let keep: Vec<usize> = (0..index.len() - 1).filter(|&i| !flips[i]).collect();
    let keep = if keep.is_empty() { (0..index.len() - 1).collect() } else { keep };
    let steps = keep.iter().map(|&i| (x[i + 1] - x[i]).hypot(y[i + 1] - y[i])).collect();
    let angles = keep.iter().map(|&i| (y[i + 1] - y[i]).atan2(x[i + 1] - x[i]).to_degrees().rem_euclid(360.0)).collect();
    Some(DitherAnalysis {
        stats: stats(&x, &y, &flips),
        n_total: set.transforms.len(),
        n_failed: set.transforms.len() - index.len(),
        index,
        dx: x,
        dy: y,
        flips,
        steps,
        angles,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn rotation(theta: f64, tx: f64, ty: f64) -> Affine {
        let (s, c) = theta.to_radians().sin_cos();
        [[c, -s, tx], [s, c, ty]]
    }

    #[test]
    fn a_sasd_file_is_read_with_its_matrices() {
        let text = "REF_SHAPE: 200, 300\n\
                    FILE: /a/frame_0001.fit\nKIND: affine\nMATRIX: 1, 0, 5, 0, 1, 7\n\
                    FILE: /a/frame_0002.fit\nKIND: similarity\nMATRIX: 0.5 0 100\n0 0.5 -2\n\
                    FILE: /a/frame_0003.fit\nKIND: affine\nMATRIX: UNSUPPORTED\n";
        let sasd = parse_dither_set(text);
        assert_eq!(sasd.ref_shape, (200, 300));
        assert_eq!(sasd.files, vec!["frame_0001.fit", "frame_0002.fit", "frame_0003.fit"]);
        assert_eq!(sasd.transforms[0], Some([[1.0, 0.0, 5.0], [0.0, 1.0, 7.0]]));
        assert_eq!(sasd.transforms[1], Some([[0.5, 0.0, 100.0], [0.0, 0.5, -2.0]]));
        assert!(sasd.transforms[2].is_none());
    }

    #[test]
    fn the_centre_moves_with_the_transform_and_a_flip_is_a_step() {
        let shape = (200usize, 300usize);
        // The first frame sits at the reference, the second is shifted by 5 px, the third is
        // rotated by 180 degrees (a meridian flip), the fourth is not.
        let transforms = vec![
            Some(rotation(0.0, 0.0, 0.0)),
            Some(rotation(0.0, 5.0, 0.0)),
            Some(rotation(180.0, 0.0, 0.0)),
            Some(rotation(180.0, 5.0, 0.0)),
        ];
        let (dx, dy, flips) = center_offsets(&transforms, shape);
        assert!((dx[0]).abs() < 1e-9 && (dy[0]).abs() < 1e-9);
        assert!((dx[1] - 5.0).abs() < 1e-9);
        // A frame rotated by 180 degrees around the origin puts the centre at the opposite side.
        assert!((dx[2] + 300.0).abs() < 1e-9, "{}", dx[2]);
        assert_eq!(flips, vec![false, true, false]);
    }

    #[test]
    fn the_statistics_follow_the_reference_definitions() {
        // A linear walk of 0.9 px per frame in x: the linearity ratio is large and the temporal
        // drift is close to one, so the pattern is walking noise.
        let n = 12;
        let dx: Vec<f64> = (0..n).map(|i| i as f64 * 0.9).collect();
        let dy = vec![0.0; n];
        let walk = stats(&dx, &dy, &vec![false; n - 1]);
        assert_eq!(walk.n, n);
        assert!(walk.linearity_ratio > 4.0, "{}", walk.linearity_ratio);
        assert!(walk.temporal_drift_corr > 0.85, "{}", walk.temporal_drift_corr);
        assert!(walk.is_walking);
        assert!((walk.span_x - 9.9).abs() < 1e-9);
        assert!((walk.mean_step - 0.9).abs() < 1e-9);
        assert_eq!(walk.coverage_px, 0.0, "a straight track has no area");
        // The same frames on a grid are not walking noise.
        let dx: Vec<f64> = (0..n).map(|i| ((i % 4) as f64) * 10.0).collect();
        let dy: Vec<f64> = (0..n).map(|i| ((i / 4) as f64) * 10.0).collect();
        let grid = stats(&dx, &dy, &vec![false; n - 1]);
        assert!(!grid.is_walking);
        assert!(grid.coverage_px > 60.0, "{}", grid.coverage_px);
    }

    #[test]
    fn an_empty_file_is_refused_by_the_caller() {
        let sasd = parse_dither_set("nothing here");
        assert!(sasd.transforms.is_empty());
        assert!(analyze(&sasd).is_none());
    }

    #[test]
    fn a_frame_that_failed_does_not_spoil_the_statistics() {
        let frame = |x: f64, y: f64| Some([[1.0, 0.0, x], [0.0, 1.0, y]]);
        let set = DitherSet {
            files: vec![String::new(); 5],
            transforms: vec![frame(0.0, 0.0), frame(3.0, 4.0), None, frame(6.0, 0.0), frame(0.0, 8.0)],
            ref_shape: (100, 200),
        };
        let a = analyze(&set).unwrap();
        assert_eq!((a.n_total, a.n_failed, a.stats.n), (5, 1, 4));
        assert_eq!(a.index, vec![0, 1, 3, 4]);
        assert!(a.stats.rms_offset.is_finite());
        assert_eq!(a.steps[0], 5.0);
        // without the size of the reference the translations are taken as they are
        let raw = analyze(&DitherSet { ref_shape: (0, 0), ..set }).unwrap();
        assert_eq!(raw.dx, a.dx);
    }
}
