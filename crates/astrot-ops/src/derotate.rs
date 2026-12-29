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
// The resampling is the bicubic interpolation of OpenCV (`cv::remap` with
// `INTER_CUBIC` and `BORDER_CONSTANT`).
// -----------------------------------------------------------------------------

use astrot_cv::warp::{Border, Interpolation, remap};

/// The geometry of one derotation, angles in radians.
#[derive(Debug, Clone, Copy)]
pub struct DerotateParams {
    /// Centre of the disc along `x`, in pixels.
    pub cx: f32,
    /// Centre of the disc along `y`, in pixels.
    pub cy: f32,
    /// Radius of the disc, in pixels.
    pub r: f32,
    /// How far the body turned between the two frames, in radians (a Python float: it meets the
    /// float32 grids rounded to single precision).
    pub dlon: f64,
    /// Position angle of the spin axis in the image, in radians; its cosine and sine are taken
    /// in double, as `float(np.cos(angle))`, and rounded where they meet the grids.
    pub pole: f64,
    /// Sub-observer latitude, in radians, positive when the north pole leans towards the viewer.
    pub sublat: f64,
    /// What the pixels outside the disc, and the points that turned away, become.
    pub border: f32,
}

impl Default for DerotateParams {
    fn default() -> Self {
        Self { cx: 0.0, cy: 0.0, r: 1.0, dlon: 0.0, pole: 0.0, sublat: 0.0, border: 0.0 }
    }
}

/// The longitude and latitude of every pixel of the frame on the body, and whether the pixel
/// lies on the disc at all. The latitude of a pixel off the disc is zero, as in the reference.
pub fn lonlat_grids(width: usize, height: usize, p: &DerotateParams) -> (Vec<f32>, Vec<f32>, Vec<bool>) {
    let n = width * height;
    let (mut lon, mut lat, mut vis) = (vec![0.0f32; n], vec![0.0f32; n], vec![false; n]);
    let (ca, sa) = (p.pole.cos() as f32, p.pole.sin() as f32);
    let (cphi, sphi) = (p.sublat.cos() as f32, p.sublat.sin() as f32);
    crate::parx::chunks_mut_enum3(&mut lon, &mut lat, &mut vis, width, |y, lon_row, lat_row, vis_row| {
        let dy = (y as f32 - p.cy) / p.r;
        let sa_dy = sa * dy;
        let ca_dy = ca * dy;
        for x in 0..width {
            let dx = (x as f32 - p.cx) / p.r;
            let dxp = ca * dx - sa_dy;
            let dyp = sa * dx + ca_dy;
            let rr2 = dxp * dxp + dyp * dyp;
            if rr2 > 1.0 {
                continue;
            }
            vis_row[x] = true;
            let z0 = (1.0 - rr2).max(0.0).sqrt();
            // Undo the tilt of the viewer: the camera frame turned by `-phi` becomes the body
            // frame turned by `+phi` about `x`.
            let x1 = dxp;
            let y1 = cphi * dyp + sphi * z0;
            let z1 = -sphi * dyp + cphi * z0;
            lon_row[x] = x1.atan2(z1);
            lat_row[x] = y1.clamp(-1.0, 1.0).asin();
        }
    });
    (lon, lat, vis)
}

