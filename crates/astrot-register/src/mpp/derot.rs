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
// This file is original work of AstroT, written in 2026. The geometry of the
// body is the one the derotation of the processing engine already implements
// (`astrot_ops::derotate`, itself a reimplementation of the documented behaviour
// of the engine), reused here instead of written twice.
// -----------------------------------------------------------------------------

//! Derotation of a planetary or lunar disc inside the stacking stage.
//!
//! The warp stacking engine builds, for every output pixel, the source coordinate it has to
//! read: `map = base + offset - displacement`. The `base` map is the provider this module
//! builds, so a frame taken when the body had turned by an angle `theta` is sampled at the
//! longitude `lon - theta` and lands on the reference orientation before it is accumulated.
//! Together with the map the provider gives the limb weight `mu`: the cosine between the
//! surface normal and the line of sight, zero off the disc, which the engine floors at 0.2 and
//! uses as the weight of the sample. A pixel of the limb seen at a grazing angle therefore
//! contributes less than one at the centre of the disc, which is what the physics asks for.

use astrot_ops::derotate::{DerotateParams, derotate_maps};

/// The weight of a sample off the disc: the one the engine gives to the limb.
const OFF_DISC_WEIGHT: f32 = 0.2;

/// The disc of the planet on the mean frame, in its pixels: `(cx, cy, r)`, or `None` when no disc
/// stands on a darker sky. The radius is the equatorial one: the larger half extent of the bright
/// area, or for an area much longer than tall (a ringed planet) the smaller one brought from the
/// flattened poles to the equator.
pub fn find_disc(frame: &[f32], w: usize, h: usize) -> Option<(f64, f64, f64)> {
    if w < 16 || h < 16 || frame.len() < w * h {
        return None;
    }
    let mut rim: Vec<f32> =
        (0..w).flat_map(|x| [frame[x], frame[(h - 1) * w + x]]).chain((0..h).flat_map(|y| [frame[y * w], frame[y * w + w - 1]])).collect();
    rim.sort_by(f32::total_cmp);
    let sky = rim[rim.len() / 2];
    let mut all = frame[..w * h].to_vec();
    all.sort_by(f32::total_cmp);
    let top = all[(w * h - 1) * 995 / 1000];
    if top <= sky {
        return None;
    }
    let level = sky + 0.25 * (top - sky);
    let (mut cols, mut rows) = (vec![0usize; w], vec![0usize; h]);
    for (i, &v) in frame[..w * h].iter().enumerate() {
        if v > level {
            cols[i % w] += 1;
            rows[i / w] += 1;
        }
    }
    // The run around the fullest line: a moon beside the planet is another run.
    let extent = |counts: &[usize]| -> Option<(f64, f64)> {
        let peak = (0..counts.len()).max_by_key(|&k| counts[k])?;
        let mut lo = peak;
        while lo > 0 && counts[lo - 1] > 0 {
            lo -= 1;
        }
        let mut hi = peak;
        while hi + 1 < counts.len() && counts[hi + 1] > 0 {
            hi += 1;
        }
        // A disc cut by the frame has no centre here.
        (counts[peak] >= 8 && lo > 0 && hi + 1 < counts.len()).then_some(((lo + hi) as f64 / 2.0, (hi - lo + 1) as f64 / 2.0))
    };
    let ((cx, rx), (cy, ry)) = (extent(&cols)?, extent(&rows)?);
    let (small, large) = (rx.min(ry), rx.max(ry));
    let r = if small < 0.85 * large { small / 0.9 } else { large };
    Some((cx, cy, r))
}

/// Geometry and motion of one disc, angles in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiscDerot {
    /// Centre of the disc, in the pixels of the frame the engine stacks.
    pub cx: f32,
    pub cy: f32,
    /// Radius of the disc in the same pixels.
    pub r: f32,
    /// Position angle of the spin axis.
    pub pole: f32,
    /// Sub-observer latitude, positive when the north pole leans towards the viewer.
    pub sublat: f32,
    /// Longitude the frames show from one frame to the next.
    pub step_rad: f32,
}

