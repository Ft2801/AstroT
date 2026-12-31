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

//! Points of a plane looked up by their place: a search among thousands of stars reads only the
//! ones near the position asked for.

use std::collections::HashMap;

/// Points kept in square cells, numbered in the order they were added.
#[derive(Debug, Clone)]
pub struct Grid {
    cell: f64,
    cells: HashMap<(i64, i64), Vec<usize>>,
    len: usize,
}

impl Grid {
    /// A grid with cells of `cell` units a side, about the distance of the searches.
    pub fn new(cell: f64) -> Self {
        Self { cell: if cell.is_finite() { cell.max(1e-9) } else { 1.0 }, cells: HashMap::new(), len: 0 }
    }

    /// Adds the next point.
    pub fn push(&mut self, x: f64, y: f64) {
        let key = (self.key(x), self.key(y));
        self.cells.entry(key).or_default().push(self.len);
        self.len += 1;
    }

    fn key(&self, v: f64) -> i64 {
        (v / self.cell).floor() as i64
    }

    /// Whether `test` holds for one of the points within `reach` of the position. Points a little
    /// farther are tried too, so `test` has the last word on the distance.
    pub fn any(&self, x: f64, y: f64, reach: f64, test: impl Fn(usize) -> bool) -> bool {
        // a cell more on every side makes up for the rounding of the distances
        let range = |v: f64| (self.key(v - reach).saturating_sub(1), self.key(v + reach).saturating_add(1));
        let ((x0, x1), (y0, y1)) = (range(x), range(y));
        let window = x1.saturating_sub(x0).saturating_add(1).saturating_mul(y1.saturating_sub(y0).saturating_add(1));
        if !reach.is_finite() || window as usize >= self.cells.len() {
            return (0..self.len).any(test);
        }
        (y0..=y1).any(|cy| (x0..=x1).any(|cx| self.cells.get(&(cx, cy)).is_some_and(|found| found.iter().any(|&i| test(i)))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_finds_what_a_search_of_every_point_finds() {
        let mut seed = 7u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f64 / 16_777_216.0
        };
        let points: Vec<(f64, f64)> = (0..800).map(|_| (next() * 900.0 - 50.0, next() * 600.0 - 50.0)).collect();
        for cell in [3.0, 40.0, 5000.0] {
            let mut grid = Grid::new(cell);
            points.iter().for_each(|p| grid.push(p.0, p.1));
            for _ in 0..300 {
                let (x, y, reach) = (next() * 1000.0 - 100.0, next() * 700.0 - 100.0, next() * 30.0);
                let near = |i: usize| (points[i].0 - x).hypot(points[i].1 - y) <= reach;
                assert_eq!(grid.any(x, y, reach, near), (0..points.len()).any(near));
            }
        }
        assert!(!Grid::new(1.0).any(0.0, 0.0, 1e300, |_| true));
    }
}
