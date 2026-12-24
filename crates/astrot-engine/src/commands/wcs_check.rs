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

//! Whether the plate solution of an image fits its stars. The colour calibrations look the stars
//! up by their place in the sky: with a wrong solution some detections still fall on a catalogue
//! star by chance, and the calibration runs on those without an error.
//!
//! The detections with a catalogue star beside them are counted, then counted again with every
//! detection moved well away in eight directions: the moved counts are coincidences at the
//! density of the field, whatever the depth of the catalogue. A right solution beats them many
//! times over.

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Image, Result};

use crate::Engine;

/// The start of the error of a solution that does not fit, which the interface recognises.
pub const WCS_MISMATCH: &str = "The plate solution does not fit the stars of the image";

/// How near a detection has to be to a catalogue star, in arcseconds and at least in pixels.
const RADIUS_ARCSEC: f64 = 3.0;
const RADIUS_PIXELS: f64 = 2.0;
/// How far the detections are moved to count the coincidences, in arcseconds and at least in radii.
const OFFSET_ARCSEC: f64 = 60.0;
const OFFSET_RADII: f64 = 10.0;
/// Fewer catalogue stars or detections than these say nothing.
const MIN_CATALOGUE: usize = 15;
const MIN_DETECTIONS: usize = 10;
/// As many matches by chance more often than this: the solution is wrong.
const CHANCE: f64 = 0.01;
/// The brightest detections that are compared.
const MAX_DETECTIONS: usize = 1000;
/// The detections of the whole frame when the catalogue covers a small part of it.
const WIDE_DETECTIONS: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Good,
    Bad,
    /// Too few stars to tell.
    Unknown,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Check {
    pub verdict: Verdict,
    /// Detections with a catalogue star beside them.
    pub matched: usize,
    /// The same count when it is only chance.
    pub chance: f64,
    pub detections: usize,
}

/// The circle of the sky the catalogue stars cover.
struct Cone {
    axis: [f64; 3],
    cos_reach: f64,
}

impl Cone {
    fn direction(ra: f64, dec: f64) -> [f64; 3] {
        let ((sa, ca), (sd, cd)) = (ra.to_radians().sin_cos(), dec.to_radians().sin_cos());
        [cd * ca, cd * sa, sd]
    }

    fn around(stars: &[(f64, f64)]) -> Self {
        let sum = stars.iter().map(|(ra, dec)| Self::direction(*ra, *dec)).fold([0.0; 3], |a, d| [a[0] + d[0], a[1] + d[1], a[2] + d[2]]);
        let norm = sum.iter().map(|v| v * v).sum::<f64>().sqrt();
        let mut cone = Self { axis: sum.map(|v| v / norm.max(f64::MIN_POSITIVE)), cos_reach: -1.0 };
        cone.cos_reach = stars.iter().map(|(ra, dec)| cone.cosine(*ra, *dec)).fold(1.0, f64::min);
        cone
    }

    fn cosine(&self, ra: f64, dec: f64) -> f64 {
        self.axis.iter().zip(Self::direction(ra, dec)).map(|(a, d)| a * d).sum()
    }

    fn holds(&self, ra: f64, dec: f64) -> bool {
        self.cosine(ra, dec) >= self.cos_reach
    }
}

/// Points in cells as wide as the search radius.
struct Grid {
    cell: f64,
    cells: std::collections::HashMap<(i64, i64), Vec<[f64; 2]>>,
}

impl Grid {
    fn new(points: &[[f64; 2]], radius: f64) -> Self {
        let mut cells: std::collections::HashMap<(i64, i64), Vec<[f64; 2]>> = std::collections::HashMap::new();
        for p in points {
            cells.entry(((p[0] / radius).floor() as i64, (p[1] / radius).floor() as i64)).or_default().push(*p);
        }
        Self { cell: radius, cells }
    }

    fn near(&self, x: f64, y: f64) -> bool {
        let (cx, cy) = ((x / self.cell).floor() as i64, (y / self.cell).floor() as i64);
        (cx - 1..=cx + 1).any(|i| {
            (cy - 1..=cy + 1).any(|j| self.cells.get(&(i, j)).is_some_and(|c| c.iter().any(|p| (p[0] - x).hypot(p[1] - y) <= self.cell)))
        })
    }
}

