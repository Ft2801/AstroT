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
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Axis-aligned pixel rectangle, origin at the top-left of the in-memory image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Rect {
    pub const fn new(x: usize, y: usize, width: usize, height: usize) -> Self {
        Self { x, y, width, height }
    }

    /// Validate that the rectangle is non-empty and lies inside a `w`×`h` image.
    pub fn check_inside(&self, w: usize, h: usize) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(Error::param("rect", "width and height must be > 0"));
        }
        let x_end = self.x.checked_add(self.width);
        let y_end = self.y.checked_add(self.height);
        match (x_end, y_end) {
            (Some(xe), Some(ye)) if xe <= w && ye <= h => Ok(()),
            _ => Err(Error::param("rect", format!("{}x{}+{}+{} exceeds the {}x{} image", self.width, self.height, self.x, self.y, w, h))),
        }
    }

    /// Number of pixels covered.
    pub const fn area(&self) -> usize {
        self.width * self.height
    }
}
/// The empty pixels around a frame, as registration, a mosaic or a turn leave them: the ones for
/// which `empty` holds, in a row or a column from an edge. `None` when there are none, or when so
/// little is left that the darkness belongs to the picture (a planet on a black sky).
pub fn empty_border(w: usize, h: usize, empty: impl Fn(usize) -> bool) -> Option<Vec<bool>> {
    let mut out = vec![false; w * h];
    let mut found = 0usize;
    let mut run = |line: &mut dyn Iterator<Item = usize>| {
        for i in line.take_while(|&i| empty(i)) {
            found += usize::from(!std::mem::replace(&mut out[i], true));
        }
    };
    for y in 0..h {
        run(&mut (y * w..(y + 1) * w));
        run(&mut (y * w..(y + 1) * w).rev());
    }
    for x in 0..w {
        run(&mut (0..h).map(|y| y * w + x));
        run(&mut (0..h).rev().map(|y| y * w + x));
    }
    (found > 0 && found * 10 <= w * h * 7).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_empty_border_is_what_an_edge_reaches() {
        // a frame of 6 x 5 with an empty first column, an empty corner and a dark pixel inside
        let mut v = [1.0f32; 30];
        for i in [0, 6, 12, 18, 24, 5, 4, 11, 14] {
            v[i] = 0.0;
        }
        let found = empty_border(6, 5, |i| v[i] == 0.0).unwrap_or_default();
        assert!([0, 6, 12, 18, 24, 5, 4, 11].iter().all(|i| found[*i]));
        assert_eq!(found.iter().filter(|e| **e).count(), 8);
        assert!(empty_border(6, 5, |_| false).is_none());
        assert!(empty_border(6, 5, |i| i != 14).is_none());
    }
}