impl DiscDerot {
    /// Build the geometry from the units of the command line (degrees).
    pub fn from_degrees(cx: f32, cy: f32, r: f32, pole_deg: f64, sublat_deg: f64, step_deg: f64) -> Self {
        Self {
            cx,
            cy,
            r,
            pole: pole_deg.to_radians() as f32,
            sublat: sublat_deg.to_radians() as f32,
            step_rad: step_deg.to_radians() as f32,
        }
    }

    /// The map provider of the stacking engine.
    ///
    /// Frame `f` turned by `f * step` from the reference, so it is sampled at `-f * step`: the
    /// sign is the one that puts a feature back where it was in the first frame (see the round
    /// trip case of `astrot_ops::derotate`).
    pub fn provider(self) -> impl Fn(usize, usize, usize, &mut [f32], &mut [f32], &mut [f32]) -> bool + Sync {
        move |frame: usize, dim_y: usize, dim_x: usize, dmx: &mut [f32], dmy: &mut [f32], dmu: &mut [f32]| {
            if self.r <= 0.5
                || dim_x == 0
                || dim_y == 0
                || dmx.len() < dim_x * dim_y
                || dmy.len() < dim_x * dim_y
                || dmu.len() < dim_x * dim_y
            {
                return false;
            }
            let p = DerotateParams {
                cx: self.cx,
                cy: self.cy,
                r: self.r,
                dlon: f64::from(-(frame as f32) * self.step_rad),
                pole: f64::from(self.pole),
                sublat: f64::from(self.sublat),
                border: 0.0,
            };
            let (mx, my, valid, mu) = derotate_maps(dim_x, dim_y, &p);
            crate::parx::each_mut_enum3(
                &mut dmx[..dim_x * dim_y],
                &mut dmy[..dim_x * dim_y],
                &mut dmu[..dim_x * dim_y],
                |i, dmx_at, dmy_at, dmu_at| {
                    (*dmx_at) = mx[i];
                    (*dmy_at) = my[i];
                    (*dmu_at) = if valid[i] {
                        mu[i]
                    } else if mu[i] > 0.0 {
                        // A point that turned behind the limb has no sample at all.
                        0.0
                    } else {
                        // Off the disc nothing turns: the glow of the limb and the moons stay.
                        (*dmx_at) = (i % dim_x) as f32;
                        (*dmy_at) = (i / dim_x) as f32;
                        OFF_DISC_WEIGHT
                    };
                },
            );
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_frame_is_the_identity_with_the_limb_weight() {
        let d = DiscDerot::from_degrees(10.0, 10.0, 9.0, 0.0, 0.0, 0.5);
        let p = d.provider();
        let (w, h) = (21usize, 21usize);
        let (mut mx, mut my, mut mu) = (vec![0f32; w * h], vec![0f32; w * h], vec![0f32; w * h]);
        assert!(p(0, h, w, &mut mx, &mut my, &mut mu));
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                assert!((mx[i] - x as f32).abs() < 1e-4, "{x},{y}: {}", mx[i]);
                assert!((my[i] - y as f32).abs() < 1e-4, "{x},{y}: {}", my[i]);
            }
        }
        assert!(mu[10 * w + 10] > 0.95, "{}", mu[10 * w + 10]);
        assert_eq!(mu[0], OFF_DISC_WEIGHT, "off the disc the sample stays where it is");
    }

    #[test]
    fn a_later_frame_is_sampled_at_the_longitude_it_had_turned_past() {
        let d = DiscDerot::from_degrees(20.0, 20.0, 19.0, 0.0, 0.0, 1.0);
        let p = d.provider();
        let (w, h) = (41usize, 41usize);
        let (mut mx, mut my, mut mu) = (vec![0f32; w * h], vec![0f32; w * h], vec![0f32; w * h]);
        assert!(p(1, h, w, &mut mx, &mut my, &mut mu));
        // The centre does not move: the axis of rotation goes through it.
        let c = 20 * w + 20;
        assert!((mx[c] - 20.0).abs() < 0.6 && (my[c] - 20.0).abs() < 0.6, "{} {}", mx[c], my[c]);
        // A point on the equator does: one degree of longitude at the limb is a pixel or more.
        let i = 20 * w + 38;
        assert!((mx[i] - 38.0).abs() > 0.05 || (my[i] - 20.0).abs() > 0.05, "the disc did not turn");
    }