/// The sampling maps of one derotation, without applying them.
///
/// Returns `(map_x, map_y, valid, mu)` on the grid of the frame: for every pixel, the source
/// coordinates the resampler has to read (`map_x`, `map_y`), whether the body shows that point
/// after the turn (`valid`), and the Lambert weight of the sample `mu = cos(angle between the
/// surface normal and the line of sight)`, zero off the disc. A stacking stage that derotates
/// every frame needs exactly this: the map and the weight of the limb, frame by frame.
pub fn derotate_maps(width: usize, height: usize, p: &DerotateParams) -> (Vec<f32>, Vec<f32>, Vec<bool>, Vec<f32>) {
    let n = width * height;
    let (lon, lat, vis) = lonlat_grids(width, height, p);
    let (ca, sa) = (p.pole.cos() as f32, p.pole.sin() as f32);
    let (cphi, sphi) = (p.sublat.cos() as f32, p.sublat.sin() as f32);
    let dlon = p.dlon as f32;
    // `np.cos` and `np.sin` of the float32 grids are NumPy's own vector routines.
    let (cos, sin) = (|v: f32| astrot_cv::npmath::sincos_f32(v, true), |v: f32| astrot_cv::npmath::sincos_f32(v, false));
    // Limb weight: the cosine of the angle between the surface normal of the sphere and the
    // line of sight, which for an orthographic projection is `sqrt(1 - rho^2 / R^2)`.
    let mut mu = vec![0.0f32; n];
    crate::parx::chunks_mut_enum(&mut (mu)[..], width, |y, row_out| {
        if y >= height {
            return;
        }
        for x in 0..width {
            let dx = (x as f32 - p.cx) / p.r;
            let dy = (y as f32 - p.cy) / p.r;
            let rr2 = dx * dx + dy * dy;
            if vis[y * width + x] {
                row_out[x] = (1.0 - rr2).max(0.0).sqrt();
            }
        }
    });
    let mut map_x = vec![0.0f32; n];
    let mut map_y = vec![0.0f32; n];
    let mut valid = vec![false; n];
    crate::parx::each_mut_enum3(&mut map_x[..n], &mut map_y[..n], &mut valid[..n], |i, map_x_at, map_y_at, valid_at| {
        if !vis[i] {
            return;
        }
        let lon2 = lon[i] + dlon;
        let clat = cos(lat[i]);
        let xb = clat * sin(lon2);
        let yb = sin(lat[i]);
        let zb = clat * cos(lon2);
        // The body frame turns back to the camera frame about `x` by `-phi`.
        let xc = xb;
        let yc = cphi * yb - sphi * zb;
        let zc = sphi * yb + cphi * zb;
        let x = ca * xc + sa * yc;
        let y = -sa * xc + ca * yc;
        (*map_x_at) = x * p.r + p.cx;
        (*map_y_at) = y * p.r + p.cy;
        (*valid_at) = zc >= 0.0;
    });
    (map_x, map_y, valid, mu)
}

