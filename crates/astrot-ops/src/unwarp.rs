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
//
// The interpolation follows SciPy (`scipy.ndimage.map_coordinates`, orders 0, 1
// and 3 with the constant boundary), Copyright (C) 2003-2025 SciPy Developers,
// BSD-3-Clause; the spline coefficients are the cubic B-spline ones solved with
// mirror boundaries as the reference filter does.
// -----------------------------------------------------------------------------

use astrot_core::wcs::Wcs;

/// How the source is read between its samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnwarpOrder {
    /// Nearest sample.
    Nearest,
    /// Bilinear blend of the four surrounding samples.
    Bilinear,
    /// Cubic B-spline through the sixteen surrounding samples, the default of the reference.
    Bicubic,
}

impl UnwarpOrder {
    /// The order of the dialog translated to the spline degree: 0, 1 or 3.
    pub fn from_order(order: u32) -> Option<UnwarpOrder> {
        match order {
            0 => Some(UnwarpOrder::Nearest),
            1 => Some(UnwarpOrder::Bilinear),
            3 => Some(UnwarpOrder::Bicubic),
            _ => None,
        }
    }
}

/// The canvas the unwarped frame needs, and how far the corners moved to get there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnwarpGeometry {
    /// Width of the output frame.
    pub out_w: usize,
    /// Height of the output frame.
    pub out_h: usize,
    /// Column of the source frame the first output column corresponds to.
    pub x0: i64,
    /// Row of the source frame the first output row corresponds to.
    pub y0: i64,
    /// Samples of the output per sample of the source.
    pub growth: f64,
    /// Largest distance a border or grid point of the source moved, in pixels.
    pub max_shift: f64,
    /// Median of that distance, in pixels.
    pub med_shift: f64,
}

/// The linear part of the solution: the same reference pixel, tangent point and matrix with
/// the distortion taken away.
pub fn linear_wcs(wcs: &Wcs) -> Wcs {
    Wcs { crval: wcs.crval, crpix: wcs.crpix, cd: wcs.cd, sip_a: Vec::new(), sip_b: Vec::new(), sip_ap: Vec::new(), sip_bp: Vec::new() }
}

/// The points the reference walks to find the footprint: the four borders sampled ninety six
/// times and a grid of twenty four by twenty four inside them, as zero based coordinates.
pub fn border_and_grid(w: usize, h: usize) -> Vec<[f64; 2]> {
    const EDGE: usize = 96;
    const GRID: usize = 24;
    let lin = |n: usize, k: usize| {
        if n <= 1 { 0.0 } else { (n - 1) as f64 * k as f64 / (EDGE - 1) as f64 }
    };
    let _ = lin;
    let x_line = linspace(0.0, (w as f64) - 1.0, EDGE);
    let y_line = linspace(0.0, (h as f64) - 1.0, EDGE);
    let gx = linspace(0.0, (w as f64) - 1.0, GRID);
    let gy = linspace(0.0, (h as f64) - 1.0, GRID);
    let mut px = Vec::with_capacity(EDGE * 4 + GRID * GRID);
    let mut py = Vec::with_capacity(EDGE * 4 + GRID * GRID);
    px.extend_from_slice(&x_line);
    py.extend(std::iter::repeat_n(0.0, EDGE));
    px.extend_from_slice(&x_line);
    py.extend(std::iter::repeat_n((h as f64) - 1.0, EDGE));
    px.extend(std::iter::repeat_n(0.0, EDGE));
    py.extend_from_slice(&y_line);
    px.extend(std::iter::repeat_n((w as f64) - 1.0, EDGE));
    py.extend_from_slice(&y_line);
    for &y in &gy {
        for &x in &gx {
            px.push(x);
            py.push(y);
        }
    }
    px.into_iter().zip(py).map(|(x, y)| [x, y]).collect()
}

fn linspace(a: f64, b: f64, n: usize) -> Vec<f64> {
    if n <= 1 {
        return vec![a];
    }

    crate::parx::collect_range(n, |i| a + (b - a) * i as f64 / (n - 1) as f64)
}