    #[test]
    fn the_maps_are_the_ones_of_the_processing_derotation() {
        let d = DiscDerot::from_degrees(15.0, 15.0, 14.0, 12.0, -3.0, 0.4);
        let p = d.provider();
        let (w, h) = (31usize, 31usize);
        let (mut mx, mut my, mut mu) = (vec![0f32; w * h], vec![0f32; w * h], vec![0f32; w * h]);
        assert!(p(2, h, w, &mut mx, &mut my, &mut mu));
        let q = DerotateParams {
            cx: 15.0,
            cy: 15.0,
            r: 14.0,
            dlon: f64::from(-2.0 * (0.4f64).to_radians() as f32),
            pole: f64::from(12.0f64.to_radians() as f32),
            sublat: f64::from((-3.0f64).to_radians() as f32),
            border: 0.0,
        };
        let (rx, ry, valid, rmu) = derotate_maps(w, h, &q);
        for i in 0..w * h {
            if !valid[i] && rmu[i] == 0.0 {
                assert_eq!((mx[i], my[i], mu[i]), ((i % w) as f32, (i / w) as f32, OFF_DISC_WEIGHT));
                continue;
            }
            assert_eq!(mx[i], rx[i]);
            assert_eq!(my[i], ry[i]);
            assert_eq!(mu[i], if valid[i] { rmu[i] } else { 0.0 });
        }
    }

    #[test]
    fn the_disc_is_found_where_the_planet_is() {
        let (w, h) = (200usize, 140usize);
        let draw = |cx: f64, cy: f64, rx: f64, ry: f64, ring: bool| -> Vec<f32> {
            (0..w * h)
                .map(|i| {
                    let (x, y) = ((i % w) as f64, (i / w) as f64);
                    let disc = ((x - cx) / rx).hypot((y - cy) / ry) <= 1.0;
                    let ring = ring && (x - cx).abs() <= 2.2 * rx && (y - cy).abs() <= 4.0;
                    let moon = (x - 12.0).hypot(y - 20.0) <= 2.0;
                    if disc || ring || moon { 20_000.0 } else { 300.0 }
                })
                .collect()
        };
        let (cx, cy, r) = find_disc(&draw(90.0, 62.0, 47.0, 44.0, false), w, h).expect("a planet");
        assert!((cx - 90.0).abs() < 1.0 && (cy - 62.0).abs() < 1.0 && (r - 47.0).abs() < 1.0, "{cx} {cy} {r}");
        let (cx, cy, r) = find_disc(&draw(100.0, 70.0, 30.0, 27.0, true), w, h).expect("a ringed planet");
        assert!((cx - 100.0).abs() < 1.0 && (cy - 70.0).abs() < 1.0 && (r - 30.0).abs() < 1.5, "{cx} {cy} {r}");
        assert!(find_disc(&draw(10.0, 62.0, 47.0, 44.0, false), w, h).is_none(), "a disc cut by the frame");
        assert!(find_disc(&vec![500.0; w * h], w, h).is_none(), "no planet");
    }

    #[test]
    fn a_disc_without_radius_has_no_map() {
        let d = DiscDerot::from_degrees(10.0, 10.0, 0.0, 0.0, 0.0, 1.0);
        let p = d.provider();
        let (mut mx, mut my, mut mu) = (vec![0f32; 4], vec![0f32; 4], vec![0f32; 4]);
        assert!(!p(0, 2, 2, &mut mx, &mut my, &mut mu));
    }
}