/// The derotated planes, each of the same size as its source, sampled with the bicubic kernel of the
/// reference through the same maps.
pub fn derotate_lonshift(planes: &[&[f32]], width: usize, height: usize, p: &DerotateParams) -> Vec<Vec<f32>> {
    let n = width * height;
    let (map_x, map_y, valid, _mu) = derotate_maps(width, height, p);
    let border = Border::Constant(f64::from(p.border));
    let derotated = |src: &&[f32]| {
        let mut out = vec![0.0f32; n];
        remap(src, width, height, 1, &mut out, width, height, &map_x, &map_y, Interpolation::Cubic, border);
        crate::parx::each_mut_zip(&mut out[..], &valid[..], |v, valid| {
            if !valid {
                *v = p.border;
            }
        });
        out
    };
    planes.iter().map(derotated).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_turn_comes_back() {
        // A shift of nothing and no tilt is the identity over the disc.
        let (w, h) = (41, 41);
        let p = DerotateParams { cx: 20.0, cy: 20.0, r: 20.0, ..DerotateParams::default() };
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 37) % 101) as f32 / 100.0).collect();
        let out = derotate_lonshift(&[&src], w, h, &p).remove(0);
        for y in 0..h {
            for x in 0..w {
                let dx = (x as f32 - p.cx) / p.r;
                let dy = (y as f32 - p.cy) / p.r;
                let i = y * w + x;
                if dx * dx + dy * dy <= 0.9 {
                    assert!((out[i] - src[i]).abs() < 1e-5, "{x},{y}: {} vs {}", out[i], src[i]);
                }
            }
        }
    }

    #[test]
    fn the_border_is_written_outside_the_disc() {
        let (w, h) = (31, 31);
        let p = DerotateParams { cx: 15.0, cy: 15.0, r: 10.0, border: 0.25, ..DerotateParams::default() };
        let src = vec![0.5f32; w * h];
        let out = derotate_lonshift(&[&src], w, h, &p).remove(0);
        assert_eq!(out[0], 0.25);
        assert!((out[15 * w + 15] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_maps_are_the_identity_without_a_turn_and_the_weight_follows_the_limb() {
        let (w, h) = (31, 31);
        let p = DerotateParams { cx: 15.0, cy: 15.0, r: 14.0, ..DerotateParams::default() };
        let (mx, my, valid, mu) = derotate_maps(w, h, &p);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if valid[i] {
                    assert!((mx[i] - x as f32).abs() < 1e-4, "{x},{y}: {}", mx[i]);
                    assert!((my[i] - y as f32).abs() < 1e-4, "{x},{y}: {}", my[i]);
                }
            }
        }
        // Centre: the normal points at the observer, weight one. Rim: the weight falls to zero,
        // and off the disc it is exactly zero.
        assert!((mu[15 * w + 15] - 1.0).abs() < 1e-3, "{}", mu[15 * w + 15]);
        assert!(mu[15 * w + 28] < 0.5, "{}", mu[15 * w + 28]);
        assert_eq!(mu[0], 0.0);
        assert_eq!(mu[w * h - 1], 0.0);
        assert!(!valid[0]);
    }

    #[test]
    fn a_turn_of_minus_the_same_longitude_brings_a_feature_back() {
        // A single feature away from the meridian: turned by `d` and turned back by `-d` it
        // lands again where it started, within the interpolation error of two resamplings.
        let (w, h) = (81, 81);
        let mut base = vec![0.0f32; w * h];
        base[40 * w + 55] = 1.0;
        let centroid = |img: &[f32]| {
            let (mut sx, mut sy, mut sw) = (0.0f64, 0.0f64, 0.0f64);
            for y in 0..h {
                for x in 0..w {
                    let v = f64::from(img[y * w + x]);
                    if v > 0.05 {
                        sx += v * x as f64;
                        sy += v * y as f64;
                        sw += v;
                    }
                }
            }
            (sx / sw, sy / sw)
        };
        let p = |dlon: f64| DerotateParams { cx: 40.0, cy: 40.0, r: 39.0, dlon, ..DerotateParams::default() };
        let turned = derotate_lonshift(&[&base], w, h, &p(0.25)).remove(0);
        let back = derotate_lonshift(&[&turned], w, h, &p(-0.25)).remove(0);
        let (x0, y0) = centroid(&base);
        let (x1, y1) = centroid(&back);
        assert!((x1 - x0).abs() < 1.5 && (y1 - y0).abs() < 1.5, "came back at {x1},{y1} instead of {x0},{y0}");
        // And the turn really moved it: the intermediate frame is not the original.
        let (xt, _yt) = centroid(&turned);
        assert!((xt - x0).abs() > 2.0, "the turn did nothing: {xt} vs {x0}");
    }

    #[test]
    fn a_shift_turns_the_disc() {
        // A single bright point at the centre stays put when the body turns, while a point away
        // from the meridian moves: the longitude shift rotates the disc about its axis.
        let (w, h) = (61, 61);
        let mut src = vec![0.0f32; w * h];
        src[30 * w + 40] = 1.0;
        let p = DerotateParams { cx: 30.0, cy: 30.0, r: 30.0, dlon: 0.35, ..DerotateParams::default() };
        let out = derotate_lonshift(&[&src], w, h, &p).remove(0);
        let moved: Vec<usize> = (0..w * h).filter(|i| out[*i] > 0.3).collect();
        assert!(!moved.is_empty());
        assert!(!moved.contains(&(30 * w + 40)), "the point did not move");
    }
}