/// The world position of a zero based pixel of the frame, with the distortion of the solution.
pub fn pixel_to_world(wcs: &Wcs, x: f64, y: f64) -> Option<[f64; 2]> {
    wcs.pixel_to_world([x + 1.0, y + 1.0])
}

/// The zero based pixel of the frame a world position falls on: the inverse of the solution,
/// with the distortion iterated as the SIP convention asks (the linear position minus the
/// polynomial at the current estimate, repeated until it settles), then turned to the zero
/// based coordinates of the reference.
pub fn world_to_pixel(wcs: &Wcs, ra: f64, dec: f64) -> Option<[f64; 2]> {
    let p = wcs.world_to_pixel(ra, dec)?;
    Some([p[0] - 1.0, p[1] - 1.0])
}

/// The canvas the unwarped frame needs, or nothing when the solution has no usable matrix.
pub fn compute_geometry(wcs: &Wcs, w: usize, h: usize, expand: bool) -> Option<UnwarpGeometry> {
    let linear = linear_wcs(wcs);
    let points = border_and_grid(w, h);
    let mut xmin = f64::INFINITY;
    let mut xmax = f64::NEG_INFINITY;
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    let mut shifts = Vec::with_capacity(points.len());
    for p in &points {
        let world = pixel_to_world(wcs, p[0], p[1])?;
        let back = linear.world_to_pixel(world[0], world[1])?;
        let (tx, ty) = (back[0] - 1.0, back[1] - 1.0);
        if !tx.is_finite() || !ty.is_finite() {
            continue;
        }
        xmin = xmin.min(tx);
        xmax = xmax.max(tx);
        ymin = ymin.min(ty);
        ymax = ymax.max(ty);
        shifts.push((tx - p[0]).hypot(ty - p[1]));
    }
    if !xmin.is_finite() || !xmax.is_finite() || !ymin.is_finite() || !ymax.is_finite() {
        return None;
    }
    let (x0, y0, out_w, out_h) = if expand {
        let x0 = xmin.floor() as i64;
        let y0 = ymin.floor() as i64;
        let out_w = (xmax.ceil() as i64) - x0 + 1;
        let out_h = (ymax.ceil() as i64) - y0 + 1;
        (x0, y0, out_w, out_h)
    } else {
        (0, 0, w as i64, h as i64)
    };
    if out_w <= 0 || out_h <= 0 {
        return None;
    }
    let mut sorted = shifts.clone();
    crate::parx::sort_stable(&mut sorted[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let med = if sorted.is_empty() { 0.0 } else { sorted[sorted.len() / 2] };
    Some(UnwarpGeometry {
        out_w: out_w as usize,
        out_h: out_h as usize,
        x0,
        y0,
        growth: (out_w * out_h) as f64 / (w * h) as f64,
        max_shift: sorted.last().copied().unwrap_or(0.0),
        med_shift: med,
    })
}

/// The cubic B-spline coefficients of a plane, one row at a time and then one column at a time,
/// with the mirror boundary of the reference: the samples outside the plane continue it as a
/// mirror without repeating the edge.
pub fn spline_coefficients(plane: &[f32], w: usize, h: usize) -> Vec<f64> {
    let mut out: Vec<f64> = crate::parx::map_collect(&plane[..w * h], |v| f64::from(*v));
    let along = Line::new(w);
    crate::parx::chunks_mut(&mut out[..], w.max(1), |row| along.solve_row(row));
    let down = Line::new(h);
    crate::parx::taps::columns(&mut out[..], w, |_, rows| down.solve(rows));
    out
}

/// The tridiagonal system of a line of samples: `(2/3) c0 + (1/3) c1 = x0` at the first,
/// `(1/6) c[i-1] + (2/3) c[i] + (1/6) c[i+1] = x[i]` inside and
/// `(1/3) c[n-2] + (2/3) c[n-1] = x[n-1]` at the last, by the Thomas algorithm: what each sample
/// takes of the one before and is divided by, and what it takes of the one after on the way back.
struct Line {
    forward: Vec<(f64, f64)>,
    back: Vec<f64>,
}

impl Line {
    fn new(n: usize) -> Self {
        let (a, b, c) = (1.0f64 / 6.0, 2.0f64 / 3.0, 1.0f64 / 6.0);
        let (mut forward, mut back) = (vec![(0.0, b); n], vec![(1.0 / 3.0) / b; n]);
        for i in 1..n {
            let (ai, ci) = if i == n - 1 { (1.0 / 3.0, 0.0) } else { (a, c) };
            let m = b - ai * back[i - 1];
            forward[i] = (ai, m);
            back[i] = ci / m;
        }
        Self { forward, back }
    }

    /// The solution of one line in the place of its samples.
    fn solve_row(&self, row: &mut [f64]) {
        let n = row.len();
        if n < 2 {
            return;
        }
        row[0] /= self.forward[0].1;
        for i in 1..n {
            let (a, m) = self.forward[i];
            row[i] = (row[i] - a * row[i - 1]) / m;
        }
        for i in (0..n - 1).rev() {
            row[i] -= self.back[i] * row[i + 1];
        }
    }

    /// [`Self::solve_row`] for all the lines that run across `rows` together.
    fn solve(&self, rows: &mut [&mut [f64]]) {
        let n = rows.len();
        if n < 2 {
            return;
        }
        crate::parx::simd(|| {
            rows[0].iter_mut().for_each(|v| *v /= self.forward[0].1);
            for i in 1..n {
                let (above, below) = rows.split_at_mut(i);
                let (a, m) = self.forward[i];
                below[0].iter_mut().zip(&*above[i - 1]).for_each(|(v, p)| *v = (*v - a * p) / m);
            }
            for i in (0..n - 1).rev() {
                let (above, below) = rows.split_at_mut(i + 1);
                let c = self.back[i];
                above[i].iter_mut().zip(&*below[0]).for_each(|(v, p)| *v -= c * p);
            }
        });
    }
}

/// The weight of the cubic B-spline at `t` samples from its centre.
fn b3(t: f64) -> f64 {
    let t = t.abs();
    if t < 1.0 {
        2.0 / 3.0 - t * t + 0.5 * t * t * t
    } else if t < 2.0 {
        let u = 2.0 - t;
        u * u * u / 6.0
    } else {
        0.0
    }
}

/// The index the mirror boundary of the reference gives a sample, without repeating the edge.
fn mirrored(mut k: i64, n: usize) -> usize {
    let n = n as i64;
    if n <= 1 {
        return 0;
    }
    while k < 0 || k >= n {
        if k < 0 {
            k = -k;
        }
        if k >= n {
            k = 2 * n - 2 - k;
        }
    }
    k as usize
}

/// A cubic B-spline through a plane, sampled at fractional coordinates in the way the
/// reference library samples it: anything outside the samples of the plane, the last of which
/// sits at `n - 1`, takes the fill value.
#[derive(Debug, Clone)]
pub struct SplineSurface {
    coeff: Vec<f64>,
    w: usize,
    h: usize,
}

impl SplineSurface {
    /// The spline through a plane of `w` by `h` samples.
    pub fn new(plane: &[f32], w: usize, h: usize) -> SplineSurface {
        SplineSurface { coeff: spline_coefficients(plane, w, h), w, h }
    }

    /// The value at a fractional coordinate, `fill` outside the plane.
    pub fn sample(&self, x: f64, y: f64, fill: f32) -> f32 {
        if !x.is_finite() || !y.is_finite() {
            return fill;
        }
        if x < 0.0 || y < 0.0 || x > (self.w as f64) - 1.0 || y > (self.h as f64) - 1.0 {
            return fill;
        }
        let (x0, y0) = (x.floor() as i64, y.floor() as i64);
        let mut sum = 0.0f64;
        for j in y0 - 1..=y0 + 2 {
            let wy = b3(y - j as f64);
            if wy == 0.0 {
                continue;
            }
            let jj = mirrored(j, self.h);
            for i in x0 - 1..=x0 + 2 {
                let wx = b3(x - i as f64);
                if wx == 0.0 {
                    continue;
                }
                sum += self.coeff[jj * self.w + mirrored(i, self.w)] * wy * wx;
            }
        }
        sum as f32
    }
}

/// `v` within the values of the 4x4 samples of the plane around a fractional coordinate: a spline
/// swings below the sky beside a star of one or two pixels, and would leave a black ring.
fn within_samples(plane: &[f32], w: usize, h: usize, x: f64, y: f64, v: f32) -> f32 {
    let (x0, y0) = (x.floor() as i64, y.floor() as i64);
    let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
    for j in y0 - 1..=y0 + 2 {
        let row = mirrored(j, h) * w;
        for i in x0 - 1..=x0 + 2 {
            let p = plane[row + mirrored(i, w)];
            low = low.min(p);
            high = high.max(p);
        }
    }
    if low <= high { v.clamp(low, high) } else { v }
}

/// The value of a plane at a fractional coordinate with the nearest sample.
pub fn sample_nearest(plane: &[f32], w: usize, h: usize, x: f64, y: f64, fill: f32) -> f32 {
    if x < 0.0 || y < 0.0 || x > (w as f64) - 1.0 || y > (h as f64) - 1.0 {
        return fill;
    }
    let ix = (x + 0.5).floor() as usize;
    let iy = (y + 0.5).floor() as usize;
    plane[iy.min(h - 1) * w + ix.min(w - 1)]
}

/// The value of a plane at a fractional coordinate with the bilinear blend of its four
/// surrounding samples.
pub fn sample_bilinear(plane: &[f32], w: usize, h: usize, x: f64, y: f64, fill: f32) -> f32 {
    if x < 0.0 || y < 0.0 || x > (w as f64) - 1.0 || y > (h as f64) - 1.0 {
        return fill;
    }
    let x0 = x.floor();
    let y0 = y.floor();
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as usize, y0 as usize);
    let ix1 = (ix + 1).min(w - 1);
    let iy1 = (iy + 1).min(h - 1);
    let p = |yy: usize, xx: usize| f64::from(plane[yy * w + xx]);
    let top = p(iy, ix) * (1.0 - fx) + p(iy, ix1) * fx;
    let bottom = p(iy1, ix) * (1.0 - fx) + p(iy1, ix1) * fx;
    (top * (1.0 - fy) + bottom * fy) as f32
}

/// The planes unwarped, one after the other: every output sample takes the source value the linear
/// solution points at, the canvas being the one of the geometry. The place in the source is worked
/// out once for all the planes.
pub fn unwarp_planes(
    planes: &[&[f32]],
    w: usize,
    h: usize,
    wcs: &Wcs,
    geometry: &UnwarpGeometry,
    order: UnwarpOrder,
    fill: f32,
) -> Option<Vec<f32>> {
    let linear = linear_wcs(wcs);
    let mut shifted = linear;
    shifted.crpix = [wcs.crpix[0] - geometry.x0 as f64, wcs.crpix[1] - geometry.y0 as f64];
    let splines: Vec<SplineSurface> =
        if order == UnwarpOrder::Bicubic { planes.iter().map(|p| SplineSurface::new(p, w, h)).collect() } else { Vec::new() };
    let (out_w, out_h) = (geometry.out_w, geometry.out_h);
    // A row of every plane, one after the other.
    let eval_row = |oy: usize| -> Option<Vec<f32>> {
        crate::parx::simd(|| {
            let mut row = vec![fill; out_w * planes.len()];
            for ox in 0..out_w {
                let world = shifted.pixel_to_world([ox as f64 + 1.0, oy as f64 + 1.0])?;
                let src = world_to_pixel(wcs, world[0], world[1])?;
                for (c, plane) in planes.iter().enumerate() {
                    row[c * out_w + ox] = match order {
                        UnwarpOrder::Nearest => sample_nearest(plane, w, h, src[0], src[1], fill),
                        UnwarpOrder::Bilinear => sample_bilinear(plane, w, h, src[0], src[1], fill),
                        UnwarpOrder::Bicubic => {
                            let (x, y) = (src[0], src[1]);
                            let inside = (0.0..=(w as f64) - 1.0).contains(&x) && (0.0..=(h as f64) - 1.0).contains(&y);
                            if inside { within_samples(plane, w, h, x, y, splines[c].sample(x, y, fill)) } else { fill }
                        }
                    };
                }
            }
            Some(row)
        })
    };
    let rows: Vec<Vec<f32>> = if out_w * out_h < crate::parx::MIN_LEN {
        (0..out_h).map(eval_row).collect::<Option<Vec<_>>>()?
    } else {
        use rayon::prelude::*;
        (0..out_h).into_par_iter().map(eval_row).collect::<Option<Vec<_>>>()?
    };
    let mut out = vec![0.0f32; out_w * out_h * planes.len()];
    crate::parx::chunks_mut_enum(&mut out[..], out_w.max(1), |i, row| {
        row.copy_from_slice(&rows[i % out_h][i / out_h * out_w..][..out_w]);
    });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::wcs::SipTerm;
    use astrot_core::{CardValue, Metadata};

    fn wcs_with_sip() -> Wcs {
        let mut wcs = Wcs {
            crval: [10.0, 41.0],
            crpix: [16.0, 16.0],
            cd: [-7.0e-5, 0.0, 0.0, 7.0e-5],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        };
        wcs.sip_a = vec![SipTerm { i: 2, j: 0, c: 2.0e-4 }, SipTerm { i: 0, j: 2, c: 1.0e-4 }];
        wcs.sip_b = vec![SipTerm { i: 1, j: 1, c: -1.5e-4 }];
        wcs
    }

    #[test]
    fn the_plane_through_its_own_samples_is_the_plane() {
        let (w, h) = (9, 7);
        let plane: Vec<f32> = (0..w * h).map(|i| ((i * 13) % 17) as f32 / 17.0).collect();
        let spline = SplineSurface::new(&plane, w, h);
        for y in 0..h {
            for x in 0..w {
                let v = spline.sample(x as f64, y as f64, -1.0);
                assert!((v - plane[y * w + x]).abs() < 2e-6, "{x},{y}: {v} vs {}", plane[y * w + x]);
            }
        }
        assert_eq!(spline.sample(-0.5, 3.0, -1.0), -1.0);
        assert_eq!(spline.sample(3.0, (h as f64) + 0.5, -1.0), -1.0);
    }

    #[test]
    fn the_spline_gives_the_values_the_reference_gives() {
        // Five samples of the same plane the comparison suite uses, read with the reference
        // library (order 3, constant boundary, fill -1).
        let plane: Vec<f32> = (0..32 * 32).map(|i| ((i * 7) % 23) as f32 / 23.0).collect();
        let spline = SplineSurface::new(&plane, 32, 32);
        for (x, y, want) in [
            (3.7f64, 2.3f64, 0.559_047_2f32),
            (20.25, 10.5, 0.320_649_24),
            (31.0, 30.0, 0.608_695_6),
            (0.0, 0.0, 0.0),
            (4.5, 15.125, 0.389_868_83),
        ] {
            let got = spline.sample(x, y, -1.0);
            assert!((got - want).abs() < 2e-6, "{x},{y}: {got} vs {want}");
        }
        // Outside the samples of the plane the fill is returned.
        assert_eq!(spline.sample(-0.5, 3.0, -1.0), -1.0);
        assert_eq!(spline.sample(31.5, 3.0, -1.0), -1.0);
    }

    #[test]
    fn a_sharp_star_gets_no_black_ring() {
        let mut plane = vec![0.01f32; 64 * 64];
        for (x, y) in [(20, 20), (41, 33), (50, 12)] {
            plane[y * 64 + x] = 0.9;
        }
        let wcs = wcs_with_sip();
        let geometry = compute_geometry(&wcs, 64, 64, true).expect("the geometry");
        let out = unwarp_planes(&[&plane], 64, 64, &wcs, &geometry, UnwarpOrder::Bicubic, 0.5).expect("the image");
        assert!(out.iter().all(|v| (0.01..=0.9).contains(v)), "{:?}", out.iter().copied().fold(f32::INFINITY, f32::min));
        assert!(out.iter().any(|v| *v > 0.3));
    }

    #[test]
    fn the_geometry_grows_by_the_shift_of_the_border() {
        let wcs = wcs_with_sip();
        let geometry = compute_geometry(&wcs, 64, 64, true).expect("the geometry");
        assert!(geometry.growth >= 1.0);
        assert!(geometry.max_shift > 0.0);
        assert!(geometry.med_shift <= geometry.max_shift);
        // Without expanding, the canvas is the frame itself.
        let same = compute_geometry(&wcs, 64, 64, false).expect("the geometry");
        assert_eq!((same.out_w, same.out_h), (64, 64));
        assert_eq!((same.x0, same.y0), (0, 0));
    }

    #[test]
    fn the_inverse_of_the_distortion_round_trips() {
        let wcs = wcs_with_sip();
        for p in [[0.0, 0.0], [12.5, 40.25], [63.0, 63.0]] {
            let world = pixel_to_world(&wcs, p[0], p[1]).expect("the sky position");
            let back = world_to_pixel(&wcs, world[0], world[1]).expect("the pixel");
            assert!((back[0] - p[0]).abs() < 1e-4, "{p:?} -> {back:?}");
            assert!((back[1] - p[1]).abs() < 1e-4, "{p:?} -> {back:?}");
        }
    }

    #[test]
    fn the_unwarped_border_moves_by_the_distortion() {
        let wcs = wcs_with_sip();
        let geometry = compute_geometry(&wcs, 64, 64, true).expect("the geometry");
        let plane: Vec<f32> = (0..64 * 64).map(|i| (i % 64) as f32 / 64.0).collect();
        let out = unwarp_planes(&[&plane], 64, 64, &wcs, &geometry, UnwarpOrder::Bicubic, 0.0).expect("the plane");
        assert_eq!(out.len(), geometry.out_w * geometry.out_h);
        // The canvas grew, so it has samples the source did not have: they take the fill.
        assert!(out.contains(&0.0));
    }

    #[test]
    fn a_frame_without_distortion_keeps_its_pixels() {
        let mut wcs = wcs_with_sip();
        wcs.sip_a.clear();
        wcs.sip_b.clear();
        let plane: Vec<f32> = (0..32 * 32).map(|i| ((i * 7) % 23) as f32 / 23.0).collect();
        let geometry = compute_geometry(&wcs, 32, 32, false).expect("the geometry");
        let out = unwarp_planes(&[&plane], 32, 32, &wcs, &geometry, UnwarpOrder::Bicubic, -1.0).expect("the plane");
        // The border samples can fall a rounding error outside the source and take the fill,
        // exactly as the reference does; the inside of the frame keeps its own samples.
        for y in 1..31 {
            for x in 1..31 {
                let i = y * 32 + x;
                assert!((out[i] - plane[i]).abs() < 2e-5, "{x},{y}: {} vs {}", out[i], plane[i]);
            }
        }
    }

    #[test]
    fn the_metadata_of_a_distorted_frame_reads_back() {
        let mut meta = Metadata::default();
        meta.set("CRVAL1", CardValue::Real(10.0), "");
        meta.set("CRVAL2", CardValue::Real(41.0), "");
        meta.set("CRPIX1", CardValue::Real(16.0), "");
        meta.set("CRPIX2", CardValue::Real(16.0), "");
        meta.set("CD1_1", CardValue::Real(-7e-5), "");
        meta.set("CD1_2", CardValue::Real(0.0), "");
        meta.set("CD2_1", CardValue::Real(0.0), "");
        meta.set("CD2_2", CardValue::Real(7e-5), "");
        meta.set("A_ORDER", CardValue::Int(2), "");
        meta.set("A_2_0", CardValue::Real(2e-4), "");
        let wcs = Wcs::from_meta(&meta).expect("the solution");
        assert!(wcs.has_distortion());
        assert_eq!(wcs.a_order(), 2);
    }
}