/// The probability of `matched` coincidences or more when `mean` are expected (Poisson).
fn at_least(matched: usize, mean: f64) -> f64 {
    if matched == 0 {
        return 1.0;
    }
    if mean <= 0.0 {
        return 0.0;
    }
    let mut log_term = -mean;
    let mut below = log_term.exp();
    for k in 1..matched {
        log_term += mean.ln() - (k as f64).ln();
        below += log_term.exp();
    }
    (1.0 - below).clamp(0.0, 1.0)
}

/// Compares the detections with the catalogue stars, both in pixels of the image.
pub(crate) fn compare(detections: &[[f64; 2]], catalogue: &[[f64; 2]], radius: f64, offset: f64) -> Check {
    let mut out = Check { verdict: Verdict::Unknown, matched: 0, chance: 0.0, detections: detections.len() };
    if detections.len() < MIN_DETECTIONS || catalogue.is_empty() || radius.is_nan() || radius <= 0.0 {
        return out;
    }
    let range = |axis: usize| detections.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[axis]), hi.max(p[axis])));
    let (x, y) = (range(0), range(1));
    let inside = catalogue.iter().filter(|p| p[0] >= x.0 && p[0] <= x.1 && p[1] >= y.0 && p[1] <= y.1).count();
    let grid = Grid::new(catalogue, radius);
    let count = |dx: f64, dy: f64| detections.iter().filter(|p| grid.near(p[0] + dx, p[1] + dy)).count();
    out.matched = count(0.0, 0.0);
    let moved: usize = (0..8)
        .map(|k| {
            let (sin, cos) = (f64::from(k) * std::f64::consts::FRAC_PI_4).sin_cos();
            count(offset * cos, offset * sin)
        })
        .sum();
    out.chance = moved as f64 / 8.0;
    if inside < MIN_CATALOGUE {
        return out;
    }
    // Close to chance is as bad: the coincidences would be a large share of the stars used.
    let wrong = at_least(out.matched, out.chance) > CHANCE || (out.matched as f64) < 2.0 * out.chance;
    out.verdict = if wrong { Verdict::Bad } else { Verdict::Good };
    out
}

/// The search radius and the displacement of the decoys, in pixels of the solution.
pub(crate) fn distances(wcs: &Wcs) -> (f64, f64) {
    let scale = wcs.pixel_scale();
    let scale = (scale[0].abs() + scale[1].abs()) * 0.5;
    let radius = if scale > 0.0 { (RADIUS_ARCSEC / scale).max(RADIUS_PIXELS) } else { RADIUS_PIXELS };
    let offset = if scale > 0.0 { OFFSET_ARCSEC / scale } else { 0.0 };
    (radius, offset.max(OFFSET_RADII * radius))
}

/// The error of `command` when the solution does not fit.
pub(crate) fn refuse(command: &str, check: &Check) -> Result<()> {
    if check.verdict != Verdict::Bad {
        return Ok(());
    }
    Err(Error::param(
        command,
        format!(
            "{WCS_MISMATCH}: {} of {} detected stars fall on a catalogue star, {:.0} would by chance. Plate solve the image again, or use -nocheck",
            check.matched, check.detections, check.chance
        ),
    ))
}

