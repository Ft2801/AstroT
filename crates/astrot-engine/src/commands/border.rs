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

//! Tools that measure the whole frame, on a frame with an empty border: registration, a mosaic or a
//! turn leave pixels without data, which are not sky. The border is filled with the picture
//! mirrored at its edge while the tool works, and is empty again afterwards.

use astrot_core::Image;
use serde_json::Value;

use crate::{Engine, Outcome, Result};

/// The position `i` mirrored into `start..end`, back and forth as often as needed.
fn mirrored(i: usize, start: usize, end: usize) -> usize {
    let len = (end - start) as i64;
    let at = (i as i64 - start as i64).rem_euclid(2 * len);
    start + if at < len { at } else { 2 * len - 1 - at } as usize
}

/// Where the value of each of the `n` places of a line comes from: itself where there is data,
/// else its mirror image in the longer of the two stretches of data beside it.
fn sources(n: usize, empty: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut from: Vec<usize> = (0..n).collect();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for i in (0..n).filter(|&i| !empty(i)) {
        match runs.last_mut() {
            Some(run) if run.1 == i => run.1 = i + 1,
            _ => runs.push((i, i + 1)),
        }
    }
    let mut next = 0;
    for (i, at) in from.iter_mut().enumerate() {
        while runs.get(next).is_some_and(|r| r.1 <= i) {
            next += 1;
        }
        if runs.get(next).is_some_and(|r| r.0 <= i) {
            continue;
        }
        let beside = [next.checked_sub(1).and_then(|k| runs.get(k)), runs.get(next)];
        if let Some(run) = beside.into_iter().flatten().max_by_key(|r| r.1 - r.0) {
            *at = mirrored(i, run.0, run.1);
        }
    }
    from
}

/// Fill the empty border of `img`; the pixels that were empty, `None` when there are none.
pub(super) fn fill(img: &mut Image) -> Option<Vec<bool>> {
    let (w, h) = (img.width(), img.height());
    let empty = {
        let (planes, n): (Vec<&[f32]>, usize) = (img.planes().collect(), w * h);
        if n == 0 {
            return None;
        }
        astrot_core::empty_border(w, h, |i| planes.iter().all(|p| p[i] == 0.0))?
    };
    // A row with little data of its own takes the one of the nearest full rows.
    let full = |y: usize| empty[y * w..(y + 1) * w].iter().filter(|e| !**e).count() * 8 >= w;
    let rows = sources(h, |y| !full(y));
    if !(0..h).any(full) {
        return None;
    }
    let columns: Vec<Vec<usize>> =
        crate::parx::collect_range(h, |y| if rows[y] == y { sources(w, |x| empty[y * w + x]) } else { Vec::new() });
    for plane in img.planes_mut() {
        let source = plane.to_vec();
        crate::parx::chunks_exact_mut_enum(plane, w, |y, row| {
            let from = rows[y];
            for (x, v) in row.iter_mut().enumerate().filter(|(x, _)| empty[y * w + x]) {
                *v = source[from * w + columns[from][x]];
            }
        });
    }
    Some(empty)
}

/// Make the pixels `empty` names empty again.
pub(super) fn clear(img: &mut Image, empty: &[bool]) {
    if img.pixel_count() != empty.len() {
        return;
    }
    for plane in img.planes_mut() {
        crate::parx::each_mut_zip(plane, empty, |v, e| {
            if *e {
                *v = 0.0;
            }
        });
    }
}

/// Run `tool` on the image in memory without letting it see the empty border.
pub(super) fn without(e: &mut Engine, p: &Value, tool: fn(&mut Engine, &Value) -> Result<Outcome>) -> Result<Outcome> {
    // some forms of the tools work on files alone
    let Some(before) = e.image.clone() else { return tool(e, p) };
    let Some(empty) = fill(e.image_mut()?) else { return tool(e, p) };
    let done = tool(e, p);
    let img = e.image_mut()?;
    match done {
        Ok(_) => clear(img, &empty),
        Err(_) => *img = before,
    }
    done
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_border_is_filled_with_the_picture_and_emptied_again() {
        let (w, h) = (40usize, 30usize);
        // empty: twelve columns on the left, six rows at the end, a corner on the right
        let hole = |x: usize, y: usize| x < 12 || y >= 24 || x + 30 > 62 + y;
        let sky = |x: usize, y: usize| 0.1 + (x * 31 + y * 17) as f32 * 1e-4;
        let data: Vec<f32> = (0..w * h).map(|i| if hole(i % w, i / w) { 0.0 } else { sky(i % w, i / w) }).collect();
        let mut img = Image::from_planar(w, h, 1, data.clone()).unwrap();
        let empty = fill(&mut img).unwrap();
        for (i, v) in img.data().iter().enumerate() {
            assert!(*v >= 0.1, "{i}: {v}");
            if !hole(i % w, i / w) {
                assert_eq!(*v, data[i]);
            }
        }
        assert_eq!(img.data()[5 * w + 11], data[5 * w + 12]);
        assert_eq!(img.data()[24 * w + 20], data[23 * w + 20]);
        clear(&mut img, &empty);
        assert_eq!(img.data(), &data[..]);
        assert!(fill(&mut Image::from_planar(w, h, 1, vec![0.2; w * h]).unwrap()).is_none());
    }
}