/// Refuses the calibration `command` of `img` when the detected stars do not fall on the
/// catalogue `stars` (right ascension and declination in degrees) through `wcs`.
pub(crate) fn check_image(e: &Engine, img: &Image, wcs: &Wcs, stars: &[(f64, f64)], command: &str) -> Result<()> {
    let layer = usize::from(img.channels() >= 3);
    let height = img.height() as f64;
    let covered = Cone::around(stars);
    let detect = |limit: usize| -> Result<Vec<astrot_register::PsfStar>> {
        let mut found = super::stars::detect_frame(e, img, layer, limit, None)?.stars;
        found.sort_by(|a, b| a.mag.total_cmp(&b.mag));
        Ok(found)
    };
    // The catalogue may cover a small part of a wide field: the detections elsewhere have nothing
    // to fall on, whatever the solution.
    let inside = |found: &mut Vec<astrot_register::PsfStar>| {
        found.retain(|s| {
            let up = wcs.pixel_to_world([s.xpos + 0.5, height - s.ypos + 0.5]);
            let down = if img.meta.display_top_down { wcs.pixel_to_world([s.xpos + 0.5, s.ypos + 0.5]) } else { None };
            [up, down].into_iter().flatten().any(|[ra, dec]| covered.holds(ra, dec))
        });
    };
    let mut found = detect(MAX_DETECTIONS)?;
    let capped = found.len() >= MAX_DETECTIONS;
    inside(&mut found);
    if capped && found.len() < MAX_DETECTIONS / 4 {
        found = detect(WIDE_DETECTIONS)?;
        inside(&mut found);
    }
    found.truncate(MAX_DETECTIONS);
    let catalogue: Vec<[f64; 2]> = stars.iter().filter_map(|(ra, dec)| wcs.world_to_pixel(*ra, *dec)).collect();
    let (radius, offset) = distances(wcs);
    let up: Vec<[f64; 2]> = found.iter().map(|s| [s.xpos + 0.5, height - s.ypos + 0.5]).collect();
    let mut check = compare(&up, &catalogue, radius, offset);
    // A frame held top down may count its rows from the top.
    if check.verdict == Verdict::Bad && img.meta.display_top_down {
        let down: Vec<[f64; 2]> = found.iter().map(|s| [s.xpos + 0.5, s.ypos + 0.5]).collect();
        let other = compare(&down, &catalogue, radius, offset);
        if other.verdict == Verdict::Good {
            check = other;
        }
    }
    refuse(command, &check)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` points spread over a frame of 3000 by 2000 pixels, repeatable.
    fn field(n: usize, mut seed: u64) -> Vec<[f64; 2]> {
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        (0..n).map(|_| [next() * 3000.0, next() * 2000.0]).collect()
    }

    #[test]
    fn the_cone_holds_the_stars_it_was_made_from_and_not_the_far_ones() {
        let stars: Vec<(f64, f64)> =
            (0..36).map(|k| f64::from(k) * 10.0).map(|a| (359.9 + a.to_radians().cos(), -26.0 + a.to_radians().sin())).collect();
        let cone = Cone::around(&stars);
        assert!(stars.iter().all(|(ra, dec)| cone.cosine(*ra, *dec) >= cone.cos_reach - 1e-12));
        assert!(cone.holds(359.9, -26.0) && cone.holds(0.2, -26.1));
        assert!(!cone.holds(3.0, -26.0) && !cone.holds(359.9, -23.0));
    }

    #[test]
    fn a_right_solution_is_good_and_a_wrong_one_is_bad() {
        let stars = field(2000, 7);
        // The brightest quarter is detected, half a pixel off.
        let seen: Vec<[f64; 2]> = stars[..500].iter().map(|p| [p[0] + 0.4, p[1] - 0.3]).collect();
        let good = compare(&seen, &stars, 3.0, 60.0);
        assert_eq!((good.verdict, good.matched), (Verdict::Good, 500));
        assert!(good.chance < 30.0, "{good:?}");
        // Mirrored, and another field of the sky.
        let mirrored: Vec<[f64; 2]> = seen.iter().map(|p| [3000.0 - p[0], p[1]]).collect();
        assert_eq!(compare(&mirrored, &stars, 3.0, 60.0).verdict, Verdict::Bad);
        assert_eq!(compare(&field(500, 99), &stars, 3.0, 60.0).verdict, Verdict::Bad);
    }

    #[test]
    fn a_solution_that_fits_part_of_the_frame_is_still_good() {
        let stars = field(2000, 7);
        let mut seen = stars[..150].to_vec();
        seen.extend(field(350, 5));
        assert_eq!(compare(&seen, &stars, 3.0, 60.0).verdict, Verdict::Good);
    }

    #[test]
    fn too_few_stars_say_nothing() {
        let stars = field(2000, 7);
        assert_eq!(compare(&stars[..9], &stars, 3.0, 60.0).verdict, Verdict::Unknown);
        assert_eq!(compare(&field(50, 3), &stars[..8], 3.0, 60.0).verdict, Verdict::Unknown);
    }

    #[test]
    fn the_chance_is_the_tail_of_the_poisson_distribution() {
        assert!((at_least(1, 1.0) - (1.0 - (-1.0f64).exp())).abs() < 1e-12);
        assert!((at_least(3, 2.0) - (1.0 - 5.0 * (-2.0f64).exp())).abs() < 1e-12);
        assert!(at_least(0, 5.0) == 1.0 && at_least(4, 0.0) == 0.0);
    }

    #[test]
    fn only_a_bad_solution_is_refused() {
        let mut check = Check { verdict: Verdict::Bad, matched: 3, chance: 4.0, detections: 200 };
        let text = refuse("spcc", &check).expect_err("refused").to_string();
        assert!(text.contains(WCS_MISMATCH), "{text}");
        check.verdict = Verdict::Unknown;
        assert!(refuse("spcc", &check).is_ok());
    }
}
